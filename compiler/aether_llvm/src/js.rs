//! The JavaScript boundary (SPEC D.5): calls into JavaScript for
//! `extern "js"` functions, entry points for `@export(js)` functions, and
//! the JavaScript that `aether build` writes beside the `.wasm` module.
//!
//! Values cross as WebAssembly values, the JS ABI:
//!
//! | Aether | WebAssembly | JavaScript |
//! | --- | --- | --- |
//! | `Int8` … `Int32`, `UInt8` … `UInt32` | `i32` | `number` (`>>> 0` for `UInt32`) |
//! | `Int64`, `UInt64` | `i64` | `bigint` |
//! | `Float32`, `Float64` | `f32`, `f64` | `number` |
//! | `Bool` | `i32`, 0 or 1 | `boolean` |
//! | `Str` | `i32` pointer, `i32` length in bytes | `string`, copied |
//! | `&[T]`, `T` a number | `i32` pointer, `i32` length | a typed array: a view into linear memory during the call, or copied in |
//!
//! An `extern "js"` function `f` is an AIR function with no blocks. Its
//! LLVM body converts its arguments and calls the WebAssembly import
//! `js` / `<f's qualified name>`, which the loader provides. An export `f`
//! gets a function `js.<name>` with the JS ABI, exported under that name:
//! it converts, calls `f`, and tells the runtime whether `f` raised. A
//! string result goes through an 8-byte area the caller passes first.
//!
//! Strings and arrays given to an export are copied into the runtime's
//! scratch area (`aether_js_alloc`), which the loader clears before each
//! call.

use std::fmt::Write as _;

use aether_air::{FloatTy, FnId, IntTy, Module, Rvalue, Stmt, Ty, UnOp};
use inkwell::attributes::AttributeLoc;
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum};
use inkwell::values::{BasicMetadataValueEnum, BasicValueEnum, IntValue};
use inkwell::{AddressSpace, IntPredicate};

use crate::func::{basic, load_value, store_value};
use crate::{Codegen, R};

/// How a value crosses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsTy {
    Int {
        bits: u32,
        signed: bool,
    },
    F32,
    F64,
    Bool,
    Str,
    /// A slice of numbers, by element.
    Slice(Elem),
    Unit,
}

/// A slice's element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elem {
    Int { bits: u32, signed: bool },
    F32,
    F64,
}

impl Elem {
    fn array(self) -> &'static str {
        match self {
            Elem::Int {
                bits: 8,
                signed: true,
            } => "Int8Array",
            Elem::Int { bits: 8, .. } => "Uint8Array",
            Elem::Int {
                bits: 16,
                signed: true,
            } => "Int16Array",
            Elem::Int { bits: 16, .. } => "Uint16Array",
            Elem::Int {
                bits: 32,
                signed: true,
            } => "Int32Array",
            Elem::Int { bits: 32, .. } => "Uint32Array",
            Elem::Int { signed: true, .. } => "BigInt64Array",
            Elem::Int { .. } => "BigUint64Array",
            Elem::F32 => "Float32Array",
            Elem::F64 => "Float64Array",
        }
    }
}

fn int(i: IntTy) -> Option<(u32, bool)> {
    (i != IntTy::Size).then(|| (8 * i.bytes(), i.signed()))
}

/// How an AIR type crosses; `None` if it can't (the front end has said so).
pub fn js_ty(t: &Ty) -> Option<JsTy> {
    Some(match t {
        Ty::Int(i) => {
            let (bits, signed) = int(*i)?;
            JsTy::Int { bits, signed }
        }
        Ty::Float(FloatTy::F32) => JsTy::F32,
        Ty::Float(FloatTy::F64) => JsTy::F64,
        Ty::Bool => JsTy::Bool,
        Ty::Str => JsTy::Str,
        Ty::Tuple(ts) if ts.is_empty() => JsTy::Unit,
        // `&var [T]` only in standard modules (the front end checks).
        Ty::Ref { inner, .. } => match &**inner {
            Ty::Slice(e) => JsTy::Slice(match &**e {
                Ty::Int(i) => {
                    let (bits, signed) = int(*i)?;
                    Elem::Int { bits, signed }
                }
                Ty::Float(FloatTy::F32) => Elem::F32,
                Ty::Float(FloatTy::F64) => Elem::F64,
                _ => return None,
            }),
            _ => return None,
        },
        _ => return None,
    })
}

