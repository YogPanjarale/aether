//! `aether flash`: copies a built `.uf2` file to an RP2040 board in USB
//! boot mode.
//!
//! In boot mode (hold BOOTSEL while plugging the board in) the RP2040's
//! boot ROM shows a USB drive labelled `RPI-RP2`; copying a `.uf2` file to
//! it writes the flash and restarts the board. On Linux the drive is
//! mounted under `/media` or `/run/media`. In WSL it's a Windows drive,
//! found and written through PowerShell.
//!
//! A board already running an Aether program is first asked over USB
//! serial to restart into its boot loader (see `serial`), so it needs no
//! button.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// The boot ROM's drive label.
const LABEL: &str = "RPI-RP2";

/// How long to wait for the board to appear.
const WAIT: Duration = Duration::from_secs(120);

/// Where the board's boot drive is.
enum Drive {
    /// A mounted directory (Linux).
    Mounted(PathBuf),
    /// A Windows drive letter (WSL).
    Windows(char),
}

/// Copies `image` to the board, waiting for it to appear in boot mode.
pub fn flash(image: &Path) -> Result<(), String> {
    let start = Instant::now();
    let mut told = false;
    // A board running an Aether program restarts into its boot loader
    // when asked over USB serial; one that isn't needs BOOTSEL.
    if find().is_none() && crate::serial::touch() {
        eprintln!("Restarting the board into its boot loader");
    }
    let drive = loop {
        if let Some(d) = find() {
            break d;
        }
        if start.elapsed() >= WAIT {
            return Err(format!(
                "no board in USB boot mode (a drive labelled `{LABEL}`) after {} s",
                WAIT.as_secs()
            ));
        }
        if !told {
            eprintln!("Waiting for the board: hold BOOTSEL while plugging it in");
            told = true;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let name = image.file_name().unwrap_or_default();
    match drive {
        Drive::Mounted(dir) => std::fs::copy(image, dir.join(name))
            .map(drop)
            .map_err(|e| format!("cannot copy to `{}`: {e}", dir.display())),
        Drive::Windows(letter) => {
            let windows = Command::new("wslpath")
                .arg("-w")
                .arg(image)
                .output()
                .map_err(|e| format!("cannot run `wslpath`: {e}"))?;
            let windows = String::from_utf8_lossy(&windows.stdout).trim().to_string();
            let script = format!(
                "Copy-Item -LiteralPath '{}' -Destination '{letter}:\\'",
                windows.replace('\'', "''")
            );
            let out = powershell(&script)?;
            if out.status.success() {
                Ok(())
            } else {
                Err(format!(
                    "copying to drive {letter}: failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ))
            }
        }
    }
}

/// The board's boot drive, if it's attached.
fn find() -> Option<Drive> {
    let user = std::env::var("USER").unwrap_or_default();
    let mounted = [
        PathBuf::from(format!("/media/{user}/{LABEL}")),
        PathBuf::from(format!("/run/media/{user}/{LABEL}")),
        PathBuf::from(format!("/media/{LABEL}")),
    ];
    if let Some(dir) = mounted.into_iter().find(|d| d.join("INFO_UF2.TXT").is_file()) {
        return Some(Drive::Mounted(dir));
    }
    if !crate::serial::in_wsl() {
        return None;
    }
    let out = powershell(&format!(
        "(Get-Volume -FileSystemLabel '{LABEL}' -ErrorAction SilentlyContinue).DriveLetter"
    ))
    .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .chars()
        .next()
        .filter(char::is_ascii_alphabetic)
        .map(Drive::Windows)
}

fn powershell(script: &str) -> Result<std::process::Output, String> {
    crate::serial::powershell()
        .arg(script)
        .output()
        .map_err(|e| format!("cannot run `powershell.exe`: {e}"))
}
