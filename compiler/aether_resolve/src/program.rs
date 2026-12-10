//! Loading a program: the entry file and every module it imports (SPEC 1).

use std::collections::HashMap;
use std::io;

use aether_diag::Diagnostic;
use aether_syntax::{SourceFile, Span, ast};

use crate::builtins::{BuiltinModule, STANDARD_MODULES, STANDARD_ROOTS, STANDARD_SOURCES};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

/// Where a module's items come from.
pub enum ModuleSource {
    File(FileId),
    Builtin(&'static BuiltinModule),
}

pub struct Module {
    /// `sensors`, `drivers.adc`, `boards.SimSat`. The entry module is named
    /// after its file: `main`.
    pub name: String,
    pub source: ModuleSource,
}

pub struct ProgramFile {
    pub source: SourceFile,
    pub ast: ast::File,
    pub module: ModuleId,
    /// For each of `ast.imports`, the module it loads, or `None` if loading
    /// failed (the error is already reported).
    pub imports: Vec<Option<ModuleId>>,
}

/// A whole program: every file it consists of, in load order (the entry
/// file first), and every module, built-in ones included.
pub struct Program {
    pub files: Vec<ProgramFile>,
    pub modules: Vec<Module>,
}

impl Program {
    pub fn file(&self, id: FileId) -> &ProgramFile {
        &self.files[id.0 as usize]
    }

    pub fn module(&self, id: ModuleId) -> &Module {
        &self.modules[id.0 as usize]
    }

    /// The position of a diagnostic's file in load order, for sorting.
    pub fn file_order(&self, name: &str) -> usize {
        self.files
            .iter()
            .position(|f| f.source.name == name)
            .unwrap_or(usize::MAX)
    }
}

/// How the loader reads files, so tests can supply them from memory.
pub trait FileSystem {
    fn read(&self, path: &str) -> io::Result<String>;

    /// The source directory (ending in `/`) of the package `name`, if the
    /// project holding `dir` lists it under `[dependencies]` (SPEC 11.3).
    fn package(&self, _dir: &str, _name: &str) -> Option<String> {
        None
    }
}

/// The real file system.
pub struct RealFs;

impl FileSystem for RealFs {
    fn read(&self, path: &str) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn package(&self, dir: &str, name: &str) -> Option<String> {
        let start = std::path::Path::new(if dir.is_empty() { "." } else { dir });
        let root = start.ancestors().find(|d| d.join("aether.toml").is_file())?;
        let text = std::fs::read_to_string(root.join("aether.toml")).ok()?;
        let (_, path) = dependencies(&text).into_iter().find(|(n, _)| n == name)?;
        let src = root.join(path).join("src");
        let mut s = src.to_string_lossy().replace('\\', "/");
        s.push('/');
        Some(s)
    }
}

/// A manifest's `[dependencies]`: `name = { path = "dir" }` lines, as
/// (name, dir) pairs. Lines of other shapes are left out; the command's
/// manifest check reports them.
pub fn dependencies(manifest: &str) -> Vec<(String, String)> {
    let mut section = "";
    let mut out = Vec::new();
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.trim();
            continue;
        }
        if section != "dependencies" {
            continue;
        }
        if let Some(dep) = dependency(line) {
            out.push(dep);
        }
    }
    out
}

/// `name = { path = "dir" }`.
pub fn dependency(line: &str) -> Option<(String, String)> {
    let (name, value) = line.split_once('=')?;
    let inner = value.trim().strip_prefix('{')?.strip_suffix('}')?;
    let (key, path) = inner.split_once('=')?;
    if key.trim() != "path" {
        return None;
    }
    let path = path.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some((name.trim().to_string(), path.to_string()))
}

/// Files held in memory, keyed by path. For tests.
#[derive(Default)]
pub struct MemoryFs(pub HashMap<String, String>);

