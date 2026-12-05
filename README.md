# Aether

Aether is a systems programming language for machines that can't afford surprises, such as satellites, robots and flight controllers. It targets real-time embedded hardware first, then WebAssembly in the browser and native servers. Memory, timing, concurrency, hardware access and physical units are part of the type system, so the compiler checks the limits you declare. It either shows a program stays within them or points to exactly where it doesn't.

**Status: design draft.** There is no compiler yet. Everything here describes the language we intend to build.

## What's in this repository

| Path | Contents |
| --- | --- |
| `proposal/` | The competition proposal (`Aether-Proposal.pdf`) and pitch deck (`Aether-Pitch.pptx`) |
| `docs/` | The language guide: 62 pages in the style of the Rust Book, built into a static site |
| `docs/art/` | Ori the mascot (`mascots.js` draws every image), earlier explorations in `archive/` and `concepts/` |
| `design-system/` | The guide's design system: colour, type, spacing and radius tokens, brand book, component previews, logo and mascot files |
| `compiler/`, `tests/ui/` | The compiler, just started (sitting 1): see `DEVELOPING.md` |
| `SPEC.md`, `examples/obc/` | The M1 language specification and the demo program it targets |
| `PLAN.md` | The implementation plan: three milestones (satellite demo, browser, native) in about 113 working sessions |
| `REVIEW.md` | What to check before the first commit, and the open decisions |

## Building the guide

```sh
cd docs
npm install
npm run build        # writes docs/book/
```

Open `docs/book/index.html` in a browser. The site is static and works from `file://`.
