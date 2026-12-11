//! Project mode (SPEC 11.3): a directory with `aether.toml` and
//! `src/main.ae`, found from the current directory or one above it, so
//! commands can be run without a file.
//!
//! M1 reads a small part of the manifest: `[package] name` (required) and
//! `version`, and `[target] profile`, `arch` and `board`, which must say
//! what M1 supports if they're given. Other keys and sections, which the
//! guide describes for later milestones, are ignored with a warning.

// A manifest error is reported once and ends the command, so its size
// doesn't matter.
#![allow(clippy::result_large_err)]

use std::path::{Path, PathBuf};

use aether_diag::Diagnostic;

pub const MANIFEST: &str = "aether.toml";

#[derive(Debug, PartialEq)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    /// `src/main.ae`, as a path to show: relative to the current directory
    /// when the project is in it.
    pub entry: String,
    /// `[budget] download`, in bytes (SPEC D.9).
    pub download: Option<u64>,
}

/// What the compiler reads from a manifest.
#[derive(Debug, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub download: Option<u64>,
}

impl Project {
    /// Where `build` puts the program: `target/host/debug` for SimSat,
    /// `target/rp2040/debug` for the Shrike-Lite, `target/wasm32/debug` for
    /// a web page (`release` for release builds).
    pub fn out_dir(&self, target: aether_air::backend::Target, release: bool) -> PathBuf {
        let arch = match target {
            aether_air::backend::Target::SimSat | aether_air::backend::Target::Host => "host",
            t => t.name(),
        };
        self.root
            .join("target")
            .join(arch)
            .join(if release { "release" } else { "debug" })
    }
}

/// Finds the project around `cwd`. `Ok(None)`: there isn't one. Warnings
/// about the manifest are returned with it.
pub fn find(cwd: &Path) -> Result<Option<(Project, Vec<Diagnostic>)>, Diagnostic> {
    let Some(root) = cwd.ancestors().find(|d| d.join(MANIFEST).is_file()) else {
        return Ok(None);
    };
    let manifest = root.join(MANIFEST);
    let text = std::fs::read_to_string(&manifest)
        .map_err(|e| Diagnostic::error(format!("cannot read `{}`: {e}", manifest.display())))?;
    let shown = show(&manifest, cwd);
    let (Manifest { name, download }, warnings) = read_manifest(&text, &shown)?;
    let main = root.join("src").join("main.ae");
    if !main.is_file() {
        return Err(
            Diagnostic::error(format!("the project `{name}` has no `src/main.ae`"))
                .note(format!("its manifest is {shown}")),
        );
    }
    Ok(Some((
        Project {
            root: root.to_path_buf(),
            name,
            entry: show(&main, cwd),
            download,
        },
        warnings,
    )))
}

/// `path` relative to `cwd` if it's inside it, with `/` separators.
fn show(path: &Path, cwd: &Path) -> String {
    let p = path.strip_prefix(cwd).unwrap_or(path);
    p.to_string_lossy().replace('\\', "/")
}