impl<'ctx> Codegen<'ctx, '_> {
    /// The WebAssembly values of a JS ABI type.
    fn wasm_tys(&self, t: JsTy) -> Vec<BasicTypeEnum<'ctx>> {
        let i32t = self.ctx.i32_type().into();
        match t {
            JsTy::Int { bits: 64, .. } => vec![self.ctx.i64_type().into()],
            JsTy::Int { .. } | JsTy::Bool => vec![i32t],
            JsTy::F32 => vec![self.ctx.f32_type().into()],
            JsTy::F64 => vec![self.ctx.f64_type().into()],
            JsTy::Str | JsTy::Slice(_) => vec![i32t, i32t],
            JsTy::Unit => Vec::new(),
        }
    }

    fn sig(&self, f: &aether_air::Function) -> (Vec<JsTy>, JsTy) {
        let params = (1..=f.params as usize)
            .map(|i| js_ty(&f.locals[i].ty).expect("checked by the front end"))
            .collect();
        (params, js_ty(f.ret()).expect("checked by the front end"))
    }

    /// The body of `extern "js"` function `index`: convert, call the
    /// import, convert back. It never raises.
    pub(crate) fn define_import(&mut self, index: usize) -> R<()> {
        let f = &self.air.functions[index];
        let fv = self.fns[index];
        let (params, ret) = self.sig(f);
        let mut raw_params: Vec<BasicMetadataTypeEnum> = Vec::new();
        for p in &params {
            raw_params.extend(self.wasm_tys(*p).into_iter().map(BasicMetadataTypeEnum::from));
        }
        let raw_ty = match self.wasm_tys(ret).first() {
            None => self.ctx.void_type().fn_type(&raw_params, false),
            Some(t) => t.fn_type(&raw_params, false),
        };
        let raw = self
            .module
            .add_function(&format!("aether.import.{}", f.name), raw_ty, None);
        raw.add_attribute(
            AttributeLoc::Function,
            self.ctx.create_string_attribute("wasm-import-module", "js"),
        );
        raw.add_attribute(
            AttributeLoc::Function,
            self.ctx.create_string_attribute("wasm-import-name", &f.name),
        );
        let b = self.ctx.create_builder();
        b.position_at_end(self.ctx.append_basic_block(fv, "start"));
        let has_ret = !self.is_zst(f.ret());
        let i32t = self.ctx.i32_type();
        let mut args: Vec<BasicMetadataValueEnum> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let v = fv.get_nth_param((i + has_ret as usize) as u32).unwrap();
            match p {
                JsTy::Int { bits, signed } if *bits < 32 => {
                    let v = v.into_int_value();
                    args.push(if *signed {
                        b.build_int_s_extend(v, i32t, "")?.into()
                    } else {
                        b.build_int_z_extend(v, i32t, "")?.into()
                    });
                }
                JsTy::Bool => args.push(b.build_int_z_extend(v.into_int_value(), i32t, "")?.into()),
                JsTy::Str | JsTy::Slice(_) => {
                    let fat = b
                        .build_load(self.fat(), v.into_pointer_value(), "")?
                        .into_struct_value();
                    let ptr = b.build_extract_value(fat, 0, "")?.into_pointer_value();
                    let len = b.build_extract_value(fat, 1, "")?.into_int_value();
                    args.push(b.build_ptr_to_int(ptr, i32t, "")?.into());
                    args.push(b.build_int_truncate(len, i32t, "")?.into());
                }
                _ => args.push(v.into()),
            }
        }
        let r = b.build_call(raw, &args, "")?;
        if has_ret {
            let out = fv.get_nth_param(0).unwrap().into_pointer_value();
            let v = basic(r.try_as_basic_value());
            let v: BasicValueEnum = match ret {
                JsTy::Int { bits, .. } if bits < 32 => b
                    .build_int_truncate(v.into_int_value(), self.bits(bits), "")?
                    .into(),
                JsTy::Bool => {
                    let zero = i32t.const_zero();
                    b.build_int_compare(IntPredicate::NE, v.into_int_value(), zero, "")?
                        .into()
                }
                _ => v,
            };
            store_value(self, &b, out, v, f.ret())?;
        }
        b.build_return(Some(&self.ctx.bool_type().const_zero()))?;
        Ok(())
    }

    /// `js.<name>` for each `@export(js)` function.
    pub(crate) fn define_exports(&mut self) -> R<()> {
        for &id in &self.air.js_exports {
            self.define_export(id)?;
        }
        Ok(())
    }

    fn define_export(&mut self, id: FnId) -> R<()> {
        let f = self.air.function(id);
        let target = self.fns[id.0 as usize];
        let (params, ret) = self.sig(f);
        let i32t = self.ctx.i32_type();
        let mut wasm_params: Vec<BasicMetadataTypeEnum> = Vec::new();
        if ret == JsTy::Str {
            // Where the string's pointer and length go.
            wasm_params.push(i32t.into());
        }
        for p in &params {
            wasm_params.extend(self.wasm_tys(*p).into_iter().map(BasicMetadataTypeEnum::from));
        }
        let fn_ty = match ret {
            JsTy::Unit | JsTy::Str => self.ctx.void_type().fn_type(&wasm_params, false),
            t => self.wasm_tys(t)[0].fn_type(&wasm_params, false),
        };
        let short = export_name(&f.name);
        let fv = self.module.add_function(&format!("js.{short}"), fn_ty, None);
        fv.add_attribute(
            AttributeLoc::Function,
            self.ctx
                .create_string_attribute("wasm-export-name", &format!("js.{short}")),
        );
        let b = self.ctx.create_builder();
        let entry = self.ctx.append_basic_block(fv, "start");
        b.position_at_end(entry);
        let mut next = 0u32;
        let mut take = || {
            next += 1;
            fv.get_nth_param(next - 1).unwrap()
        };
        let out = (ret == JsTy::Str).then(|| take().into_int_value());
        let ret_slot = if self.is_zst(f.ret()) {
            None
        } else {
            Some(b.build_alloca(self.llty(f.ret()), "ret")?)
        };
        let mut args: Vec<BasicMetadataValueEnum> = ret_slot.iter().map(|p| (*p).into()).collect();
        for (i, p) in params.iter().enumerate() {
            let ty = &f.locals[i + 1].ty;
            match p {
                JsTy::Int { bits, .. } if *bits < 32 => {
                    let v = take().into_int_value();
                    args.push(b.build_int_truncate(v, self.bits(*bits), "")?.into());
                }
                JsTy::Bool => {
                    let v = take().into_int_value();
                    args.push(
                        b.build_int_compare(IntPredicate::NE, v, i32t.const_zero(), "")?
                            .into(),
                    );
                }
                JsTy::Str | JsTy::Slice(_) => {
                    let (ptr, len) = (take().into_int_value(), take().into_int_value());
                    let ptr = b.build_int_to_ptr(ptr, self.ctx.ptr_type(AddressSpace::default()), "")?;
                    let len = b.build_int_z_extend(len, self.size_ty(), "")?;
                    let fat = self.fat().const_zero();
                    let fat = b.build_insert_value(fat, ptr, 0, "")?;
                    let fat = b.build_insert_value(fat, len, 1, "")?;
                    let slot = b.build_alloca(self.llty(ty), "arg")?;
                    b.build_store(slot, fat)?;
                    args.push(slot.into());
                }
                _ => args.push(take().into()),
            }
        }
        let raised = basic(b.build_call(target, &args, "")?.try_as_basic_value()).into_int_value();
        let flag = b.build_int_z_extend(raised, self.ctx.i8_type(), "")?;
        b.build_call(self.runtime("aether_rt_js_raised"), &[flag.into()], "")?;
        match (ret, ret_slot) {
            (JsTy::Unit, _) | (_, None) => {
                b.build_return(None)?;
            }
            (JsTy::Str, Some(slot)) => {
                let fat = b.build_load(self.fat(), slot, "")?.into_struct_value();
                let ptr = b.build_extract_value(fat, 0, "")?.into_pointer_value();
                let len = b.build_extract_value(fat, 1, "")?.into_int_value();
                let words = b.build_int_to_ptr(out.unwrap(), self.ptr(), "")?;
                b.build_store(words, b.build_ptr_to_int(ptr, i32t, "")?)?;
                let second = unsafe { b.build_in_bounds_gep(i32t, words, &[i32t.const_int(1, false)], "")? };
                b.build_store(second, b.build_int_truncate(len, i32t, "")?)?;
                b.build_return(None)?;
            }
            (t, Some(slot)) => {
                let v = load_value(self, &b, slot, f.ret())?;
                let v: BasicValueEnum = match t {
                    JsTy::Int { bits, signed } if bits < 32 => {
                        let v: IntValue = v.into_int_value();
                        if signed {
                            b.build_int_s_extend(v, i32t, "")?.into()
                        } else {
                            b.build_int_z_extend(v, i32t, "")?.into()
                        }
                    }
                    JsTy::Bool => b.build_int_z_extend(v.into_int_value(), i32t, "")?.into(),
                    _ => v,
                };
                b.build_return(Some(&v))?;
            }
        }
        Ok(())
    }
}

