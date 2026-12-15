//! Stack use (SPEC 10.1): each function's frame, from LLVM, and the
//! deepest call path below each function.
//!
//! LLVM measures a frame when it lays it out. A function with the
//! attribute `"warn-stack-size"` gets a warning when its frame is larger
//! than the limit, and the warning gives the size. With a limit of 0 every
//! frame that uses the stack is reported, so a diagnostic handler on the
//! context collects them while the object file is written.
//!
//! A call to a function uses the return address the call pushes, the
//! function's frame, and the deepest of the calls it makes.
//! Calls into the runtime count as nothing: its frames are Rust's, and
//! aren't measured here. The call graph has no cycles, since recursion is
//! `E0503`; a cycle would be a bug and is reported as one.
//!
//! A call through a function value (SPEC F.9) may reach:
//!
//! - any function of its type that's used as a value without an
//!   environment (`f.fn`, closures that capture nothing): those can be
//!   kept anywhere;
//! - any closure of its type that captures, written by a function on the
//!   path of calls being measured, and not already running. A closure that
//!   captures is a borrow, so it's called only while the function that
//!   wrote it is running. It can't be re-entered while it runs: nothing it
//!   can reach holds it (the borrow rules keep it from capturing the
//!   variable it's bound to, and a closure's type can't name itself).
//!
//! A cycle can still come from functions kept as values; that's reported.

use std::collections::HashMap;
use std::ffi::{CStr, c_void};

use inkwell::attributes::AttributeLoc;
use inkwell::context::{AsContextRef, Context};
use inkwell::module::Module;
use inkwell::values::AsValueRef;
use llvm_sys::core::{
    LLVMContextGetDiagnosticHandler, LLVMContextSetDiagnosticHandler, LLVMDisposeMessage,
    LLVMGetBasicBlockParent, LLVMGetCalledFunctionType, LLVMGetCalledValue, LLVMGetDiagInfoDescription,
    LLVMGetFirstUse, LLVMGetInstructionParent, LLVMGetNextUse, LLVMGetUser, LLVMGetValueName2,
    LLVMGlobalGetValueType, LLVMIsACallInst, LLVMIsAFunction, LLVMIsAInstruction,
};
use llvm_sys::prelude::LLVMDiagnosticInfoRef;
use llvm_sys::prelude::{LLVMTypeRef, LLVMValueRef};

use aether_air::backend;

/// What a call pushes besides the callee's frame: the return address.
const CALL: u64 = 8;

extern "C" fn collect(info: LLVMDiagnosticInfoRef, out: *mut c_void) {
    let out = unsafe { &mut *(out as *mut Vec<String>) };
    let text = unsafe { LLVMGetDiagInfoDescription(info) };
    if !text.is_null() {
        out.push(unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned());
        unsafe { LLVMDisposeMessage(text) };
    }
}

/// The functions AIR makes values of (SPEC F.9) or puts in vtables (F.12),
/// by name: whether each captures (has an environment). Other functions whose address is taken,
/// such as task and `par` bodies, are called only by the runtime.
pub(crate) fn scoped(air: &aether_air::Module) -> HashMap<String, bool> {
    let mut out = HashMap::new();
    for f in &air.functions {
        for b in &f.blocks {
            for s in &b.stmts {
                if let aether_air::Stmt::Assign(_, aether_air::Rvalue::Closure { func, env }) = s {
                    let name = air.function(*func).name.clone();
                    let captures = env.is_some() || out.get(&name).copied().unwrap_or(false);
                    out.insert(name, captures);
                }
            }
        }
    }
    // A vtable's methods are reached through `dyn` calls (SPEC F.12).
    for v in &air.vtables {
        for f in &v.methods {
            out.entry(air.function(*f).name.clone()).or_insert(false);
        }
    }
    out
}