/// Reads the manifest: the package name, and warnings for what M1
/// ignores. `file` names it in messages.
pub fn read_manifest(text: &str, file: &str) -> Result<(Manifest, Vec<Diagnostic>), Diagnostic> {
    let mut section = String::new();
    let mut name = None;
    let mut download = None;
    let mut warnings = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        let at = || format!("{file}:{n}");
        if let Some(s) = line.strip_prefix('[') {
            let Some(s) = s.strip_suffix(']') else {
                return Err(Diagnostic::error(format!(
                    "{}: a section header needs a closing `]`",
                    at()
                )));
            };
            section = s.trim().to_string();
            if !matches!(section.as_str(), "package" | "target" | "dependencies" | "budget") {
                warnings.push(Diagnostic::warning(format!(
                    "{}: `[{section}]` isn't used by this version of the compiler, so it's ignored",
                    at()
                )));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(Diagnostic::error(format!("{}: expected `key = value`", at())));
        };
        let key = key.trim();
        let value = value.trim();
        let string = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
        match (section.as_str(), key) {
            ("package", "name") => {
                let Some(v) = string.filter(|v| valid_name(v)) else {
                    return Err(Diagnostic::error(format!(
                        "{}: `name` must be a quoted name of letters, digits and `_`, such as \"obc\"",
                        at()
                    )));
                };
                name = Some(v.to_string());
            }
            ("package", "version" | "edition") => {
                if string.is_none() {
                    return Err(Diagnostic::error(format!(
                        "{}: `{key}` must be a quoted string",
                        at()
                    )));
                }
            }
            ("target", "profile" | "arch" | "board") => {
                // The source's `import boards.X` decides the target; these
                // only have to name one this compiler has.
                let wants: &[&str] = match key {
                    "profile" => &["realtime", "wasm-browser", "native"],
                    "arch" => &["host", "rp2040", "wasm32"],
                    _ => &["SimSat", "ShrikeLite"],
                };
                if !string.is_some_and(|v| wants.contains(&v)) {
                    let listed: Vec<String> = wants.iter().map(|w| format!("`{key} = \"{w}\"`")).collect();
                    return Err(Diagnostic::error(format!(
                        "{}: this version of the compiler supports only {}",
                        at(),
                        match listed.split_last() {
                            Some((last, rest)) if !rest.is_empty() =>
                                format!("{} or {last}", rest.join(", ")),
                            _ => listed.join(""),
                        }
                    )));
                }
            }
            // `obc = { path = "../obc" }`: imports of `obc.x` load that
            // project's `src/x.ae` (SPEC 11.3).
            ("dependencies", _) => {
                let parsed = aether_resolve::program::dependency(line);
                if !parsed.is_some_and(|(n, _)| valid_name(&n)) {
                    return Err(Diagnostic::error(format!(
                        "{}: a dependency is written `name = {{ path = \"dir\" }}`, such as `obc = {{ path = \"../obc\" }}`",
                        at()
                    )));
                }
            }
            // `download = "150 KiB"`: a web page's files after gzip.
            ("budget", "download") => match string.and_then(parse_size) {
                Some(n) => download = Some(n),
                None => {
                    return Err(Diagnostic::error(format!(
                        "{}: `download` must be a quoted size, such as \"150 KiB\"",
                        at()
                    )));
                }
            },
            ("package" | "target" | "budget", _) => warnings.push(Diagnostic::warning(format!(
                "{}: `{key}` isn't used by this version of the compiler, so it's ignored",
                at()
            ))),
            // A key in an ignored section was warned about with it.
            _ => {}
        }
    }
    let name = name.ok_or_else(|| Diagnostic::error(format!("{file}: `[package]` needs a `name`")))?;
    Ok((Manifest { name, download }, warnings))
}

/// `"150 KiB"`, `"2 MiB"`, `"900 B"`: a whole number of bytes, KiB or MiB.
fn parse_size(s: &str) -> Option<u64> {
    let (n, unit) = s.trim().split_once(' ').unwrap_or((s.trim(), "B"));
    let n: u64 = n.parse().ok()?;
    let scale = match unit.trim() {
        "B" => 1,
        "KiB" => 1024,
        "MiB" => 1024 * 1024,
        _ => return None,
    };
    n.checked_mul(scale)
}

