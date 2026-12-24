use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tempfile::tempdir;

struct Server(Child, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn mulai(src: &std::path::Path) -> Server {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lembar"))
        .arg("serve")
        .arg(src)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let addr = loop {
        let line = lines.next().expect("server berhenti").unwrap();
        if let Some((_, rest)) = line.split_once("http://") {
            break rest.trim_end_matches('/').to_string();
        }
    };
    // Terus kosongkan pipa supaya server tidak macet saat mencetak.
    std::thread::spawn(move || lines.for_each(drop));
    Server(child, addr)
}

fn get(server: &Server, path: &str) -> String {
    let mut stream = TcpStream::connect(&server.1).unwrap();
    write!(stream, "GET {path} HTTP/1.0\r\nHost: x\r\n\r\n").unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn pratinjau_ikut_berubah_saat_sumber_diubah() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("index.md"), "versi satu").unwrap();
    let server = mulai(t.path());

    let page = get(&server, "/");
    assert!(page.contains("versi satu"), "{page}");
    assert!(page.contains("/__lembar/version"), "skrip muat ulang");
    let awal = get(&server, "/__lembar/version");

    fs::write(t.path().join("index.md"), "versi dua").unwrap();
    let batas = Instant::now() + Duration::from_secs(10);
    while !(get(&server, "/").contains("versi dua") && get(&server, "/__lembar/version") != awal) {
        assert!(Instant::now() < batas, "tidak dibangun ulang");
        std::thread::sleep(Duration::from_millis(100));
    }
    // Skrip muat ulang hanya untuk pratinjau, tidak ditulis ke hasil.
    let file = fs::read_to_string(t.path().join("_site/index.html")).unwrap();
    assert!(!file.contains("__lembar"));
}

#[test]
fn tidak_bisa_membaca_di_luar_folder_hasil() {
    let t = tempdir().unwrap();
    let src = t.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("index.md"), "x").unwrap();
    fs::write(t.path().join("rahasia.txt"), "BOCOR").unwrap();
    let server = mulai(&src);

    for path in [
        "/../../rahasia.txt",
        "/..%2F..%2Frahasia.txt",
        "/%2e%2e%5c%2e%2e%5crahasia.txt",
    ] {
        let res = get(&server, path);
        assert!(
            res.contains("404") && !res.contains("BOCOR"),
            "{path}: {res}"
        );
    }
}