/// The name JavaScript calls an exported function by: its own name, without
/// the module.
pub fn export_name(qualified: &str) -> &str {
    qualified.rsplit('.').next().unwrap_or(qualified)
}

/// Where a JavaScript module is copied to, relative to the loader: the
/// folder `js` beside it.
pub fn module_file(path: &str) -> String {
    format!("js/{}", path.rsplit('/').next().unwrap_or(path))
}

/// A JavaScript expression for a WebAssembly value `v` of type `t` going to
/// JavaScript; `args` are the names of its one or two values.
fn to_js(t: JsTy, args: &[String]) -> String {
    let v = &args[0];
    match t {
        JsTy::Int {
            bits: 32,
            signed: false,
        } => format!("({v} >>> 0)"),
        JsTy::Int {
            bits: 64,
            signed: false,
        } => format!("BigInt.asUintN(64, {v})"),
        JsTy::Bool => format!("({v} !== 0)"),
        JsTy::Str => format!("text({v}, {})", args[1]),
        JsTy::Slice(e) => format!("new {}(memory.buffer, {v}, {})", e.array(), args[1]),
        _ => v.clone(),
    }
}

/// A JavaScript expression for value `v` of type `t` going to WebAssembly,
/// as one value (not for strings or slices).
fn from_js(t: JsTy, v: &str) -> String {
    match t {
        JsTy::Int { bits: 64, .. } => format!("BigInt({v})"),
        JsTy::Bool => format!("({v} ? 1 : 0)"),
        _ => v.to_string(),
    }
}

