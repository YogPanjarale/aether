# Rebuilding the Aether course

The course is Markdown chapters, Python figure scripts and a build script that prints the book with headless Chrome. Every program the chapters show lives in `../examples/`, with its recorded output beside it.

## Layout

| Path | Contents |
| --- | --- |
| `chapters/NN-*.md` | The ten chapters; `a-`, `b-`, `c-*.md` are the appendices |
| `front.html` | The cover and the "Before you start" page |
| `style.css` | Page layout, fonts, code and output boxes |
| `figures/figNN.py` | One script per chapter; each writes SVGs into `figures/svg/` with the helper `figures/svg.py` |
| `run_examples.py` | Runs every example and records its output |
| `build.py` | Builds the HTML, prints the PDFs and splits them per chapter |
| `../examples/NN/` | The programs: `name.ae`, and `name.out` with the exact commands and output |
| `../pdf/` | The output: one PDF per chapter and appendix, and `aether-course-complete.pdf`. Ignored by git |
| `web-home.md` | The course's first page on the web |

## On the web

The guide's build (`cd docs && npm run build`) also makes the course's web pages, in `docs/book/course/`, from the same chapters, examples and figures (`docs/course.js`). It needs no Python: the figures' SVGs in `figures/svg/` are kept in the repository, so after changing a figure script, run it (or `build.py`) before building the site.

## What you need

- The Aether compiler, built as `QUICKSTART.md` in the repository says, with the browser and Linux runtimes (`cargo build-browser`, `cargo build-os`). `run_examples.py` uses `~/.cache/aether-target/debug/aether`, or the path in the environment variable `AETHER`, and puts its folder first on `PATH`.
- `nc`, `redis-cli` and Node (22 or newer, for its built-in `WebSocket`), for the server and page examples.
- Python 3 with `markdown` and `pymupdf`, in a virtual environment:

  ```sh
  python3 -m venv /tmp/aether-book-venv
  /tmp/aether-book-venv/bin/pip install markdown pymupdf
  ```

- Google Chrome. `build.py` uses the Windows Chrome from WSL (`/mnt/c/Program Files/Google/Chrome/Application/chrome.exe`) and the Windows fonts Cambria, Segoe UI and Cascadia Mono; change `CHROME` at the top of `build.py` for another setup.

## Running the examples

From `examples/`:

```sh
/tmp/aether-book-venv/bin/python ../src/run_examples.py          # every example
/tmp/aether-book-venv/bin/python ../src/run_examples.py 07/ 09/kv  # those whose path contains a filter
```

Each `.ae` file ends with `//!` lines that say what to run: `check`, `sim <args>`, `report <kind>`, `native [args]` (build for Linux and run), `web` (build for a page and list the files), `explain <code>`, `fmt`, or `$ <shell command>`. A `.cmds` file is a list of shell commands. Each example runs in a copy of its folder under `scratch/run/`, and its output, with the commands, goes to `name.out` beside it. Simulator output is the same on every run; Linux and Node output contains wall-clock times, which differ.

## Building the PDFs

From the course's top folder:

```sh
/tmp/aether-book-venv/bin/python src/build.py
```

It runs the figure scripts, turns the chapters into one HTML file (`scratch/build/book.html`), prints it twice with Chrome to fill in the contents page's page numbers, adds the running headers, and writes `pdf/`. `--html` stops after the HTML. In the chapters, these lines pull in examples and figures:

| Line | Gives |
| --- | --- |
| `@run 03/name.ae` | the program, then its recorded output |
| `@code 03/name.ae [a-b]` | the program, or lines a to b |
| `@out 03/name [n,m]` | the recorded output, or its nth and mth commands |
| `@pair 03/a.ae 03/b.ae` | two programs side by side, then their outputs |
| `@fig name Caption` | `figures/svg/name.svg`, numbered |
| `::: note|tip|mistake|warning|planned|objectives [Title]` … `:::` | a box |

The `scratch/` folder is temporary and can be deleted.
