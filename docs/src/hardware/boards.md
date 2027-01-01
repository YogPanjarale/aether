# Boards and peripheral ownership

:::planned Partly available
A program runs on one of two boards that come with the compiler, `SimSat` (the simulator) and `ShrikeLite` (RP2040), with the ownership rules below (`SPEC.md` 9.3 and Appendix B). A `board` of your own is parsed and checked, but it has no `take()`, so a system can't use it yet. `retained` memory, `split` and `bus`, conditional imports, renaming imports with `as` and `aether report hardware` aren't built.
:::

A **board** declaration places devices at addresses and gives them names. It describes one specific circuit board, and it is the only place physical addresses appear.

```aether boards/obc_rev_b.ae
import chips.stm32f4.{Adc, Uart, Spi, Can, Gpio, Crc}

board ObcRevB {
    clock = 84 MHz

    adc1: Adc @ 0x4001_2000
    uart1: Uart @ 0x4001_1000
    spi1: Spi @ 0x4001_3000
    can1: Can @ 0x4000_6400
    crc_unit: Crc @ 0x4002_3000
    pins: Gpio @ 0x4002_0000

    retained fault_log: 4 KiB @ 0x4002_4000   // battery-backed SRAM
}
```

## Taking the board

A system takes ownership of the board exactly once:

```aether
system Obc {
    board = ObcRevB.take()
    ...
}
```

From then on each peripheral is an owned value inside `board`. Moving a peripheral into a task with `owns` removes it from the board, exactly like moving a field out of a struct:

```aether
task sample every 100 ms deadline 20 ms priority 3
    owns adc = board.adc1
{ ... }
```

## Peripheral ownership errors

Two tasks cannot own the same peripheral:

```diag
error[E0702]: peripheral `board.spi1` is already owned
  --> src/main.ae:40:20
   |
22 |         owns bus = board.spi1
   |                    ---------- first taken by task `read_imu`
...
40 |         owns bus = board.spi1
   |                    ^^^^^^^^^^ taken again by task `write_flash`
   |
help: give the bus to one task and send it requests through a channel,
      or split it into devices with `board.spi1.split(cs: [...])`
```

## Sharing a bus

Several chips often hang off one SPI or I²C bus. `split` divides a bus into per-device handles that share the bus safely. The split is resolved at compile time into a `shared` bus with a ceiling priority, so the [schedule analysis](../concurrency/real-time-tasks.md) accounts for bus contention:

```aether
system Obc {
    board = ObcRevB.take()
    bus (imu, flash) = board.spi1.split(cs: [board.pins.pa4, board.pins.pb6])

    task read_imu every 10 ms deadline 5 ms priority 4
        owns dev = imu
    { ... }

    task write_flash every 1 s deadline 500 ms priority 1
        owns dev = flash
    { ... }
}
```

## Simulated boards

Every board can have a simulated counterpart for testing on the host. The toolchain ships `SimSat`, a generic satellite board with an ADC, two UARTs and GPIO pins. A script can drive the ADC and the UART links. See [Testing and simulation](../targets/testing-and-simulation.md).

```aether
comptime if target.arch == Arch.Host {
    import boards.SimSat as Board
} else {
    import boards.ObcRevB as Board
}
```

## The hardware report

`aether report hardware` lists which task owns each peripheral, which registers each task reads and writes, and which interrupts are bound where. On a board review, this answers "who touches this peripheral?" from the compiler instead of from a search through the code.
