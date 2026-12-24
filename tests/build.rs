use std::fs;
use std::path::Path;

use lembar::build;
use tempfile::{TempDir, tempdir};

fn put(root: &Path, file: &str, content: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap()
}

/// (folder sementara, sumber, keluaran)
fn situs(files: &[(&str, &str)]) -> (TempDir, std::path::PathBuf, std::path::PathBuf) {
    let t = tempdir().unwrap();
    let src = t.path().join("src");
    let out = t.path().join("out");
    fs::create_dir_all(&src).unwrap();
    for (name, content) in files {
        put(&src, name, content);
    }
    (t, src, out)
}

#[test]
fn markdown_menjadi_html_dengan_judul() {
    let (_t, src, out) = situs(&[("a.md", "# Halo Dunia\n\nIni *miring*.\n\n|x|\n|-|\n|1|\n")]);
    build(&src, &out).unwrap();
    let html = read(&out, "a.html");
    assert!(html.contains("<title>Halo Dunia</title>"), "{html}");
    assert!(html.contains("<em>miring</em>"));
    assert!(html.contains("<table>"));
}

#[test]
fn judul_dari_front_matter_dan_tidak_ikut_tampil() {
    let (_t, src, out) = situs(&[("a.md", "---\ntitle: \"Judul Saya\"\n---\nIsi.\n")]);
    build(&src, &out).unwrap();
    let html = read(&out, "a.html");
    assert!(html.contains("<title>Judul Saya</title>"), "{html}");
    assert!(!html.contains("title:"), "{html}");
}

#[test]
fn judul_bagian_punya_jangkar_yang_unik() {
    let (_t, src, out) = situs(&[(
        "a.md",
        "## Cara Pakai!\n\n## Cara Pakai\n\n### Apa *itu* `lembar`?\n\n## ???\n",
    )]);
    build(&src, &out).unwrap();
    let html = read(&out, "a.html");
    for id in ["cara-pakai", "cara-pakai-1", "apa-itu-lembar", "section"] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
    }
}

#[test]
fn judul_di_escape() {
    let (_t, src, out) = situs(&[("a.md", "---\ntitle: <script>x</script>\n---\nIsi.\n")]);
    build(&src, &out).unwrap();
    assert!(!read(&out, "a.html").contains("<title><script>"));
}

#[test]
fn tautan_md_menjadi_html_tautan_luar_tetap() {
    let (_t, src, out) = situs(&[(
        "a.md",
        "[b](sub/b.md#bagian) [luar](https://contoh.id/x.md)\n",
    )]);
    build(&src, &out).unwrap();
    let html = read(&out, "a.html");
    assert!(html.contains(r#"href="sub/b.html#bagian""#), "{html}");
    assert!(html.contains(r#"href="https://contoh.id/x.md""#), "{html}");
}

#[test]
fn aset_disalin_dan_yang_diawali_garis_bawah_atau_titik_dilewati() {
    let (_t, src, out) = situs(&[
        ("a.md", "x"),
        ("gambar/logo.svg", "<svg/>"),
        ("_draf.md", "rahasia"),
        ("_catatan/x.md", "rahasia"),
        (".env", "rahasia"),
    ]);
    assert_eq!(build(&src, &out).unwrap(), 1);
    assert_eq!(read(&out, "gambar/logo.svg"), "<svg/>");
    for file in ["_draf.html", "_catatan/x.html", ".env"] {
        assert!(!out.join(file).exists(), "{file}");
    }
}

#[test]
fn indeks_dibuat_jika_tidak_ada() {
    let (_t, src, out) = situs(&[("sub/dua kata.md", "# Halaman Dua")]);
    build(&src, &out).unwrap();
    let html = read(&out, "index.html");
    assert!(html.contains(r#"href="sub/dua%20kata.html""#), "{html}");
    assert!(html.contains("Halaman Dua"));
}

#[test]
fn indeks_buatan_sendiri_tidak_ditimpa() {
    let (_t, src, out) = situs(&[("index.md", "# Beranda Saya")]);
    build(&src, &out).unwrap();
    assert!(read(&out, "index.html").contains(r#"<h1 id="beranda-saya">Beranda Saya</h1>"#));
}

#[test]
fn layout_sendiri_dipakai() {
    let (_t, src, out) = situs(&[
        ("sub/a.md", "# T"),
        ("_layout.html", "[{{ title }}|{{ root }}|{{ content }}]"),
    ]);
    build(&src, &out).unwrap();
    assert_eq!(
        read(&out, "sub/a.html").trim(),
        "[T|../|<h1 id=\"t\">T</h1>\n]"
    );
}

#[test]
fn menolak_menimpa_folder_yang_bukan_buatannya() {
    let (_t, src, out) = situs(&[("a.md", "x")]);
    put(&out, "penting.txt", "jangan hilang");
    assert!(build(&src, &out).is_err());
    assert_eq!(read(&out, "penting.txt"), "jangan hilang");
    assert!(!out.join("a.html").exists());
}

#[test]
fn berkas_basi_dibersihkan_saat_bangun_ulang() {
    let (_t, src, out) = situs(&[("a.md", "x"), ("b.md", "x")]);
    build(&src, &out).unwrap();
    fs::remove_file(src.join("b.md")).unwrap();
    build(&src, &out).unwrap();
    assert!(out.join("a.html").exists());
    assert!(!out.join("b.html").exists());
}

#[test]
fn menolak_keluaran_yang_sama_atau_memuat_sumber() {
    let (t, src, _out) = situs(&[("a.md", "x")]);
    // Sekalipun ada penanda, sumber tidak boleh ikut terhapus.
    put(&src, ".lembar", "");
    put(t.path(), ".lembar", "");
    assert!(build(&src, &src).is_err());
    assert!(build(&src, t.path()).is_err());
    assert!(src.join("a.md").exists());
}

#[test]
fn keluaran_di_dalam_sumber_tidak_dibaca_ulang() {
    let (_t, src, _out) = situs(&[("a.md", "x")]);
    let out = src.join("public");
    build(&src, &out).unwrap();
    build(&src, &out).unwrap();
    assert!(!out.join("public").exists());
}

#[test]
fn bentrok_nama_ditolak_dan_hasil_lama_utuh() {
    let (_t, src, out) = situs(&[("a.md", "lama")]);
    build(&src, &out).unwrap();
    put(&src, "A.html", "bentrok");
    assert!(build(&src, &out).is_err());
    assert!(read(&out, "a.html").contains("lama"));
}
