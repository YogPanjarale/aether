//! The browser platform: programs for `@profile(wasm_browser)`, as
//! WebAssembly in a web page (feature `browser`, target
//! `wasm32-unknown-unknown`).
//!
//! A web page's main thread must never wait, so the runtime never loops
//! waiting for time to pass. The page drives it instead, through the
//! loader `aether build` writes beside the `.wasm` file (`<name>.js`):
//!
//! 1. it instantiates the module and calls the program's `main`, which
//!    calls [`aether_rt_main`]: that takes each task's peripherals (none,
//!    in a web page) and makes its state;
//! 2. it calls [`aether_step`], which runs every task released by now and
//!    returns how many milliseconds until the next release;
//! 3. it calls `aether_step` again after that long, with `setTimeout`, so
//!    the page stays free in between.
//!
//! The scheduling itself, shared with the `os` platform, is in
//! [`crate::events`]: tasks released by now run one at a time to
//! completion, the earliest release first and then in declaration order,
//! and async tasks are polled when what they wait for has happened.
//!
//! The module imports its functions from the loader, in the import module
//! `aether`: `now()`, milliseconds since the page started as a `Float64`
//! (`performance.now()`); `write(ptr, len)`, a line of output (UTF-8 in
//! linear memory), which the loader passes to `console.log` or to the
//! page's own handler; and `sin(x)` and `cos(x)`, `Math.sin` and
//! `Math.cos`, imported only by programs that use them.

mod alloc;

use core::cell::UnsafeCell;

use crate::abi::{Program, Task};
use crate::events::{self, Next, Run, sched};
use crate::fmt::Line;
use crate::state;

#[link(wasm_import_module = "aether")]
unsafe extern "C" {
    /// Milliseconds since the page started.
    #[link_name = "now"]
    fn js_now() -> f64;
    /// A line of output: `len` bytes of UTF-8 at `ptr`.
    #[link_name = "write"]
    fn js_write(ptr: *const u8, len: usize);
    /// `Math.sin` and `Math.cos`.
    #[link_name = "sin"]
    fn js_sin(x: f64) -> f64;
    #[link_name = "cos"]
    fn js_cos(x: f64) -> f64;
}

// `x.sin()` and `x.cos()` become calls to these. Taking them from the page
// instead of the Rust math library keeps its argument-reduction tables
// (about 3 KiB after gzip) out of the download. `sqrt` and `abs` are
// WebAssembly instructions and need nothing.

#[unsafe(no_mangle)]
pub extern "C" fn sin(x: f64) -> f64 {
    // SAFETY: the loader always provides `aether.sin`.
    unsafe { js_sin(x) }
}

#[unsafe(no_mangle)]
pub extern "C" fn cos(x: f64) -> f64 {
    // SAFETY: the loader always provides `aether.cos`.
    unsafe { js_cos(x) }
}

#[unsafe(no_mangle)]
pub extern "C" fn sinf(x: f32) -> f32 {
    // SAFETY: as for `sin`.
    unsafe { js_sin(f64::from(x)) as f32 }
}

#[unsafe(no_mangle)]
pub extern "C" fn cosf(x: f32) -> f32 {
    // SAFETY: as for `cos`.
    unsafe { js_cos(f64::from(x)) as f32 }
}

/// The page's clock, in nanoseconds: `performance.now()`.
pub fn clock_ns() -> i64 {
    (unsafe { js_now() } * 1e6) as i64
}

/// A line of output, to the loader.
pub fn emit(line: &str) {
    unsafe { js_write(line.as_ptr(), line.len()) };
}

/// Starts the program: each task's `owns` and `state`. Returns 0, or 1 if
/// a fault at start stopped it.
///
/// # Safety
///
/// `program` is the program's table, as the compiler emits it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aether_rt_main(_argc: i32, _argv: *const *const u8, program: *const Program) -> i32 {
    i32::from(!unsafe { events::start(program) })
}

/// Runs every task released by now, then returns the milliseconds until
/// the next release (at least 0), or -1 when nothing will run again: the
/// program stopped, or no task is periodic and no channel holds a message.
#[unsafe(no_mangle)]
pub extern "C" fn aether_step() -> f64 {
    match events::step() {
        Next::In(ns) => ns as f64 / 1e6,
        Next::Idle | Next::Stopped => -1.0,
    }
}

// ---- signals from JavaScript (SPEC D.6) --------------------------------------

