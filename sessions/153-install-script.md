# Sitting 153: the install script

**The goal:** part of D4 (`DISTRIBUTION.md`). Installing v0.0.1 took six commands, with the version written in four of them. This sitting adds one line that does it:

```sh
curl -fsSL https://raw.githubusercontent.com/YogPanjarale/aether/main/dist/install.sh | sh
```

It works once `dist/install.sh` is on `main`; the docs say so until then. No compiler, `PLAN.md` or `SPEC.md` changes.

## Done

- **`dist/install.sh`**, in POSIX `sh`:
  - **Checks first, before any download or new folder:** Linux on x86-64, glibc 2.39 or later (`getconf`, else `ldd --version`), and `curl` or `wget`, `tar`, `xz` and `sha256sum`. Windows shells are sent to WSL; macOS is told there's no release yet; an old glibc is told that only a newer distribution helps.
  - **Finds the newest release,** or takes `AETHER_VERSION` (`0.0.1` or `v0.0.1`).
  - **Downloads the archive and its `.sha256`,** and refuses to unpack on a mismatch.
  - **Installs in `~/.aether`,** or `AETHER_HOME`: one folder per version in `versions/`, and a link, `current`, to the one in use. It unpacks in a temporary folder inside `AETHER_HOME`, so putting a version in place is one rename. A trap removes the temporary folder.
  - **Runs `aether --version`.** If a shared library is missing, it names it and prints `sudo apt install libffi8 libzstd1 libxml2`. It never runs `sudo`.
  - **Prints the PATH line** and how to uninstall. It doesn't edit shell profiles.
  - **Does nothing if cut off:** everything is in functions, and `main` is called on the last line.
- **`dist/install-test.sh`:** tests it offline in a few seconds, with small made-up releases behind `file://` and stand-ins for `uname`, `getconf` and `ldd`. It isn't part of `cargo test` or CI.
- **Docs:** the one line, above the manual steps, in `README.md`, `QUICKSTART.md` and the guide's installation page. `DISTRIBUTION.md`'s "Today" section described the time before D1 (no download, linking with `cc` and Visual Studio); it now says what works and what users still need.

## Decided

- **The newest release comes from the API's list, not `releases/latest`.** GitHub leaves pre-releases out of `latest`, and every 0.x version is one. The script takes the first release in the list with an archive for this platform, using `grep` and `sed`, so a release without one is skipped. Without a token the API allows 60 requests an hour per address; if it fails, the script reads the releases' Atom feed.
- **Pre-releases count as newest.** That's the only kind there is now. Once 1.0 is out, the default should probably prefer stable releases.
- **`~/.aether`, not `~/.local`:** everything is in one folder that's easy to remove, and the PATH line stays the same from version to version.
- **`current` only moves to a compiler that runs.** If a library is missing, the new version stays unpacked, the link doesn't change, and running the script again finishes without a second download.
- **It deletes only its own temporary folder.** Old versions are kept, and a `current` it didn't make stops it.
- **The checksum catches damage, not a break-in.** The `.sha256` comes from the same release as the archive. Signed releases would be a separate step.

## Checks

Against the published v0.0.1, with `AETHER_HOME` in a scratch folder, on Ubuntu 24.04 in WSL:

- **A fresh install:** 26 seconds, `aether 0.0.1`, 205 MB. A second run, through a pipe, found it there and took 0.2 seconds.
- **The archive with one byte changed:** `error: the archive's checksum is wrong, so it wasn't installed.`, exit 1, and `AETHER_HOME` left empty.
- **glibc 2.35 (a stand-in `getconf`):** `error: this system has glibc 2.35, and the compiler needs 2.39 or later.`, exit 1, nothing made.
- **macOS (a stand-in `uname`):** `error: Aether isn't available for macOS yet.`, exit 1.
- **With `wget` and no `curl`:** installed, from a local HTTP server holding the same archive.
- **The installed compiler:** `aether new hello_sat` and `aether sim --for 3s` printed the three heartbeats in `QUICKSTART.md`, and a native program built and ran (`hello from the installed compiler`). With PATH set to a folder that doesn't exist, so no `cc` or linker could be found, it still simulated, and built Linux, Windows, web and RP2040 programs. `dist/smoke.sh` passed on it.
- **`dist/install-test.sh`** passed with `sh` (dash), `dash` and `bash`. `dash -n` and `bash -n` are clean.

## Not done

- **A clean machine or container.** Docker isn't connected to this WSL and Podman isn't installed, so the script has only run on a machine that already had the libraries. The missing-library message was tested with stand-ins only. This is what's left of D4, with the extension offering a download.
- **The `curl` line itself,** from `raw.githubusercontent.com`: the script isn't on `main` yet. It was run with `cat dist/install.sh | sh`.
- **`shellcheck`** isn't installed here.
- **Real Windows shells, macOS, ARM and musl systems:** stand-ins only.
- **`cargo test`** wasn't run: no Rust code changed.
- **The guide's roadmap page** (`docs/src/appendix/roadmap.md`) still lists the install script as next.
