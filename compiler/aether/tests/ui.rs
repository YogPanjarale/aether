//! Runs the `.ae` tests in `tests/ui` against the built `aether` binary.
//!
//! `cargo test --test ui` runs them all; `cargo test --test ui -- check/`
//! runs those whose path contains `check/`; `BLESS=1 cargo test --test ui`
//! rewrites the expected output.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap_or(root);
    let config = aether_tests::Config {
        aether: env!("CARGO_BIN_EXE_aether").into(),
        root,
        bless: std::env::var_os("BLESS").is_some_and(|v| v != "0"),
        // cargo passes its own flags (e.g. --nocapture); keep only filters.
        filters: std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect(),
        runtime: aether_tests::build_runtime(),
    };
    if aether_tests::run(&config) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
