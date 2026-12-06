# Sitting 33: systems and tasks

Fifth sitting of the LLVM row. Done in the same session as 32 and 34.

**Goal:** each system becomes data the runtime's scheduler can run, and the program gets an entry point.

**Done when:**

- **Static storage exists** for channels, pools and each task's `owns` and `state`.
- **Task descriptors** hold the release, deadline, rank and fault policy, and point to the task's functions.
- **`main`** hands the tables to the runtime.

## Done

**Built** (`aether_llvm/src/system.rs`, matching `runtime/aether_rt/src/abi.rs` field for field):

- **Channels:** a buffer of `capacity` elements, the element size, the overflow policy, a drop function for elements that need one (used when `drop_oldest` overwrites), and head and length.
- **Pools:** the slots and a bitmap of `ceil(N / 64)` words. `aether_rt_owned_drop` finds a slot's pool by address.
- **Tasks:**
  - Static storage for the `owns` and `state` tuples.
  - Small thunks so the runtime calls `setup` and `init` the same way whether or not their result has a size.
  - The body, `drop_state` (for restarts), the release (`every` with its period, or `on` with its channel and `min_interval`), the deadline, the rank and `on fault`.
- **Fault names:** a table indexed by AIR data type, with each fault enum's short name and variant names.
- **`aether_program`** points to the systems and the fault names. **`main(argc, argv)`** calls `aether_rt_main(argc, argv, &aether_program)`.
- **No tables without systems:** a module without systems gets none, so the JIT tests of plain functions are unchanged.

**The runtime** (`runtime/aether_rt`), the other half of these tables, was written in this session too. It was planned for the runtime row (38–42), but `run-pass` tests need something to run on. It is the part that row needs first, without timing:

- a scheduler on simulated time;
- channels with their three overflow policies (`block` stops the simulation with an error, since nothing can block yet);
- pools;
- fault reporting with `restart` and `ignore`, and `fault_log`;
- log lines;
- the CCSDS sequence counters and CRC;
- stand-ins for the SimSat ADC, UARTs and pins;
- `aether_rt_main` with `--for`.

The crate is `no_std`. The simulator is behind the `sim` feature, on by default, which brings in `std`. SPEC 11.1 describes the simulator's behaviour and output, marked provisional.

**Tests:** `a_program_with_systems_gets_tables_and_a_main` checks the emitted module. The behaviour is tested end to end in sitting 34. The runtime has unit tests for durations, decimals, `--for` parsing and the CRC.

**Left (runtime row, 38–42):**

- execution times, deadlines and `TimingFault`;
- the simulated link behind the UARTs, so `Busy` can happen;
- sensor models behind the ADC;
- `aether sim` traces.
