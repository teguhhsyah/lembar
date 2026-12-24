//! Pratinjau lokal: melayani folder hasil dan membangun ulang saat sumber berubah.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::{Event, EventKind, RecursiveMode, Watcher};
use tiny_http::{Header, Request, Response, Server};

use crate::{LAYOUT_FILE, build, error};

const VERSION_URL: &str = "/__lembar/version";

/// Berjalan sampai dihentikan (Ctrl+C). Hanya mendengarkan di 127.0.0.1.
pub fn serve(src: &Path, out: &Path, port: u16) -> io::Result<()> {
    let src = std::path::absolute(src)?;
    let out = std::path::absolute(out)?;

    // Pengawas dipasang sebelum membangun, supaya tidak ada perubahan yang lolos.
    let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(tx).map_err(|e| error(e.to_string()))?;
    watcher
        .watch(&src, RecursiveMode::Recursive)
        .map_err(|e| error(e.to_string()))?;
    build(&src, &out)?;

    let server = Server::http(("127.0.0.1", port)).map_err(|e| error(e.to_string()))?;
    println!("Serving http://{}/", server.server_addr());
    println!("Press Ctrl+C to stop.");

    // Dimulai dari waktu sekarang, supaya halaman lama ikut memuat ulang.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let version = Arc::new(AtomicU64::new(now));

    let rebuilt = Arc::clone(&version);
    let (watch_src, watch_out) = (src.clone(), out.clone());
    std::thread::spawn(move || {
        let relevant = |event: notify::Result<Event>| {
            event.is_ok_and(|e| {
                !matches!(e.kind, EventKind::Access(_))
                    && e.paths.iter().any(|p| is_source(&watch_src, &watch_out, p))
            })
        };
        while let Ok(event) = rx.recv() {
            if !relevant(event) {
                continue;
            }
            // Editor sering menulis beberapa kali; tunggu sampai tenang.
            while rx.recv_timeout(Duration::from_millis(150)).is_ok() {}
            match build(&watch_src, &watch_out) {
                Ok(pages) => {
                    rebuilt.fetch_add(1, Ordering::SeqCst);
                    println!("Rebuilt {pages} page(s).");
                }
                Err(e) => eprintln!("lembar: {e}"),
            }
        }
    });

    for request in server.incoming_requests() {
        respond(request, &out, version.load(Ordering::SeqCst));
    }
    Ok(())
}

fn is_source(src: &Path, out: &Path, path: &Path) -> bool {
    if path.starts_with(out) {
        return false;
    }
    let Ok(rel) = path.strip_prefix(src) else {
        return true;
    };
    rel == Path::new(LAYOUT_FILE)
        || !rel
            .iter()
            .any(|p| p.to_string_lossy().starts_with(['.', '_']))
}

fn respond(request: Request, out: &Path, version: u64) {
    let url = request.url().to_string();
    // Kegagalan mengirim berarti browser sudah pergi; abaikan.
    let _ = if url == VERSION_URL {
        request.respond(reply(200, "text/plain", version.to_string().into_bytes()))
    } else {
        match resolve(out, &url) {
            Target::Redirect(to) => {
                let mut response = reply(301, "text/plain", Vec::new());
                if let Ok(h) = Header::from_bytes("Location", to.as_bytes()) {
                    response.add_header(h);
                }
                request.respond(response)
            }
            Target::File(path) => match fs::read(&path) {
                Ok(mut body) => {
                    let kind = content_type(&path);
                    if kind.starts_with("text/html") {
                        inject_reload(&mut body, version);
                    }
                    request.respond(reply(200, kind, body))
                }
                Err(_) => request.respond(not_found()),
            },
            Target::Missing => request.respond(not_found()),
        }
    };
}

fn reply(status: u16, kind: &str, body: Vec<u8>) -> Response<io::Cursor<Vec<u8>>> {
    let mut response = Response::from_data(body).with_status_code(status);
    for (name, value) in [("Content-Type", kind), ("Cache-Control", "no-store")] {
        if let Ok(h) = Header::from_bytes(name, value) {
            response.add_header(h);
        }
    }
    response
}

fn not_found() -> Response<io::Cursor<Vec<u8>>> {
    reply(404, "text/plain", b"404 not found".to_vec())
}

enum Target {
    File(PathBuf),
    Redirect(String),
    Missing,
}

/// Memetakan URL ke berkas di dalam `out`, tanpa bisa keluar darinya.
fn resolve(out: &Path, url: &str) -> Target {
    let raw = url.split(['?', '#']).next().unwrap_or("");
    let Some(decoded) = percent_decode(raw) else {
        return Target::Missing;
    };
    let mut path = out.to_path_buf();
    for part in decoded.split(['/', '\\']).filter(|p| !p.is_empty()) {
        // Menolak "..", berkas tersembunyi, dan nama drive seperti "C:".
        if part.starts_with('.') || part.contains(':') {
            return Target::Missing;
        }
        path.push(part);
    }
    if path.is_dir() {
        // Tanpa "/" di akhir, tautan relatif di halaman itu akan salah arah.
        if !raw.ends_with('/') {
            return Target::Redirect(format!("/{}/", raw.trim_matches('/')));
        }
        path.push("index.html");
    }
    Target::File(path)
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        if b == b'%' {
            let hex = [rest.next()?, rest.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

fn content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// Skrip muat ulang hanya disisipkan saat pratinjau, tidak pernah ditulis ke disk.
fn inject_reload(body: &mut Vec<u8>, version: u64) {
    let script = format!(
        "<script>setInterval(async()=>{{try{{const r=await fetch('{VERSION_URL}');\
         if(await r.text()!=='{version}')location.reload()}}catch{{}}}},500)</script>"
    );
    let at = body
        .windows(7)
        .rposition(|w| w.eq_ignore_ascii_case(b"</body>"))
        .unwrap_or(body.len());
    body.splice(at..at, script.into_bytes());
}
