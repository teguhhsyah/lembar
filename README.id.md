# lembar

[English](README.md) | **Bahasa Indonesia**

Generator website statis kecil: folder berisi Markdown masuk, website jadi keluar. Ditulis dengan Rust.

## Pasang

Unduh `.zip` dari halaman **Releases**, ekstrak, lalu jalankan `lembar.exe` dari terminal.
Berkasnya belum ditandatangani, jadi Windows mungkin memunculkan peringatan.
Atau bangun sendiri (butuh Rust): `cargo install --path .`

Dikembangkan dan diuji di Windows.

## Pakai

```sh
lembar serve contoh        # pratinjau di http://127.0.0.1:3000/, segar sendiri saat disimpan
lembar build contoh        # tulis website ke contoh/_site
lembar build catatan --out public
```

## Perlakuan terhadap folder Anda

- Setiap `.md` menjadi halaman `.html`; berkas lain disalin apa adanya.
- Nama yang diawali `_` atau `.` dilewati.
- Tautan ke berkas `.md` lokal diarahkan ke `.html`-nya.
- Setiap judul punya jangkar, jadi `halaman.md#cara-pakai` melompat ke `## Cara pakai`.
- Judul diambil dari `title:` di front matter, atau `# judul` pertama, atau nama berkas.
- Tanpa `index.md`, daftar semua halaman dibuat otomatis.
- Taruh `_layout.html` di folder sumber untuk desain sendiri, dengan `{{ title }}`,
  `{{ content }}`, dan `{{ root }}`.

## Pengaman

- Folder hasil dikosongkan setiap membangun, **hanya** jika dibuat oleh lembar (berisi berkas `.lembar`).
- Server pratinjau hanya mendengarkan di `127.0.0.1`.

## Keterbatasan

- Front matter hanya membaca `title:`.
- Seluruh situs dibangun ulang setiap ada perubahan.
- HTML mentah di Markdown diteruskan apa adanya, jadi bangunlah hanya isi yang Anda percaya.

## Lisensi

[MIT](LICENSE)
