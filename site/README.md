# Massif website

The site builds to static HTML, CSS and JavaScript in `site/dist/`. Node is
needed only for the build. The guide and changelog come from this repository.
The download page links to packages hosted by GitHub Releases. If the API is
unavailable at build time, the page links to the releases on GitHub instead.

## Local preview

```sh
cd site
npm ci
npm run dev
```

Open <http://localhost:4321/>. Use `SITE_BASE=/Massif npm run dev` to serve
the same path prefix as the GitHub Pages project.

- `site.config.mjs` contains the canonical site URL and community links.
- `src/home.mjs` contains the landing page. The annotated guide images live in `docs/assets/workspaces`.
- `src/pictures.mjs` writes the landing page's pictures, which live in `src/pictures` in several widths (AVIF, one WebP). All are made with Massif itself.
- `src/mascots.mjs` draws the vector mascots from the Avatar Lab's shapes: blue for painting, green for the Terrain Generator, purple for the Render, orange for Massif as a whole. A page takes the colour of its side.
- `src/style.css` and `src/main.js` provide styling and browser interactions.
- `build.mjs` builds the pages, reads GitHub Releases and copies the files for deployment.

## GitHub Pages

In the repository's **Settings → Pages**, set the source to **GitHub Actions**.
The Website workflow deploys after relevant pushes to `main`, after a release
has been published, or on demand through **Actions → Website → Run workflow**.
The workflow gets the path prefix from GitHub. For a custom domain, update
the canonical URL in `site.config.mjs` as well.

Geist and Geist Mono are bundled under the SIL Open Font License
(`src/fonts/OFL.txt`).

## Documentation languages

The guide links to English, French, Spanish, German and Russian editions
under `/guide/{language}/{document}/`. English is built from the Markdown
files in `docs/`. A translation is `src/manual/{language}/{document}.md`,
the same Markdown translated: its first line names the English text it was
made from, and its headings keep the English heading IDs as `{#id}`, so links,
anchors, code and pictures stay the same in every language. A language is
listed once every chapter of it is there.

- `node manual-tool.mjs skeleton <document>` prints the English chapter with
  its heading IDs, the text to translate.
- `node manual-tool.mjs check` lists the translations whose English chapter
  changed since they were made (with the `git diff` that shows what changed),
  and those whose headings differ; `--strict` exits with 1 when there is one.
  The build prints the same list.
- `node manual-tool.mjs stamp <language> <document>` marks a translation as
  made from the current English chapter, once it has been brought up to date.

## Avatar Lab

`site/avatars/` is a standalone page that animates Massif's four mascots and
exports them as animated SVG, WebM with alpha, MP4, GIF, PNG frames and
`.avatar.json`. It is plain HTML, CSS and JavaScript modules with no build and
no dependency: serve the folder (`python3 -m http.server -d site/avatars`) and
open it. The mascots' shapes come from `design/mascots/*/symbol/*.svg`, and
`site/avatars/guide.md` documents the tabs and the file formats.

The site build does not copy it yet, so it is not deployed. To publish it at
`/avatars/`, copy the folder into `dist/avatars` in `build.mjs`.
