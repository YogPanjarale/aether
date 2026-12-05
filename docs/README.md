# The Aether Programming Language guide

Source for the Aether guide, a design-stage language guide in the style of the Rust Book and Gleam's docs.

## Build

```sh
npm install        # once: installs `marked` and the TextMate tokenizer
npm run build      # src/**/*.md -> book/**/*.html
npm run watch      # rebuild on every change to src/ or theme/
```

Open `book/index.html` in a browser. The site is fully static and works from `file://`, so search and the theme toggle need no server.

## Layout

| Path | Contents |
| --- | --- |
| `src/SUMMARY.md` | Chapter order and sidebar sections (`# Section`, then `- [Title](file.md)`) |
| `src/**/*.md` | Chapters |
| `theme/` | `style.css`, `app.js` (search, theme, nav), `highlight.js` (build-time highlighting), logo |
| `../editors/vscode/syntaxes/aether.tmLanguage.json` | The grammar `highlight.js` uses for `aether` blocks, shared with the VS Code extension. Change colours by changing scopes there, then the scope-to-class table in `highlight.js` |
| `build.js` | The site generator |
| `art/mascots.js` | Draws Ori, the mascot; `build.js` exports the SVGs into `book/assets/mascots/` |
| `art/archive/`, `art/concepts/` | Earlier mascot explorations and concept screenshots; not used by the build |
| `book/` | Generated output; don't edit by hand |

## Writing conventions

- Code fences take a language and optional flags: ` ```aether src/main.ae ` shows a file name, and ` ```aether fails ` adds a "Does not compile" badge.
- Languages: `aether`, `diag` (compiler output), `sh`, `toml`, `text`.
- Callouts: `:::note`, `:::tip`, `:::warning`, `:::design`, `:::planned`, each closed with `:::`. Text after the kind becomes the title, e.g. `:::planned Not yet available`.
- Everything in the guide describes a planned language. Keep outputs labelled as illustrative, and mark designed-but-later features with `:::planned`.