/// `stack frame size (N) exceeds limit (0) in function 'name'`.
fn parse(message: &str) -> Option<(String, u64)> {
    let rest = message.split("stack frame size (").nth(1)?;
    let (n, rest) = rest.split_once(')')?;
    let name = rest.split("in function '").nth(1)?.strip_suffix('\'')?;
    Some((name.to_string(), n.parse().ok()?))
}

/// Runs `emit` (which writes the object code) while measuring frames, then
/// gives the stack a call to each function defined in the module uses, by
/// name, in bytes.
pub(crate) fn measure(
    context: &Context,
    module: &Module,
    values: &HashMap<String, bool>,
    emit: impl FnOnce() -> Result<(), backend::Error>,
) -> Result<HashMap<String, u64>, backend::Error> {
    let limit = context.create_string_attribute("warn-stack-size", "0");
    for f in module.get_functions() {
        if f.count_basic_blocks() > 0 {
            f.add_attribute(AttributeLoc::Function, limit);
        }
    }
    let mut messages: Vec<String> = Vec::new();
    let ctx = context.as_ctx_ref();
    let result = unsafe {
        let previous = LLVMContextGetDiagnosticHandler(ctx);
        LLVMContextSetDiagnosticHandler(
            ctx,
            Some(collect),
            &mut messages as *mut Vec<String> as *mut c_void,
        );
        let result = emit();
        LLVMContextSetDiagnosticHandler(ctx, previous, std::ptr::null_mut());
        result
    };
    result?;
    let frames: HashMap<String, u64> = messages.iter().filter_map(|m| parse(m)).collect();

    // The functions whose address is taken, with their types, and where:
    // what a call through a value may reach.
    let name_of = |v: LLVMValueRef| {
        let mut len = 0;
        let name = unsafe { LLVMGetValueName2(v, &mut len) };
        let name = unsafe { std::slice::from_raw_parts(name as *const u8, len) };
        String::from_utf8_lossy(name).into_owned()
    };
    let mut g = Graph {
        frames,
        ..Graph::default()
    };
    for f in module.get_functions() {
        if f.count_basic_blocks() == 0 {
            continue;
        }
        let fv = f.as_value_ref();
        let name = name_of(fv);
        let Some(&captures) = values.get(&name) else {
            continue;
        };
        let ty = unsafe { LLVMGlobalGetValueType(fv) };
        g.types.insert(name.clone(), ty);
        if !captures {
            g.free.push((ty, name));
            continue;
        }
        // Where a closure that captures is written: the function each
        // instruction using its address is in.
        let mut u = unsafe { LLVMGetFirstUse(fv) };
        while !u.is_null() {
            let user = unsafe { LLVMGetUser(u) };
            let called = unsafe { !LLVMIsACallInst(user).is_null() && LLVMGetCalledValue(user) == fv };
            let block = if unsafe { LLVMIsAInstruction(user).is_null() } {
                std::ptr::null_mut()
            } else {
                unsafe { LLVMGetInstructionParent(user) }
            };
            if !called && !block.is_null() {
                let maker = name_of(unsafe { LLVMGetBasicBlockParent(block) });
                let made = g.made.entry(maker).or_default();
                if !made.contains(&name) {
                    made.push(name.clone());
                }
            }
            u = unsafe { LLVMGetNextUse(u) };
        }
    }

    // The call graph, by name.
    for f in module.get_functions() {
        if f.count_basic_blocks() == 0 {
            continue;
        }
        let mut callees = Vec::new();
        let mut through = Vec::new();
        for bb in f.get_basic_blocks() {
            let mut i = bb.get_first_instruction();
            while let Some(instr) = i {
                let v = instr.as_value_ref();
                if unsafe { !LLVMIsACallInst(v).is_null() } {
                    let callee = unsafe { LLVMGetCalledValue(v) };
                    if !callee.is_null() && unsafe { !LLVMIsAFunction(callee).is_null() } {
                        callees.push(name_of(callee));
                    } else if !callee.is_null() {
                        let t = unsafe { LLVMGetCalledFunctionType(v) };
                        if !through.contains(&t) {
                            through.push(t);
                        }
                    }
                }
                i = instr.get_next_instruction();
            }
        }
        let name = f.get_name().to_string_lossy().into_owned();
        g.calls.insert(name.clone(), callees);
        g.through.insert(name, through);
    }

    let mut deepest: HashMap<String, u64> = HashMap::new();
    let names: Vec<String> = g.calls.keys().cloned().collect();
    let mut memo = HashMap::new();
    for name in names {
        let d = g.depth(&name, &mut Vec::new(), &mut Vec::new(), &mut memo)?;
        deepest.insert(name, d);
    }
    Ok(deepest)
}

