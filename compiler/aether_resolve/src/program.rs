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
}

/// The real file system.
pub struct RealFs;

impl FileSystem for RealFs {
    fn read(&self, path: &str) -> io::Result<String> {
        std::fs::read_to_string(path)
    }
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

    let mut next = 0;
    while next < program.files.len() {
        let file = FileId(next as u32);
        next += 1;
        for i in 0..program.file(file).ast.imports.len() {
            let target = resolve_import(&mut program, &mut diags, &mut known, fs, &dir, file, i);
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

fn resolve_import(
    program: &mut Program,
    diags: &mut Vec<Diagnostic>,
    known: &mut HashMap<String, ModuleId>,
    fs: &dyn FileSystem,
    dir: &str,
    from: FileId,
    index: usize,
) -> Option<ModuleId> {
    let import = &program.file(from).ast.imports[index];
    let (first, last) = (import.path.first()?, import.path.last()?);
    if import.path.iter().any(|s| s.name.is_empty()) {
        return None; // a parse error, already reported
    }
    let span = Span::new(first.span.lo as usize, last.span.hi as usize);
    let dotted: Vec<&str> = import.path.iter().map(|s| s.name.as_str()).collect();
    let dotted = dotted.join(".");
    let path = format!("{dir}{}.ae", dotted.replace('.', "/"));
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
            return Some(id);
        }
        if let Some(&(_, file, text)) = STANDARD_SOURCES.iter().find(|(p, ..)| *p == dotted) {
            let id = add_file(program, diags, dotted.clone(), SourceFile::new(file, text));
            known.insert(dotted, id);
            return Some(id);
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
            return None;
        };
        let id = ModuleId(program.modules.len() as u32);
        program.modules.push(Module {
            name: dotted.clone(),
            source: ModuleSource::Builtin(builtin),
        });
        known.insert(dotted, id);
        return Some(id);
    }

    if let Some(&id) = known.get(&path) {
        return Some(id);
    }
    match fs.read(&path) {
        Ok(text) => {
            let id = add_file(program, diags, dotted, SourceFile::new(path.clone(), text));
            known.insert(path, id);
            Some(id)
        }
        Err(e) => {
            let label = if e.kind() == io::ErrorKind::NotFound {
                format!("no file `{path}`")
            } else {
                format!("cannot read `{path}`: {e}")
            };
            diags.push(source.primary(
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