/// Strips a `#` comment that isn't inside a string.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// A package name: letters, digits and `_`, starting with a letter.
pub fn valid_name(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `aether new <name>`: a project with the heartbeat program from the
/// guide's "Hello, Satellite".
pub fn create(dir: &Path, name: &str) -> Result<(), Diagnostic> {
    if !valid_name(name) {
        return Err(Diagnostic::error(format!(
            "`{name}` isn't a valid project name: use letters, digits and `_`, starting with a letter"
        )));
    }
    if dir.exists() {
        return Err(Diagnostic::error(format!("`{}` already exists", dir.display())));
    }
    let system = system_name(name);
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[target]\nprofile = \"realtime\"\narch = \"host\"\nboard = \"SimSat\"\n"
    );
    let main = format!(
        "import boards.SimSat

@profile(realtime)
system {system} {{
    board = SimSat.take()

    task heartbeat every 1 s deadline 100 ms priority 1
        owns led = board.pins.pa5.into_output()
        state beats: UInt32 = 0
    {{
        led.toggle()
        beats += 1
        log.info(\"heartbeat {{beats}}\")
    }}
}}
"
    );
    let io = |e: std::io::Error| Diagnostic::error(format!("cannot create `{}`: {e}", dir.display()));
    std::fs::create_dir_all(dir.join("src")).map_err(io)?;
    std::fs::write(dir.join(MANIFEST), manifest).map_err(io)?;
    std::fs::write(dir.join("src").join("main.ae"), main).map_err(io)?;
    std::fs::write(dir.join(".gitignore"), "/target\n").map_err(io)?;
    Ok(())
}

/// `hello_sat` → `HelloSat`.
fn system_name(name: &str) -> String {
    name.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_read() {
        let (manifest, warnings) = read_manifest(
            "# the demo\n[package]\nname = \"obc\" # inline\nversion = \"0.1.0\"\n\n[target]\nprofile = \"realtime\"\nrtos = \"freertos\"\n\n[budget]\nflash = \"512 KiB\"\n",
            "aether.toml",
        )
        .unwrap();
        assert_eq!(
            manifest,
            Manifest {
                name: "obc".into(),
                download: None
            }
        );
        let w: Vec<String> = warnings.iter().map(|d| d.message.clone()).collect();
        assert_eq!(
            w,
            [
                "aether.toml:8: `rtos` isn't used by this version of the compiler, so it's ignored",
                "aether.toml:11: `flash` isn't used by this version of the compiler, so it's ignored",
            ]
        );
        let e = read_manifest("[target]\narch = \"thumbv7em\"\n", "m.toml").unwrap_err();
        assert_eq!(
            e.message,
            "m.toml:2: this version of the compiler supports only `arch = \"host\"`, `arch = \"rp2040\"` or `arch = \"wasm32\"`"
        );
        assert_eq!(
            read_manifest("[package]\n", "m.toml").unwrap_err().message,
            "m.toml: `[package]` needs a `name`"
        );
        assert!(read_manifest("[package]\nname = \"9lives\"\n", "m.toml").is_err());
        let (_, w) = read_manifest(
            "[package]\nname = \"dash\"\n[dependencies]\nobc = { path = \"../obc\" }\n",
            "m.toml",
        )
        .unwrap();
        assert!(w.is_empty());
        let (m, _) = read_manifest(
            "[package]\nname = \"p\"\n[budget]\ndownload = \"150 KiB\"\n",
            "m.toml",
        )
        .unwrap();
        assert_eq!(m.download, Some(150 * 1024));
        assert_eq!(
            read_manifest(
                "[package]\nname = \"p\"\n[budget]\ndownload = \"150 KB\"\n",
                "m.toml"
            )
            .unwrap_err()
            .message,
            "m.toml:4: `download` must be a quoted size, such as \"150 KiB\""
        );
        assert_eq!(
            read_manifest(
                "[package]\nname = \"dash\"\n[dependencies]\nobc = \"1.0\"\n",
                "m.toml"
            )
            .unwrap_err()
            .message,
            "m.toml:4: a dependency is written `name = { path = \"dir\" }`, such as `obc = { path = \"../obc\" }`"
        );
    }

    #[test]
    fn system_names() {
        assert_eq!(system_name("hello_sat"), "HelloSat");
        assert_eq!(system_name("obc"), "Obc");
    }
}