/// The functions of a module that can be measured, and how they call
/// each other.
#[derive(Default)]
struct Graph {
    frames: HashMap<String, u64>,
    /// Direct calls.
    calls: HashMap<String, Vec<String>>,
    /// The types of the calls through values each function makes.
    through: HashMap<String, Vec<LLVMTypeRef>>,
    /// The closures that capture each function writes.
    made: HashMap<String, Vec<String>>,
    /// Functions used as values without an environment, with their types.
    free: Vec<(LLVMTypeRef, String)>,
    types: HashMap<String, LLVMTypeRef>,
}

impl Graph {
    /// The stack a call of `name` uses, with the closures in `live`
    /// written by the functions on `path` and callable through values.
    fn depth(
        &self,
        name: &str,
        live: &mut Vec<String>,
        path: &mut Vec<String>,
        memo: &mut HashMap<(String, Vec<String>), u64>,
    ) -> Result<u64, backend::Error> {
        // Declared only: the runtime or an intrinsic.
        let Some(callees) = self.calls.get(name) else {
            return Ok(0);
        };
        let mut key_live: Vec<String> = live.iter().filter(|c| !path.contains(c)).cloned().collect();
        key_live.sort();
        let key = (name.to_string(), key_live);
        if let Some(&d) = memo.get(&key) {
            return Ok(d);
        }
        if let Some(start) = path.iter().position(|p| p == name) {
            // The front end rejects recursion (`E0503`), so only functions
            // kept as values can close a cycle.
            let mut cycle: Vec<String> = path[start..].iter().map(|p| format!("`{p}`")).collect();
            cycle.push(format!("`{name}`"));
            return Err(backend::Error::new(format!(
                "the stack can't be measured: calls through function values may reach each other ({})\n\
                 note: a call through a `fn` value may reach any function of its type that the program uses as a value\n\
                 help: call the function directly instead of through a value, or pass a closure",
                cycle.join(" -> ")
            )));
        }
        path.push(name.to_string());
        let before = live.len();
        for c in self.made.get(name).into_iter().flatten() {
            if !live.contains(c) {
                live.push(c.clone());
            }
        }
        let mut below = 0;
        let mut result = Ok(());
        for c in callees {
            if self.calls.contains_key(c) {
                match self.depth(c, live, path, memo) {
                    Ok(d) => below = below.max(d),
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
        }
        if result.is_ok() {
            let mut targets: Vec<String> = Vec::new();
            for t in self.through.get(name).into_iter().flatten() {
                targets.extend(self.free.iter().filter(|(ft, _)| ft == t).map(|(_, n)| n.clone()));
                targets.extend(
                    live.iter()
                        .filter(|c| self.types.get(*c) == Some(t) && !path.contains(c))
                        .cloned(),
                );
            }
            for c in targets {
                match self.depth(&c, live, path, memo) {
                    Ok(d) => below = below.max(d),
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
        }
        live.truncate(before);
        path.pop();
        result?;
        let d = CALL + self.frames.get(name).copied().unwrap_or(0) + below;
        memo.insert(key, d);
        Ok(d)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn llvm_messages_parse() {
        assert_eq!(
            super::parse("stack frame size (56) exceeds limit (0) in function 'main.Obc.sample.body'"),
            Some(("main.Obc.sample.body".into(), 56))
        );
        assert_eq!(super::parse("something else"), None);
    }
}