/// The TypeScript type of a value of type `t`.
fn ts(t: JsTy) -> String {
    match t {
        JsTy::Int { bits: 64, .. } => "bigint".into(),
        JsTy::Int { .. } | JsTy::F32 | JsTy::F64 => "number".into(),
        JsTy::Bool => "boolean".into(),
        JsTy::Str => "string".into(),
        JsTy::Slice(e) => format!("{} | ArrayLike<{}>", e.array(), ts_elem(e)),
        JsTy::Unit => "void".into(),
    }
}

fn ts_elem(e: Elem) -> &'static str {
    match e {
        Elem::Int { bits: 64, .. } => "bigint",
        _ => "number",
    }
}

fn params_of(m: &Module, id: FnId) -> Vec<(String, JsTy)> {
    let f = m.function(id);
    (1..=f.params as usize)
        .map(|i| {
            let name = match &f.locals[i].kind {
                aether_air::LocalKind::Named { name, .. } => name.clone(),
                _ => format!("a{i}"),
            };
            (name, js_ty(&f.locals[i].ty).expect("checked"))
        })
        .collect()
}

/// The loader `<name>.js`: an ES module whose `start()` loads `<name>.wasm`,
/// provides its imports and runs its tasks on the event loop, and which
/// exports each `@export(js)` function.
pub fn loader(name: &str, m: &Module) -> String {
    let used: Vec<&StdJs> = STD_JS.iter().filter(|s| uses(m, s.prefix)).collect();
    let mut dom = String::new();
    if !used.is_empty() {
        dom.push_str("  // Keys for `signal`, shared by the standard modules.\n  let nextKey = 1;\n");
    }
    for s in &used {
        dom.push_str(s.code);
    }
    // The browser runtime's `sin` and `cos` call the page's, so only a
    // program that uses them imports them.
    let trig = if uses_trig(m) {
        "      sin: Math.sin,\n      cos: Math.cos,\n"
    } else {
        ""
    };
    let deliver = if !used.is_empty() {
        "    for (const key of pending.splice(0)) instance.exports.aether_js_signal(key);\n"
    } else {
        ""
    };
    let mut out = format!(
        "// Generated by `aether build`: loads {name}.wasm, runs its tasks on the\n\
         // page's event loop, and connects it with JavaScript.\n\
         //\n\
         //   import {{ start }} from \"./{name}.js\";\n\
         //   const program = await start();   // log lines go to console.log\n\
         //   program.stop();                  // no more tasks run\n"
    );
    let mut modules: Vec<&str> = Vec::new();
    for i in &m.js_imports {
        if let Some(p) = &i.module
            && !modules.contains(&p.as_str())
        {
            modules.push(p);
        }
    }
    for (k, p) in modules.iter().enumerate() {
        let _ = writeln!(out, "import * as js{k} from \"./{}\";", module_file(p));
    }
    out.push_str(LOADER_HELPERS);
    // The imports.
    let mut imports = String::new();
    for i in &m.js_imports {
        let f = m.function(i.function);
        let (params, ret) = (params_of(m, i.function), js_ty(f.ret()).expect("checked"));
        let mut wasm_args = Vec::new();
        let mut js_args = Vec::new();
        for (n, (_, t)) in params.iter().enumerate() {
            let names: Vec<String> = match t {
                JsTy::Str | JsTy::Slice(_) => vec![format!("p{n}"), format!("l{n}")],
                _ => vec![format!("a{n}")],
            };
            js_args.push(to_js(*t, &names));
            wasm_args.extend(names);
        }
        let callee = match &i.module {
            Some(p) => {
                let k = modules.iter().position(|x| x == p).unwrap();
                format!("js{k}.{}", i.name)
            }
            None if let Some(s) = STD_JS.iter().find(|s| f.name.starts_with(s.prefix)) => {
                format!("{}.{}", s.table, i.name)
            }
            None => format!("host(\"{}\")", i.name),
        };
        let call = format!("{callee}({})", js_args.join(", "));
        let body = match ret {
            JsTy::Unit => format!("{{ {call}; }}"),
            t => from_js(t, &call),
        };
        let _ = writeln!(
            imports,
            "      \"{}\": ({}) => {body},",
            f.name,
            wasm_args.join(", ")
        );
    }
    let _ = write!(
        out,
        r#"
export async function start(options = {{}}) {{
  const output = options.output ?? ((line) => console.log(line));
  const given = options.js ?? {{}};
  let timer = null;
  let stopped = false;
  // Signals from JavaScript, delivered at the start of the next step so that
  // they never arrive while a task runs.
  const pending = [];
  const signal = (key) => {{
    pending.push(key);
    if (stopped) return;
    clearTimeout(timer);
    timer = setTimeout(step, 0);
  }};
  const host = (name) => {{
    const f = given[name] ?? globalThis[name];
    if (typeof f !== "function") throw new Error(`aether: no JavaScript function \`${{name}}\`; pass it in start({{ js: {{ ${{name}} }} }})`);
    return f;
  }};
{dom}  const imports = {{
    aether: {{
      now: () => performance.now(),
      write: (ptr, len) => output(text(ptr, len)),
{trig}    }},
    js: {{
{imports}    }},
  }};
  const result = options.wasm
    ? await WebAssembly.instantiate(options.wasm, imports)
    : await WebAssembly.instantiateStreaming(fetch(new URL("{name}.wasm", import.meta.url)), imports);
  instance = result.instance;
  memory = instance.exports.memory;
  const step = () => {{
    if (stopped) return;
{deliver}    const wait = instance.exports.aether_step();
    if (wait >= 0) timer = setTimeout(step, wait);
  }};
  instance.exports.main(0, 0);
  step();
  return {{
    stop() {{
      stopped = true;
      clearTimeout(timer);
    }},
  }};
}}
"#
    );
    // The exports.
    for &id in &m.js_exports {
        let f = m.function(id);
        let short = export_name(&f.name);
        let params = params_of(m, id);
        let ret = js_ty(f.ret()).expect("checked");
        let names: Vec<&str> = params.iter().map(|(n, _)| n.as_str()).collect();
        let mut body = String::new();
        let mut args = Vec::new();
        if ret == JsTy::Str {
            body.push_str("  const out = scratch(8, 8);\n");
            args.push("out".to_string());
        }
        for (n, t) in &params {
            match t {
                JsTy::Str => {
                    let _ = writeln!(body, "  const [{n}_p, {n}_l] = lendText({n});");
                    args.extend([format!("{n}_p"), format!("{n}_l")]);
                }
                JsTy::Slice(e) => {
                    let _ = writeln!(body, "  const [{n}_p, {n}_l] = lendArray({}, {n});", e.array());
                    args.extend([format!("{n}_p"), format!("{n}_l")]);
                }
                t => args.push(from_js(*t, n)),
            }
        }
        let _ = writeln!(body, "  const r = ex[\"js.{short}\"]({});", args.join(", "));
        body.push_str("  fault();\n");
        match ret {
            JsTy::Unit => {}
            JsTy::Str => body.push_str(
                "  const w = new Uint32Array(memory.buffer, out, 2);\n  return text(w[0], w[1]);\n",
            ),
            t => {
                let _ = writeln!(body, "  return {};", to_js(t, &["r".to_string()]));
            }
        }
        let body: String = body.lines().map(|l| format!("  {l}\n")).collect();
        let _ = write!(
            out,
            "\nexport function {short}({}) {{\n  const ex = ready();\n  const depth = enter();\n  try {{\n{body}  }} finally {{\n    ex.aether_js_leave(depth);\n  }}\n}}\n",
            names.join(", ")
        );
    }
    out
}

