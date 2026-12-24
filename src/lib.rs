//! lembar: a tiny static site generator.

pub mod serve;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use minijinja::{Environment, Value, context};
use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};

/// Penanda bahwa sebuah folder adalah hasil buatan lembar, sehingga boleh dibersihkan.
const MARKER: &str = ".lembar";

const LAYOUT_FILE: &str = "_layout.html";

const DEFAULT_LAYOUT: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{{ title }}</title>
<style>
:root { color-scheme: light dark; }
body { font: 17px/1.65 system-ui, sans-serif; max-width: 44rem; margin: 0 auto; padding: 1.5rem; }
img { max-width: 100%; }
pre { overflow-x: auto; padding: 1rem; border: 1px solid #8884; border-radius: 6px; }
table { border-collapse: collapse; }
th, td { border: 1px solid #8886; padding: .3rem .6rem; }
</style>
</head>
<body>
<nav><a href="{{ root }}index.html">Home</a></nav>
<main>
{{ content }}</main>
</body>
</html>
"#;

enum Output {
    Page(String),
    Copy(PathBuf),
}

/// Membangun situs dari `src` ke `out`. Mengembalikan jumlah halaman Markdown.
///
/// Semua halaman dirender dulu; `out` baru disentuh jika tidak ada galat.
pub fn build(src: &Path, out: &Path) -> io::Result<usize> {
    if !src.is_dir() {
        return Err(error(format!("{} is not a folder", src.display())));
    }
    check_output(src, out)?;

    let layout = match fs::read_to_string(src.join(LAYOUT_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => DEFAULT_LAYOUT.to_string(),
        Err(e) => return Err(e),
    };
    let mut env = Environment::new();
    env.add_template_owned("layout.html", layout)
        .map_err(|e| error(format!("{LAYOUT_FILE}: {e}")))?;

    // Kunci huruf kecil, karena Windows tidak membedakan besar-kecil nama berkas.
    let mut outputs: BTreeMap<String, (PathBuf, Output)> = BTreeMap::new();
    let mut add = |rel: PathBuf, output: Output| {
        let key = rel.to_string_lossy().to_lowercase();
        match outputs.insert(key, (rel.clone(), output)) {
            None => Ok(()),
            Some(_) => Err(error(format!(
                "two source files would both become {}",
                rel.display()
            ))),
        }
    };

    let mut pages = Vec::new();
    for rel in source_files(src)? {
        let is_markdown = rel
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if !is_markdown {
            add(rel.clone(), Output::Copy(src.join(&rel)))?;
            continue;
        }
        let text = fs::read_to_string(src.join(&rel))
            .map_err(|e| error(format!("{}: {e}", rel.display())))?;
        let (title, content) = markdown(&text);
        let title = title.unwrap_or_else(|| stem(&rel));
        let target = rel.with_extension("html");
        let page = render(&env, &title, &target, content)?;
        pages.push((title, target.clone()));
        add(target, Output::Page(page))?;
    }
    let count = pages.len();

    let has_index = pages
        .iter()
        .any(|(_, p)| p.as_os_str().eq_ignore_ascii_case("index.html"));
    if !has_index {
        let index = Path::new("index.html");
        let page = render(&env, "Home", index, listing(&mut pages))?;
        add(index.to_path_buf(), Output::Page(page))?;
    }

    clean(out)?;
    fs::create_dir_all(out)?;
    // Penanda ditulis pertama, supaya hasil yang terputus tetap bisa dibersihkan.
    fs::write(out.join(MARKER), "")?;
    for (rel, output) in outputs.values() {
        let target = out.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        match output {
            Output::Page(page) => fs::write(target, page)?,
            Output::Copy(from) => {
                fs::copy(from, target)?;
            }
        }
    }
    Ok(count)
}

fn error(message: String) -> io::Error {
    io::Error::other(message)
}

/// Menolak keluaran yang bisa menghapus berkas milik pengguna.
fn check_output(src: &Path, out: &Path) -> io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(out) else {
        return Ok(()); // belum ada
    };
    if !meta.is_dir() {
        return Err(error(format!(
            "{} is a file or a link, not a folder",
            out.display()
        )));
    }
    if fs::canonicalize(src)?.starts_with(fs::canonicalize(out)?) {
        return Err(error(
            "the output folder must not be or contain the source folder".into(),
        ));
    }
    if fs::read_dir(out)?.next().is_some() && !out.join(MARKER).is_file() {
        return Err(error(format!(
            "{} is not empty and was not created by lembar; refusing to overwrite it",
            out.display()
        )));
    }
    Ok(())
}

/// Mengosongkan folder hasil. `remove_dir_all` tidak menembus junction.
fn clean(out: &Path) -> io::Result<()> {
    if !out.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(out)? {
        let entry = entry?;
        if entry.file_name() == MARKER {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Berkas sumber (relatif). Yang diawali `.` atau `_`, tautan, dan folder hasil dilewati.
fn source_files(src: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut queue = vec![PathBuf::new()];
    while let Some(dir) = queue.pop() {
        for entry in fs::read_dir(src.join(&dir))? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(['.', '_']) {
                continue;
            }
            let kind = entry.file_type()?;
            let rel = dir.join(name);
            if kind.is_dir() && !entry.path().join(MARKER).is_file() {
                queue.push(rel);
            } else if kind.is_file() {
                files.push(rel);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// (judul, HTML) dari satu berkas Markdown.
fn markdown(text: &str) -> (Option<String>, String) {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (mut title, body) = front_matter(&text);

    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut events: Vec<Event> = Parser::new_ext(body, options).collect();

    let mut heading: Option<String> = None;
    for event in &mut events {
        match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                if let Some(new) = html_link(dest_url) {
                    *dest_url = CowStr::from(new);
                }
            }
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            }) if title.is_none() => heading = Some(String::new()),
            Event::Text(t) | Event::Code(t) => {
                if let Some(h) = &mut heading {
                    h.push_str(t);
                }
            }
            Event::End(TagEnd::Heading(HeadingLevel::H1)) => {
                title = title.or(heading.take().filter(|h| !h.is_empty()));
            }
            _ => {}
        }
    }

    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    (title, out)
}

/// Memisahkan blok `---` di awal berkas; hanya `title:` yang dibaca.
fn front_matter(text: &str) -> (Option<String>, &str) {
    let Some(rest) = text.strip_prefix("---\n") else {
        return (None, text);
    };
    let Some((head, body)) = rest.split_once("\n---\n") else {
        return (None, text);
    };
    let title = head
        .lines()
        .find_map(|l| l.strip_prefix("title:"))
        .map(|t| t.trim().trim_matches(['"', '\'']).to_string())
        .filter(|t| !t.is_empty());
    (title, body)
}

/// Tautan lokal ke `.md` diarahkan ke `.html`. `None` berarti biarkan.
fn html_link(url: &str) -> Option<String> {
    let end = url.find(['#', '?']).unwrap_or(url.len());
    let (path, suffix) = url.split_at(end);
    let first = path.split('/').next().unwrap_or("");
    if first.contains(':') || path.starts_with("//") {
        return None;
    }
    let cut = path.len().checked_sub(3)?;
    path.get(cut..)?
        .eq_ignore_ascii_case(".md")
        .then(|| format!("{}.html{suffix}", &path[..cut]))
}

fn render(env: &Environment, title: &str, target: &Path, content: String) -> io::Result<String> {
    let root = "../".repeat(target.components().count() - 1);
    env.get_template("layout.html")
        .and_then(|t| {
            t.render(context! {
                title => title,
                root => Value::from_safe_string(root),
                content => Value::from_safe_string(content),
            })
        })
        .map_err(|e| error(format!("{LAYOUT_FILE}: {e}")))
}

fn listing(pages: &mut [(String, PathBuf)]) -> String {
    pages.sort();
    let items: String = pages
        .iter()
        .map(|(title, path)| {
            format!(
                "<li><a href=\"{}\">{}</a></li>\n",
                href(path),
                escape(title)
            )
        })
        .collect();
    format!("<h1>Pages</h1>\n<ul>\n{items}</ul>\n")
}

fn href(path: &Path) -> String {
    let parts: Vec<String> = path
        .iter()
        .map(|p| {
            escape(&p.to_string_lossy())
                .replace('%', "%25")
                .replace(' ', "%20")
                .replace('#', "%23")
                .replace('?', "%3F")
        })
        .collect();
    parts.join("/")
}

fn escape(text: &str) -> String {
    // `&` paling awal, supaya hasil penggantian lain tidak di-escape dua kali.
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
