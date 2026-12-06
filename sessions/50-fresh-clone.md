# Sitting 50: the quickstart and demo from a fresh clone

## Done

- **A fresh clone,** built with an empty `CARGO_TARGET_DIR`, as `QUICKSTART.md` says. `cargo build` took 25 s here, with LLVM already installed, and built `libaether_rt.a` next to `aether`. The quickstart's steps then worked as written: `aether new`, `sim --for 3s`, `report schedule` and `explain`, plus the demo's `sim`, `--trace` and `--trace-file`.
- **Found: `./demo.sh` failed with "permission denied".** The repository has `core.fileMode = false` (it lives on NTFS), so git never recorded the executable bit. The README, `DEMO.md` and the script's header now run it as `bash demo.sh`. The owner can also record the bit with `git update-index --chmod=+x examples/obc/demo.sh`.
- With that, the demo run from the fresh clone matches `demo.expected` exactly, and leaves the clone clean. Pausing mode works with Enter piped in. The whole script runs in under 2 s, so the five minutes is the talking.

**Still needs a person:** a spoken rehearsal of `DEMO.md`, and trying the VS Code extension on the demo project.