/// A standard module whose `extern "js"` functions the loader supplies
/// itself: the prefix of their qualified names, the JavaScript object that
/// has them, and the code that makes it.
struct StdJs {
    prefix: &'static str,
    table: &'static str,
    code: &'static str,
}

const STD_JS: &[StdJs] = &[
    StdJs {
        prefix: "web.dom.",
        table: "dom",
        code: DOM,
    },
    StdJs {
        prefix: "net.ws.",
        table: "ws",
        code: WS,
    },
];

/// Whether the program calls JavaScript functions named `prefix...`.
fn uses(m: &Module, prefix: &str) -> bool {
    m.js_imports
        .iter()
        .any(|i| m.function(i.function).name.starts_with(prefix))
}

/// Whether the program calls `x.sin()` or `x.cos()`.
fn uses_trig(m: &Module) -> bool {
    m.functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.stmts)
        .any(|s| matches!(s, Stmt::Assign(_, Rvalue::Unary(UnOp::Sin | UnOp::Cos, _))))
}

/// Whether the program uses a standard module that signals tasks from
/// JavaScript (`web.dom`, `net.ws`), so the module exports
/// `aether_js_signal`.
pub fn uses_signals(m: &Module) -> bool {
    STD_JS.iter().any(|s| uses(m, s.prefix))
}

