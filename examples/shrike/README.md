# Programs for the Shrike-Lite

The [Vicharak Shrike-Lite](https://vicharak-in.github.io/shrike/) is a small board with an RP2040 microcontroller and an FPGA. Aether programs that import `boards.ShrikeLite` (SPEC appendix B.2) run on its RP2040.

```sh
cargo build-rp2040          # once, in the repository: the board's runtime library
cd examples/shrike/blink
aether flash                # builds target/rp2040/debug/blink.uf2 and copies it to the board
```

`aether flash` waits for the board in USB boot mode: hold the BOOTSEL button while plugging it in. In boot mode the LED is off; the program starts as soon as the copy finishes.

| Program | Does |
| --- | --- |
| `blink/` | Two short flashes of the LED (GPIO 4) every second, from a task released every 100 ms |

As of sitting 51:
- **On the board:** pins, the timer and tasks work.
- **Not yet:** the ADC and USB serial, which come in sitting 54.
- **If the runtime fails:** a panic or hard fault blinks the LED quickly.
