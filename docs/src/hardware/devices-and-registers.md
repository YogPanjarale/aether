# Devices and registers

Peripherals are controlled through memory-mapped registers. In C this means hand-written address macros and bit masks, and nothing stops you writing to a read-only register or setting a field to a reserved value. Aether describes registers in a `device` declaration and checks every access against it.

:::planned Mostly planned
The compiler parses `device` declarations and checks that they are well formed (`E0703`), but it generates no register access, so `read`, `write`, `modify` and `E0701` don't exist yet (`SPEC.md` 3.8). Interrupts, `UInt1`, `aether svd import` and pin modes other than output aren't built either. Programs use the built-in `Adc`, `Uart` and `Pin` types of their board; `into_output()` gives an `OutputPin`.
:::

## Declaring a device

```aether
device Adc {
    reg SR @ 0x00: UInt32 read {
        field eoc: Bool @ 1                 // end of conversion
        field ovr: Bool @ 5
    }
    reg CR2 @ 0x08: UInt32 read_write {
        field adon: Bool @ 0
        field cont: Bool @ 1
        field align: Align @ 11
        field swstart: Bool @ 30 write_only
    }
    reg SQR3 @ 0x34: UInt32 read_write {
        field sq1: UInt8 range 0..19 @ 0..5
    }
    reg DR @ 0x4C: UInt16 read
}

@repr(UInt1)
enum Align { Right = 0; Left = 1 }
```

| Part | Meaning |
| --- | --- |
| `reg NAME @ offset: Type access` | A register at an offset from the device's base address |
| `read`, `write`, `read_write`, `write_only` | Allowed accesses for the register or field |
| `field name: T @ bit` | A single-bit field |
| `field name: T @ lo..hi` | A multi-bit field occupying bits `lo` up to (not including) `hi` |
| `range 0..19` | Legal values for the field, checked at compile time |

Device declarations for common microcontrollers are generated from vendor SVD files with `aether svd import`, so you rarely write them by hand.

## Reading and writing

```aether
fn start_conversion(adc: &var Adc, channel: UInt8 range 0..19) uses hw {
    adc.SQR3.modify(|r| r.sq1 = channel)
    adc.CR2.modify(|r| { r.adon = true; r.swstart = true })
}

fn read_result(adc: &var Adc) -> Result<UInt16, AdcError> uses hw, block(50 us) {
    if not adc.SR.wait_until(|r| r.eoc, timeout: 50 us) {
        return Err(AdcError.Timeout)
    }
    Ok(adc.DR.read())
}
```

- `read()` returns a typed snapshot of the register.
- `write(|r| ...)` writes a whole register, starting from its reset value.
- `modify(|r| ...)` reads, changes the named fields and writes back.
- Every access is a `volatile` operation and has the `hw` effect.

## What the compiler rejects

```aether fails
fn clear_status(adc: &var Adc) uses hw {
    adc.SR.write(|r| r.eoc = false)
}
```

```diag
error[E0701]: register `Adc.SR` is read-only
  --> src/drivers/adc.ae:2:12
   |
 2 |     adc.SR.write(|r| r.eoc = false)
   |            ^^^^^ `write` requires `write` or `read_write` access
   |
note: `SR` declared `read` at src/drivers/adc.ae:2
help: on this device, `eoc` is cleared by reading `DR`
```

Writing an out-of-range value to a field, reading a `write_only` field and writing a constant that sets reserved bits are all compile-time errors in the same family.

## Interrupts

A device can declare its interrupt lines, which a system binds to handlers:

```aether
device Uart {
    ...
    irq rx = 37
    irq tx = 38
}

interrupt uart_rx on board.uart1.rx priority 5 { ... }
```

## Pins and typestate

GPIO pins encode their configuration in their type, so using a pin in the wrong mode is a type error rather than a silent hardware fault:

```aether
let led: Pin<Output> = board.pins.pa5.into_output()
let btn: Pin<Input<PullUp>> = board.pins.pc13.into_input_pull_up()

led.set_high()          // fine
btn.set_high()          // error: method `set_high` not found for `Pin<Input<PullUp>>`
let t = led.into_alternate(Af7)    // consumes `led`; it can't be used as an output any more
```

:::design Prior art
Register access generated from SVD files is common in Rust's embedded ecosystem (`svd2rust`), and pin typestate is a well-known Rust pattern. Aether makes devices a language construct so that access modes, field ranges and units are part of the declaration the compiler checks, and so the hardware report can list every register each task touches.
:::