/// The JavaScript side of `net.ws` (SPEC D.7). Sockets are kept in a
/// table and named by their index. What arrives waits in each socket's
/// queue until a task takes it; every change signals the socket's key.
const WS: &str = r#"  const sockets = [null];
  const ws = {
    ws_open: (url) => {
      const s = { key: nextKey++, state: 0, queue: [], socket: null };
      sockets.push(s);
      const wake = () => signal(s.key);
      try {
        const w = new WebSocket(url);
        w.binaryType = "arraybuffer";
        s.socket = w;
        w.onopen = () => { s.state = 1; wake(); };
        w.onmessage = (e) => {
          s.queue.push(typeof e.data === "string"
            ? { kind: 1, bytes: encoder.encode(e.data) }
            : { kind: 2, bytes: new Uint8Array(e.data) });
          wake();
        };
        w.onerror = () => { s.state = 2; wake(); };
        w.onclose = () => { s.state = 2; wake(); };
      } catch {
        s.state = 2;
      }
      return sockets.length - 1;
    },
    ws_key: (h) => sockets[h].key,
    // 0 connecting, 1 open, 2 closed or failed.
    ws_state: (h) => sockets[h].state,
    ws_send_binary: (h, bytes) => {
      const s = sockets[h];
      if (s.state !== 1) return false;
      s.socket.send(bytes.slice());
      return true;
    },
    ws_send_text: (h, text) => {
      const s = sockets[h];
      if (s.state !== 1) return false;
      s.socket.send(text);
      return true;
    },
    // The next message's kind: 1 text, 2 binary; 3 closed; 0 nothing yet.
    ws_peek: (h) => {
      const s = sockets[h];
      if (s.queue.length > 0) return s.queue[0].kind;
      return s.state === 2 ? 3 : 0;
    },
    ws_length: (h) => sockets[h].queue[0]?.bytes.length ?? 0,
    // Takes the next message, copying what fits into `buf`.
    ws_take: (h, buf) => {
      const message = sockets[h].queue.shift();
      if (!message) return 0;
      const n = Math.min(message.bytes.length, buf.length);
      buf.set(message.bytes.subarray(0, n));
      return n;
    },
    ws_close: (h) => { sockets[h].socket?.close(); },
  };
