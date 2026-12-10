# Aether

Aether is a systems programming language for machines that can't afford surprises, such as satellites, robots and flight controllers. It targets real-time embedded hardware first, then WebAssembly in the browser and native servers. Memory, timing, concurrency, hardware access and physical units are part of the type system, so the compiler checks the limits you declare. It either shows a program stays within them or points to exactly where it doesn't.

**Status: in development.** The design is written (`docs/`), and the compiler for the first milestone, a satellite demo, is being built, following `PLAN.md`. It checks the M1 language in `SPEC.md` and compiles programs into executables that run on a simulator on the host (`aether sim`), with simulated timing, a simulated ground link and scripted sensor inputs. Real hardware, the browser and native servers come later. The guide describes the whole language as intended, not what the compiler accepts today.

## Try it

`QUICKSTART.md` builds the compiler and runs a first program. Then the satellite demo:

```sh
cd examples/obc
aether sim                              # 10 simulated seconds; the ground station prints each telemetry packet
aether sim --script test/eclipse.sim    # a sagging battery, a lost link and a failing ADC
aether report schedule                  # response-time analysis of the five tasks
bash demo.sh                            # the 5-minute demo in DEMO.md, including seven rejected mistakes
```

## What's in this repository

| Path | Contents |
| --- | --- |
| `proposal/` | The competition proposal (`Aether-Proposal.pdf`) and pitch deck (`Aether-Pitch.pptx`) |
| `docs/` | The language guide: 62 pages in the style of the Rust Book, built into a static site |
| `docs/art/` | Ori the mascot (`mascots.js` draws every image), earlier explorations in `archive/` and `concepts/` |
| `design-system/` | The guide's design system: colour, type, spacing and radius tokens, brand book, component previews, logo and mascot files |
| `compiler/`, `tests/ui/` | The compiler (Rust, with LLVM) and its `.ae` tests: see `DEVELOPING.md` |
| `runtime/` | The runtime compiled programs link with, including the simulator |
| `SPEC.md`, `examples/obc/` | The M1 language specification and the demo program it targets |
| `QUICKSTART.md`, `DEMO.md` | Building the compiler and a first program; the M1 and M2 demos and their scripts |
| `PLAN.md` | The implementation plan: three milestones (satellite demo, browser, native) in about 113 working sessions |
| `REVIEW.md` | What to check before the first commit, and the open decisions |

## Building the guide

```sh
cd docs
npm install
npm run build        # writes docs/book/
```

Open `docs/book/index.html` in a browser. The site is static and works from `file://`.