impl FileSystem for MemoryFs {
    fn read(&self, path: &str) -> io::Result<String> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

/// Parses `entry` and every module it imports, directly or not. Returns the
/// program and the lexer, parser and import errors of every file.
pub fn load(entry: SourceFile, fs: &dyn FileSystem) -> (Program, Vec<Diagnostic>) {
    let dir = match entry.name.rfind('/') {
        Some(i) => entry.name[..=i].to_string(),
        None => String::new(),
    };
    let stem = entry.name[dir.len()..]
        .strip_suffix(".ae")
        .unwrap_or(&entry.name[dir.len()..])
        .to_string();

    let mut program = Program {
        files: Vec::new(),
        modules: Vec::new(),
    };
    let mut diags = Vec::new();
    // Module key (a file path, or a standard module's dotted path) to id.
    let mut known: HashMap<String, ModuleId> = HashMap::new();
    known.insert(entry.name.clone(), ModuleId(0));
    add_file(&mut program, &mut diags, stem, entry);
    // Each file's base: the directory its imports are found in, and the
    // prefix of their module names (`obc.` in a dependency `obc`).
    let mut bases = vec![Base {
        dir: dir.clone(),
        prefix: String::new(),
        root: dir,
    }];

    let mut next = 0;
    while next < program.files.len() {
        let file = FileId(next as u32);
        next += 1;
        for i in 0..program.file(file).ast.imports.len() {
            let base = bases[file.0 as usize].clone();
            let before = program.files.len();
            let (target, new) = resolve_import(&mut program, &mut diags, &mut known, fs, &base, file, i);
            if program.files.len() > before {
                bases.push(new.unwrap_or(base));
            }
            program.files[file.0 as usize].imports.push(target);
        }
    }
    (program, diags)
}

fn add_file(
    program: &mut Program,
    diags: &mut Vec<Diagnostic>,
    name: String,
    source: SourceFile,
) -> ModuleId {
    let (ast, errors) = aether_syntax::parse_source(&source);
    diags.extend(errors);
    let module = ModuleId(program.modules.len() as u32);
    let file = FileId(program.files.len() as u32);
    program.modules.push(Module {
        name,
        source: ModuleSource::File(file),
    });
    program.files.push(ProgramFile {
        source,
        ast,
        module,
        imports: Vec::new(),
    });
    module
}

/// Where a file's imports are found.
#[derive(Clone)]
struct Base {
    /// The directory of its package's modules, ending in `/` (or empty).
    dir: String,
    /// Prefixed to the module names, for a dependency's modules.
    prefix: String,
    /// The entry file's directory, for finding the project's manifest.
    root: String,
}

/// Finds and loads the module an import names. With a new file from a
/// dependency, also gives that file's base.
fn resolve_import(
    program: &mut Program,
    diags: &mut Vec<Diagnostic>,
    known: &mut HashMap<String, ModuleId>,
    fs: &dyn FileSystem,
    base: &Base,
    from: FileId,
    index: usize,
) -> (Option<ModuleId>, Option<Base>) {
    let import = &program.file(from).ast.imports[index];
    let (Some(first), Some(last)) = (import.path.first(), import.path.last()) else {
        return (None, None);
    };
    if import.path.iter().any(|s| s.name.is_empty()) {
        return (None, None); // a parse error, already reported
    }
    let span = Span::new(first.span.lo as usize, last.span.hi as usize);
    let dotted: Vec<&str> = import.path.iter().map(|s| s.name.as_str()).collect();
    let dotted = dotted.join(".");
    // `obc.telemetry`, where the project depends on `obc`: its
    // `src/telemetry.ae`, whose own imports stay in `obc`.
    if import.path.len() > 1
        && !STANDARD_ROOTS.contains(&first.name.as_str())
        && let Some(dir) = fs.package(&base.root, &first.name)
    {
        let rest: Vec<&str> = import.path[1..].iter().map(|s| s.name.as_str()).collect();
        let path = format!("{dir}{}.ae", rest.join("/"));
        let new = Base {
            dir,
            prefix: format!("{}.", first.name),
            root: base.root.clone(),
        };
        let name = format!("{}.{}", first.name, rest.join("."));
        return (
            load_file(program, diags, known, fs, from, span, &path, name, &dotted),
            Some(new),
        );
    }
    let path = format!("{}{}.ae", base.dir, dotted.replace('.', "/"));
    let source = &program.file(from).source;

    if STANDARD_ROOTS.contains(&first.name.as_str()) {
        if fs.read(&path).is_ok() {
            diags.push(
                source
                    .primary(
                        Diagnostic::error(format!("`{dotted}` is the name of a standard module"))
                            .with_code("E0112"),
                        span,
                        "imports the standard module",
                    )
                    .note(format!(
                        "the file `{path}` has the same name; rename it, because `{}.*` is reserved for modules that ship with the compiler",
                        first.name
                    )),
            );
        }
        if let Some(&id) = known.get(&dotted) {
            return (Some(id), None);
        }
        if let Some(&(_, file, text)) = STANDARD_SOURCES.iter().find(|(p, ..)| *p == dotted) {
            let id = add_file(program, diags, dotted.clone(), SourceFile::new(file, text));
            known.insert(dotted, id);
            return (Some(id), None);
        }
        let Some(builtin) = STANDARD_MODULES.iter().find(|m| m.path == dotted) else {
            let names: Vec<String> = STANDARD_MODULES
                .iter()
                .map(|m| m.path)
                .chain(STANDARD_SOURCES.iter().map(|(p, ..)| *p))
                .map(|p| format!("`{p}`"))
                .collect();
            diags.push(
                source
                    .primary(
                        Diagnostic::error(format!("there is no standard module `{dotted}`"))
                            .with_code("E0112"),
                        span,
                        "not a standard module",
                    )
                    .note(format!("the standard modules are {}", and_list(&names))),
            );
            return (None, None);
        };
        let id = ModuleId(program.modules.len() as u32);
        program.modules.push(Module {
            name: dotted.clone(),
            source: ModuleSource::Builtin(builtin),
        });
        known.insert(dotted, id);
        return (Some(id), None);
    }

    let name = format!("{}{dotted}", base.prefix);
    (
        load_file(program, diags, known, fs, from, span, &path, name, &dotted),
        None,
    )
}

/// Loads the module file `path` as module `name`, once; `dotted` is how the
/// import wrote it.
#[allow(clippy::too_many_arguments)]
fn load_file(
    program: &mut Program,
    diags: &mut Vec<Diagnostic>,
    known: &mut HashMap<String, ModuleId>,
    fs: &dyn FileSystem,
    from: FileId,
    span: Span,
    path: &str,
    name: String,
    dotted: &str,
) -> Option<ModuleId> {
    if let Some(&id) = known.get(path) {
        return Some(id);
    }
    match fs.read(path) {
        Ok(text) => {
            let id = add_file(program, diags, name, SourceFile::new(path.to_string(), text));
            known.insert(path.to_string(), id);
            Some(id)
        }
        Err(e) => {
            let label = if e.kind() == io::ErrorKind::NotFound {
                format!("no file `{path}`")
            } else {
                format!("cannot read `{path}`: {e}")
            };
            diags.push(program.file(from).source.primary(
                Diagnostic::error(format!("cannot find module `{dotted}`")).with_code("E0112"),
                span,
                label,
            ));
            None
        }
    }
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_dependencies() {
        let m = "[package]\nname = \"dash\"\n\n[dependencies]\nobc = { path = \"../../obc\" } # the satellite\nbad = \"1.0\"\n\n[target]\nx = { path = \"no\" }\n";
        assert_eq!(dependencies(m), [("obc".to_string(), "../../obc".to_string())]);
    }
}