"#;

/// The JavaScript side of `web.dom` (SPEC D.6). Elements are kept in a
/// table and named by their index, a handle; 0 is no element. Handles are
/// never reused.
const DOM: &str = r#"  const elements = [null];
  const handles = new Map();
  const handle = (e) => {
    if (!e) return 0;
    let h = handles.get(e);
    if (h === undefined) {
      h = elements.length;
      elements.push(e);
      handles.set(e, h);
    }
    return h;
  };
  const doc = () => {
    if (!globalThis.document) throw new Error("aether: `web.dom` needs a page: there is no `document`");
    return globalThis.document;
  };
  const EVENTS = [null, "click", "input", "change", "submit", "keydown"];
  const listening = new Map();
  const dom = {
    dom_query: (selector) => handle(doc().querySelector(selector)),
    dom_create: (tag) => handle(doc().createElement(tag)),
    dom_body: () => handle(doc().body),
    dom_set_text: (h, text) => { elements[h].textContent = text; },
    dom_set_text_utf8: (h, bytes) => { elements[h].textContent = decoder.decode(bytes); },
    dom_set_int: (h, n) => { elements[h].textContent = String(n); },
    dom_set_number: (h, x, digits) => { elements[h].textContent = x.toFixed(digits); },
    dom_set_attr: (h, name, value) => { elements[h].setAttribute(name, value); },
    dom_set_class: (h, name, on) => { elements[h].classList.toggle(name, on); },
    dom_append: (parent, child) => { elements[parent].appendChild(elements[child]); },
    dom_remove: (h) => { elements[h].remove(); },
    dom_clear: (h) => { elements[h].replaceChildren(); },
    dom_value_number: (h) => {
      const v = elements[h].value;
      return v === "" || v == null ? NaN : Number(v);
    },
    // The key `signal` sends for `event` on element `h`; the listener is
    // added the first time.
    dom_listen: (h, event) => {
      const id = `${h}:${event}`;
      let key = listening.get(id);
      if (key === undefined) {
        key = nextKey++;
        listening.set(id, key);
        const name = EVENTS[event];
        elements[h].addEventListener(name, (e) => {
          if (name === "submit") e.preventDefault();
          signal(key);
        });
      }
      return key;
    },
  };