/// One try of `js_event(key).await`: 1 if JavaScript signalled `key` since
/// the polled task began waiting for it, taking one signal; otherwise 0,
/// and the task waits.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_wait_signal(key: u32) -> u8 {
    let sc = sched();
    let s = unsafe { state() };
    let Some(i) = sc.tasks.iter().position(|t| core::ptr::eq(t, s.task)) else {
        return 0;
    };
    match sc.fired[i] {
        (k, n) if k == key && key != 0 && n > 0 => {
            sc.fired[i] = (k, n - 1);
            1
        }
        (k, _) => {
            // Signals for something it no longer waits for are missed.
            if k != key {
                sc.fired[i] = (0, 0);
            }
            s.wait.signal = key;
            0
        }
    }
}

/// JavaScript signals `key`: each task waiting for it is polled at the next
/// step. A task already woken by `key` counts it, so signals that come
/// together aren't lost. Called by the loader between steps, never while a
/// task runs.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_signal(key: u32) {
    if key == 0 {
        return;
    }
    let sc = sched();
    for i in 0..sc.tasks.len() {
        match sc.run[i] {
            Run::Waiting(w) if w.signal == key => {
                sc.fired[i] = (key, 1);
                sc.run[i] = Run::Ready;
            }
            Run::Ready | Run::Restarted(_) if sc.fired[i].0 == key => sc.fired[i].1 += 1,
            _ => {}
        }
    }
}

// ---- calls from JavaScript (SPEC D.5) ----------------------------------------

/// Where the loader copies strings and arrays given to `@export(js)`
/// functions. A call's arguments are freed when it returns.
const SCRATCH: usize = 64 * 1024;

/// How deep calls from JavaScript can nest: an export that calls JavaScript
/// that calls an export, and so on.
const DEPTH: usize = 16;

struct Scratch {
    bytes: [u8; SCRATCH],
    used: usize,
    /// For each call in progress: the scratch area's use and the running
    /// task when it began.
    saved: [(usize, *const Task); DEPTH],
    depth: usize,
    /// The fault the last call raised, as text; empty if it didn't.
    fault: Line,
}

struct ScratchCell(UnsafeCell<Scratch>);

// The page has one thread.
unsafe impl Sync for ScratchCell {}

static JS: ScratchCell = ScratchCell(UnsafeCell::new(Scratch {
    bytes: [0; SCRATCH],
    used: 0,
    saved: [(0, core::ptr::null()); DEPTH],
    depth: 0,
    fault: Line::new(),
}));

#[allow(clippy::mut_from_ref)]
fn js() -> &'static mut Scratch {
    unsafe { &mut *JS.0.get() }
}

/// Begins a call from JavaScript: returns its depth, for
/// [`aether_js_leave`], or -1 if calls nest too deep. Log lines in the
/// call come from `js`.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_enter() -> i32 {
    let j = js();
    if j.depth == DEPTH {
        return -1;
    }
    let s = unsafe { state() };
    j.saved[j.depth] = (j.used, s.task);
    j.depth += 1;
    j.fault.clear();
    s.task = core::ptr::null();
    s.raised = None;
    (j.depth - 1) as i32
}

/// Ends the call that [`aether_js_enter`] began at `depth`, and any inside
/// it that JavaScript abandoned: frees their arguments and goes back to
/// the task that was running.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_leave(depth: i32) {
    let j = js();
    let Ok(d) = usize::try_from(depth) else { return };
    if d >= j.depth {
        return;
    }
    let (used, task) = j.saved[d];
    j.used = used;
    j.depth = d;
    unsafe { state() }.task = task;
}

/// `bytes` bytes of the scratch area, aligned to `align` (a power of two);
/// null if they don't fit.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_alloc(bytes: u32, align: u32) -> *mut u8 {
    let j = js();
    let base = j.bytes.as_mut_ptr() as usize;
    let align = (align.max(1)) as usize;
    let start = (base + j.used).next_multiple_of(align) - base;
    let Some(end) = start.checked_add(bytes as usize).filter(|&e| e <= SCRATCH) else {
        return core::ptr::null_mut();
    };
    j.used = end;
    unsafe { j.bytes.as_mut_ptr().add(start) }
}

/// Called by an export's entry after the function returns: `raised` is 1
/// if it raised, and the fault's name is kept for the loader to throw.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_js_raised(raised: u8) {
    let j = js();
    j.fault.clear();
    if raised != 0 {
        let s = unsafe { state() };
        crate::fault_name(&mut j.fault, s.raised);
        s.raised = None;
    }
}

/// The length of the last call's fault text; 0 if it didn't raise.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_fault() -> u32 {
    js().fault.as_str().len() as u32
}

/// The last call's fault text.
#[unsafe(no_mangle)]
pub extern "C" fn aether_js_fault_text() -> *const u8 {
    js().fault.as_str().as_ptr()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    emit("internal error: the Aether runtime panicked");
    core::arch::wasm32::unreachable()
}
