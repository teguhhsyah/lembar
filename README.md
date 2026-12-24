# lembar

**English** | [Bahasa Indonesia](README.id.md)

A tiny static site generator: a folder of Markdown files in, a website out. Written in Rust.

## Usage

```sh
cargo install --path .

lembar serve contoh        # preview at http://127.0.0.1:3000/, reloads on save
lembar build contoh        # write the website to contoh/_site
lembar build notes --out public
```

`contoh/` is a small sample site (in Indonesian).

## How it treats your folder

- Every `.md` file becomes an `.html` page; other files are copied as they are.
- Names starting with `_` or `.` are skipped.
- Links to local `.md` files point to the matching `.html`.
- The page title comes from `title:` in a front matter block, else the first `# heading`, else the file name.
- Without an `index.md`, a list of all pages is generated.
- Put a `_layout.html` in the source folder to use your own design. It receives
  `{{ title }}`, `{{ content }}` and `{{ root }}` (relative path to the site root).

## Safety

- The output folder is emptied on each build, but **only** if lembar created it (it holds a `.lembar` file).
- The preview server listens on `127.0.0.1` only.

## Limitations

- Headings get no automatic anchors, so `page.md#section` links open the page without jumping.
- Front matter only reads `title:`.
- The whole site is rebuilt on every change.
- Raw HTML in Markdown is passed through, so only build content you trust.

## License

[MIT](LICENSE)