"#;

/// What every loader has: the instance, and moving values in and out of
/// linear memory.
const LOADER_HELPERS: &str = r#"
let instance = null;
let memory = null;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

// A string in linear memory.
const text = (ptr, len) => decoder.decode(new Uint8Array(memory.buffer, ptr, len));

// The instance's exports, once `start()` has finished.
function ready() {
  if (!instance) throw new Error("aether: call start() before calling the program's functions");
  return instance.exports;
}

// Begins a call into the program; `aether_js_leave` ends it.
function enter() {
  const depth = instance.exports.aether_js_enter();
  if (depth < 0) throw new RangeError("aether: calls between JavaScript and the program nest too deep (16)");
  return depth;
}

// Room in the runtime's scratch area for this call's arguments.
function scratch(bytes, align) {
  const p = instance.exports.aether_js_alloc(bytes, align);
  if (bytes > 0 && p === 0) throw new RangeError("aether: the arguments don't fit in the scratch area (64 KiB)");
  return p;
}

// A string copied into the scratch area: [pointer, length in bytes].
function lendText(s) {
  const bytes = encoder.encode(String(s));
  const p = scratch(bytes.length, 1);
  new Uint8Array(memory.buffer, p, bytes.length).set(bytes);
  return [p, bytes.length];
}

// An array of numbers copied into the scratch area: [pointer, length].
function lendArray(T, a) {
  const p = scratch(a.length * T.BYTES_PER_ELEMENT, T.BYTES_PER_ELEMENT);
  new T(memory.buffer, p, a.length).set(a);
  return [p, a.length];
}

// Throws the fault the last call raised, if it raised one.
function fault() {
  const n = instance.exports.aether_js_fault();
  if (n > 0) {
    const e = new Error(text(instance.exports.aether_js_fault_text(), n));
    e.name = "AetherFault";
    throw e;
  }
}
"#;

/// `<name>.d.ts`: TypeScript types for the loader.
pub fn types(m: &Module) -> String {
    let mut out = String::from(
        "// Generated by `aether build`: the types of the loader beside it.\n\n\
         export interface Program {\n  /** No more tasks run. */\n  stop(): void;\n}\n\n\
         export interface Options {\n\
         \x20 /** The module's bytes, instead of fetching the `.wasm` file beside the loader. */\n\
         \x20 wasm?: BufferSource;\n\
         \x20 /** Where log and fault lines go (default `console.log`). */\n\
         \x20 output?: (line: string) => void;\n\
         \x20 /** `extern \"js\"` functions without `@js(module)`; otherwise they're looked up on `globalThis`. */\n\
         \x20 js?: Record<string, (...args: any[]) => any>;\n\
         }\n\n\
         /** Loads the module and starts the program's tasks. */\n\
         export function start(options?: Options): Promise<Program>;\n",
    );
    for &id in &m.js_exports {
        let f = m.function(id);
        let params: Vec<String> = params_of(m, id)
            .into_iter()
            .map(|(n, t)| format!("{n}: {}", ts(t)))
            .collect();
        let ret = ts(js_ty(f.ret()).expect("checked"));
        let _ = write!(
            out,
            "\n/** If it raises a fault, throws an `Error` named `AetherFault` whose message is the fault, such as `ArithmeticFault`. */\nexport function {}({}): {ret};\n",
            export_name(&f.name),
            params.join(", ")
        );
    }
    out
}
