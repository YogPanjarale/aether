//! The board's USB serial port, from the PC: reading its lines for
//! `aether monitor`, and the 1200-baud touch that restarts it into its
//! boot loader for `aether flash`.
//!
//! The runtime's USB device has Raspberry Pi's vendor ID and the Pico SDK's
//! serial product ID (`2e8a:000a`, see `runtime/aether_rt/src/rp2040/usb.rs`).
//! On Linux it's `/dev/serial/by-id/usb-Aether_…`. In WSL the port is a
//! Windows `COM` port, so PowerShell opens it and passes lines on: a bridge
//! that needs nothing installed.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// Finds the board's port and prints its lines, as UTF-8, until killed.
/// Exits 3 if there's no board.
const READ_PS: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$dev = Get-CimInstance Win32_PnPEntity | Where-Object { $_.PNPDeviceID -like 'USB\VID_2E8A&PID_000A*' -and $_.Name -match '\(COM\d+\)' } | Select-Object -First 1
if (-not $dev) { [Console]::Error.WriteLine('no board on USB serial'); exit 3 }
$null = $dev.Name -match '\((COM\d+)\)'
$p = New-Object System.IO.Ports.SerialPort $Matches[1],115200
$p.DtrEnable = $true
$p.Encoding = [Text.Encoding]::UTF8
$p.NewLine = "`n"
$p.Open()
while ($true) { [Console]::Out.WriteLine($p.ReadLine()); [Console]::Out.Flush() }
"#;

/// Opens the board's port at 1200 baud and closes it: the board restarts
/// into its boot loader. Exits 3 if there's no board.
const TOUCH_PS: &str = r#"
$dev = Get-CimInstance Win32_PnPEntity | Where-Object { $_.PNPDeviceID -like 'USB\VID_2E8A&PID_000A*' -and $_.Name -match '\(COM\d+\)' } | Select-Object -First 1
if (-not $dev) { exit 3 }
$null = $dev.Name -match '\((COM\d+)\)'
$p = New-Object System.IO.Ports.SerialPort $Matches[1],1200
$p.DtrEnable = $false
try { $p.Open(); Start-Sleep -Milliseconds 200; $p.Close() } catch {}
exit 0
"#;

pub fn in_wsl() -> bool {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .is_ok_and(|r| r.to_lowercase().contains("microsoft"))
}

pub fn powershell() -> Command {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command"]);
    c
}

/// The board's port on Linux.
fn linux_port() -> Option<PathBuf> {
    std::fs::read_dir("/dev/serial/by-id")
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().contains("Aether"))
        })
}

/// Starts reading the board's lines: a process whose stdout is the lines.
pub fn open() -> Result<Child, String> {
    if in_wsl() {
        return powershell()
            .arg(READ_PS)
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run `powershell.exe`: {e}"));
    }
    let port = linux_port().ok_or("no board on USB serial (nothing in /dev/serial/by-id named Aether)")?;
    // Raw mode, so the tty neither echoes nor rewrites line endings.
    let _ = Command::new("stty")
        .arg("-F")
        .arg(&port)
        .args(["raw", "-echo"])
        .status();
    Command::new("cat")
        .arg(&port)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot read `{}`: {e}", port.display()))
}

/// Asks a running board to restart into its boot loader. False if no
/// board was found on USB serial.
pub fn touch() -> bool {
    if in_wsl() {
        return powershell()
            .arg(TOUCH_PS)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    }
    let Some(port) = linux_port() else { return false };
    Command::new("stty")
        .arg("-F")
        .arg(&port)
        .args(["1200", "hupcl"])
        .status()
        .is_ok_and(|s| s.success())
}
