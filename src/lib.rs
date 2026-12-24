//! lembar: a tiny static site generator.

pub mod serve;

use std::collections::{BTreeMap, HashSet};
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
:root {
  color-scheme: light dark;
  --bg: #fbfaf7; --text: #26241f; --muted: #6f6a60; --line: #e5e1d8;
  --soft: #f1eee6; --accent: #a4481f;
}
@media (prefers-color-scheme: dark) {
  :root {
    --bg: #171614; --text: #e8e4da; --muted: #9d978a; --line: #34312b;
    --soft: #22201c; --accent: #e8905f;
  }
}
* { box-sizing: border-box; }
body {
  margin: 0 auto; max-width: 44rem; padding: 0 1.25rem 4rem;
  background: var(--bg); color: var(--text);
  font: 1.075rem/1.7 system-ui, -apple-system, "Segoe UI", sans-serif;
  overflow-wrap: break-word;
}
nav { padding: 1.25rem 0; margin-bottom: 2rem; border-bottom: 1px solid var(--line); }
nav a { color: var(--muted); font-size: .9rem; text-decoration: none; }
nav a:hover { color: var(--accent); }
h1, h2, h3, h4 { font-family: Georgia, "Times New Roman", serif; line-height: 1.25; margin: 2em 0 .6em; }
h1 { font-size: 2.2rem; margin-top: 0; }
h2 { font-size: 1.5rem; padding-bottom: .3rem; border-bottom: 1px solid var(--line); }
a { color: var(--accent); text-underline-offset: .18em; }
img { max-width: 100%; height: auto; border-radius: 8px; }
code { font-family: ui-monospace, Consolas, monospace; font-size: .9em; background: var(--soft); padding: .15em .35em; border-radius: 4px; }
pre { overflow-x: auto; padding: 1rem 1.2rem; background: var(--soft); border: 1px solid var(--line); border-radius: 8px; line-height: 1.5; }
pre code { background: none; padding: 0; }
blockquote { margin: 1.5rem 0; padding: .1rem 1.2rem; border-left: 3px solid var(--accent); color: var(--muted); }
table { display: block; overflow-x: auto; border-collapse: collapse; margin: 1.5rem 0; }
th, td { padding: .5rem .9rem; border-bottom: 1px solid var(--line); text-align: left; }
th { background: var(--soft); }
hr { border: 0; border-top: 1px solid var(--line); margin: 2.5rem 0; }
</style>
</head>
<body>
<nav><a href="{{ root }}index.html">&larr; Home</a></nav>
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

    for event in &mut events {
        if let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event
            && let Some(new) = html_link(dest_url)
        {
            *dest_url = CowStr::from(new);
        }
    }
    let first_h1 = add_heading_ids(&mut events);
    title = title.or(first_h1);

    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    (title, out)
}

/// Memberi setiap judul bagian sebuah `id`, dan mengembalikan teks `#` pertama.
fn add_heading_ids(events: &mut [Event]) -> Option<String> {
    let mut used = HashSet::new();
    let mut first_h1 = None;
    for i in 0..events.len() {
        if !matches!(events[i], Event::Start(Tag::Heading { .. })) {
            continue;
        }
        let text: String = events[i + 1..]
            .iter()
            .take_while(|e| !matches!(e, Event::End(TagEnd::Heading(_))))
            .filter_map(|e| match e {
                Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
                _ => None,
            })
            .collect();

        let base = slug(&text);
        let mut candidate = base.clone();
        let mut n = 0;
        while !used.insert(candidate.clone()) {
            n += 1;
            candidate = format!("{base}-{n}");
        }
        if let Event::Start(Tag::Heading { level, id, .. }) = &mut events[i] {
            *id = Some(candidate.into());
            if *level == HeadingLevel::H1 && first_h1.is_none() && !text.is_empty() {
                first_h1 = Some(text);
            }
        }
    }
    first_h1
}

/// "Cara Pakai!" menjadi "cara-pakai", seperti jangkar di GitHub.
fn slug(text: &str) -> String {
    let slug: String = text
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c => c.is_alphanumeric().then_some(c),
        })
        .collect();
    if slug.is_empty() {
        "section".into()
    } else {
        slug
    }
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
