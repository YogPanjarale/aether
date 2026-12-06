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

use std::collections::HashMap;
use std::ffi::{CStr, c_void};

use inkwell::attributes::AttributeLoc;
use inkwell::context::{AsContextRef, Context};
use inkwell::module::Module;
use inkwell::values::AsValueRef;
use llvm_sys::core::{
    LLVMContextGetDiagnosticHandler, LLVMContextSetDiagnosticHandler, LLVMDisposeMessage, LLVMGetCalledValue,
    LLVMGetDiagInfoDescription, LLVMGetValueName2, LLVMIsACallInst, LLVMIsAFunction,
};
use llvm_sys::prelude::LLVMDiagnosticInfoRef;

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

    // The call graph, by name.
    let mut calls: HashMap<String, Vec<String>> = HashMap::new();
    for f in module.get_functions() {
        if f.count_basic_blocks() == 0 {
            continue;
        }
        let mut callees = Vec::new();
        for bb in f.get_basic_blocks() {
            let mut i = bb.get_first_instruction();
            while let Some(instr) = i {
                let v = instr.as_value_ref();
                if unsafe { !LLVMIsACallInst(v).is_null() } {
                    let callee = unsafe { LLVMGetCalledValue(v) };
                    if !callee.is_null() && unsafe { !LLVMIsAFunction(callee).is_null() } {
                        let mut len = 0;
                        let name = unsafe { LLVMGetValueName2(callee, &mut len) };
                        let name = unsafe { std::slice::from_raw_parts(name as *const u8, len) };
                        callees.push(String::from_utf8_lossy(name).into_owned());
                    }
                }
                i = instr.get_next_instruction();
            }
        }
        let name = f.get_name().to_string_lossy().into_owned();
        calls.insert(name, callees);
    }

    let mut deepest: HashMap<String, u64> = HashMap::new();
    let names: Vec<String> = calls.keys().cloned().collect();
    for name in names {
        depth(&name, &calls, &frames, &mut deepest, &mut Vec::new())?;
    }
    Ok(deepest)
}

fn depth(
    name: &str,
    calls: &HashMap<String, Vec<String>>,
    frames: &HashMap<String, u64>,
    deepest: &mut HashMap<String, u64>,
    path: &mut Vec<String>,
) -> Result<u64, backend::Error> {
    if let Some(&d) = deepest.get(name) {
        return Ok(d);
    }
    // Declared only: the runtime or an intrinsic.
    let Some(callees) = calls.get(name) else {
        return Ok(0);
    };
    if path.iter().any(|p| p == name) {
        return Err(backend::Error::new(format!(
            "internal error: a call cycle through `{name}` reached the backend"
        )));
    }
    path.push(name.to_string());
    let mut below = 0;
    for c in callees {
        if calls.contains_key(c) {
            below = below.max(depth(c, calls, frames, deepest, path)?);
        }
    }
    path.pop();
    let d = CALL + frames.get(name).copied().unwrap_or(0) + below;
    deepest.insert(name.to_string(), d);
    Ok(d)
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
