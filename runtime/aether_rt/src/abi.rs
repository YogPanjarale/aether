//! The tables the compiler emits, shared with compiled code.
//!
//! The LLVM backend (`compiler/aether_llvm`) writes these as constant data
//! in the program's object file, and `aether_program` points to them. The
//! layouts here and there must agree; both are `repr(C)`.

/// A string in the program's data.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Str {
    pub ptr: *const u8,
    pub len: u64,
}

impl Str {
    pub fn as_str(&self) -> &str {
        if self.len == 0 {
            return "";
        }
        // The compiler writes UTF-8 names.
        unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(self.ptr, self.len as usize)) }
    }
}

/// The whole program: `aether_program` in the object file.
#[repr(C)]
pub struct Program {
    pub systems: *const System,
    pub system_count: u32,
    /// Each fault type, by the index `aether_rt_raise` gets as its kind.
    pub faults: *const FaultType,
    pub fault_count: u32,
    /// Each `@ccsds` packet, for the ground side to decode.
    pub packets: *const PacketType,
    pub packet_count: u32,
}

#[repr(C)]
pub struct PacketType {
    /// `Housekeeping`.
    pub name: Str,
    pub apid: u32,
    /// 1 for `kind = telecommand`.
    pub telecommand: u8,
    pub fields: *const PacketField,
    pub field_count: u32,
}

#[repr(C)]
pub struct PacketField {
    pub name: Str,
    /// The wire type: 8 to 64 bits, signed or not.
    pub bits: u8,
    pub signed: u8,
    /// `per`, in the unit below; 0 for an integer field.
    pub per: f64,
    /// The unit a quantity prints in; empty otherwise.
    pub unit: Str,
    /// An enum field's variant names and their discriminants.
    pub names: *const Str,
    pub values: *const i64,
    pub name_count: u32,
}

#[repr(C)]
pub struct FaultType {
    /// `SensorFault`. Empty for a type that isn't a fault.
    pub name: Str,
    pub variants: *const Str,
    pub variant_count: u32,
}

#[repr(C)]
pub struct System {
    pub name: Str,
    pub channels: *mut Channel,
    pub channel_count: u32,
    pub pools: *mut Pool,
    pub pool_count: u32,
    pub tasks: *const Task,
    pub task_count: u32,
    /// Its `ThreadPerCore` executor's cores (SPEC E.20): 0 for none,
    /// [`CORES_ALL`] for `cores = all`.
    pub cores: u32,
    /// Its `PerCore` channels (SPEC E.21): the record each core's copy
    /// starts as. With one core, the record is the channel.
    pub core_channels: *mut Channel,
    pub core_channel_count: u32,
}

/// `cores = all`: one for each processor Linux says the program may use.
pub const CORES_ALL: u32 = u32::MAX;

pub const OVERFLOW_DROP_OLDEST: u8 = 0;
pub const OVERFLOW_REJECT: u8 = 1;
pub const OVERFLOW_BLOCK: u8 = 2;

/// A channel: its description, its buffer, and its state.
#[repr(C)]
pub struct Channel {
    pub name: Str,
    pub elem_size: u64,
    pub capacity: u64,
    pub overflow: u8,
    /// `capacity × elem_size` bytes.
    pub buffer: *mut u8,
    /// Drops an item, for items holding pool slots.
    pub drop: Option<unsafe extern "C" fn(*mut u8)>,
    /// The oldest item's index, and how many there are; zero at start.
    pub head: u64,
    pub len: u64,
}

/// A pool: its slots and the bitmap of those in use.
#[repr(C)]
pub struct Pool {
    pub name: Str,
    /// The distance between slots: the element's size, at least 1.
    pub elem_size: u64,
    pub slots: u64,
    pub storage: *mut u8,
    /// `ceil(slots / 64)` words; a set bit is a slot in use.
    pub used: *mut u64,
}

pub const RELEASE_EVERY: u8 = 0;
pub const RELEASE_ON: u8 = 1;
/// An async task: `body` starts it, `poll` runs it.
pub const RELEASE_ASYNC: u8 = 2;

/// What an async task's `poll` returns.
pub const POLL_READY: u8 = 0;
pub const POLL_PENDING: u8 = 1;
pub const POLL_RAISED: u8 = 2;

pub const ON_FAULT_NONE: u8 = 0;
pub const ON_FAULT_RESTART: u8 = 1;
pub const ON_FAULT_IGNORE: u8 = 2;

/// A task. Each function returns whether it raised.
#[repr(C)]
pub struct Task {
    pub name: Str,
    /// Writes the `owns` tuple.
    pub setup: unsafe extern "C" fn(*mut u8) -> bool,
    /// Writes the `state` tuple.
    pub init: unsafe extern "C" fn(*mut u8) -> bool,
    /// One activation, with the `owns` and `state` tuples. For an async
    /// task, it starts the body instead, which `poll` then runs.
    pub body: unsafe extern "C" fn(*mut u8, *mut u8) -> bool,
    pub owns: *mut u8,
    pub state: *mut u8,
    /// Drops the state before a restart, when it holds pool slots.
    pub drop_state: Option<unsafe extern "C" fn(*mut u8)>,
    pub release: u8,
    /// The period, or the `min_interval` of a task released by a channel.
    pub interval_ns: i64,
    pub channel: *mut Channel,
    pub deadline_ns: i64,
    /// Higher runs first.
    pub rank: u32,
    pub on_fault: u8,
    /// An async task: runs the body until it returns
    /// ([`POLL_READY`]), waits ([`POLL_PENDING`]) or raises
    /// ([`POLL_RAISED`]).
    pub poll: Option<unsafe extern "C" fn() -> u8>,
    /// 1 for `@executor(...)`: the task runs on every core, each with its
    /// own state (SPEC E.20).
    pub every_core: u8,
    /// The declared `@wcet`, or 0 without one. Only the simulator reads
    /// it, to say when an activation ran for longer (SPEC 11.1).
    pub wcet_ns: i64,
}
