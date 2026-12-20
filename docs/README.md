# The Aether Programming Language guide

Source for the Aether guide, a design-stage language guide in the style of the Rust Book and Gleam's docs.

## Build

```sh
npm install        # once: installs `marked` and the TextMate tokenizer
npm run build      # src/**/*.md -> book/**/*.html
npm run watch      # rebuild on every change to src/ or theme/
```

Open `book/index.html` in a browser. The site is fully static and works from `file://`, so search and the theme toggle need no server.

**Live demos.** "Try it in the browser" (`src/getting-started/in-the-browser.md`) runs real compiled Aether programs in frames: the web examples in `../examples/web/`. Each one has a page in `live/<name>/`. The build compiles the program for release with the Aether compiler, into `.live/` (git-ignored, rebuilt when the example or the compiler changes), and copies it beside its page in `book/live/`.

- The compiler is found from `AETHER`, then `$CARGO_TARGET_DIR/debug/aether`, then `../target/debug/aether`, then `aether` on the `PATH`. It needs the browser runtime (`cargo build-browser --release` in `runtime/aether_rt`). Without a compiler, the build warns and the demo pages say they aren't built. On GitHub Pages, `.github/workflows/pages.yml` downloads the newest release and sets `AETHER` to its compiler.
- Browsers don't load WebAssembly modules from `file://`, so the demos need the book served over HTTP: `npx serve book` or `python3 -m http.server -d book`.
- The dashboard demo replays `live/dashboard/eclipse.json`, packets recorded from the simulator. `node live/dashboard/record.mjs` records them again (it runs `aether sim --bridge`; set `AETHER` if `aether` isn't on the `PATH`). With `?local` the page connects to a simulator running with `--bridge 8090` instead.
- Page sources are included with `{{#include path}}` (relative to the page), so the guide shows the examples' real code.

## Layout

| Path | Contents |
| --- | --- |
| `src/SUMMARY.md` | Chapter order and sidebar sections (`# Section`, then `- [Title](file.md)`) |
| `src/**/*.md` | Chapters |
| `theme/` | `style.css`, `app.js` (search, theme, nav), `highlight.js` (build-time highlighting), logo |
| `../editors/vscode/syntaxes/aether.tmLanguage.json` | The grammar `highlight.js` uses for `aether` blocks, shared with the VS Code extension. Change colours by changing scopes there, then the scope-to-class table in `highlight.js` |
| `build.js` | The site generator |
| `course.js` | Turns the course (`../course/`) into pages under `book/course/`, with the same template: its `@run`, `@fig` and `:::` lines become the guide's code blocks, figures and callouts |
| `live/` | The live demos' pages, styles and the dashboard's recording; `.live/` is the build's cache of compiled programs |
| `art/mascots.js` | Draws Ori, the mascot; `build.js` exports the SVGs into `book/assets/mascots/` |
| `art/archive/`, `art/concepts/` | Earlier mascot explorations and concept screenshots; not used by the build |
| `book/` | Generated output; don't edit by hand |

## Writing conventions

- Code fences take a language and optional flags: ` ```aether src/main.ae ` shows a file name, and ` ```aether fails ` adds a "Does not compile" badge.
- Languages: `aether`, `diag` (compiler output), `sh`, `toml`, `text`.
- Callouts: `:::note`, `:::tip`, `:::warning`, `:::design`, `:::planned`, each closed with `:::`. Text after the kind becomes the title, e.g. `:::planned Not yet available`.
- Everything in the guide describes a planned language. Keep outputs labelled as illustrative, and mark designed-but-later features with `:::planned`.
