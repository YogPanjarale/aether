# Programs for the Shrike-Lite

The [Vicharak Shrike-Lite](https://vicharak-in.github.io/shrike/) is a small board with an RP2040 microcontroller and an FPGA. Aether programs that import `boards.ShrikeLite` (SPEC appendix B.2) run on its RP2040.

```sh
cargo build-rp2040          # once, in the repository: the board's runtime library
cd examples/shrike/obc
aether flash                # builds target/rp2040/debug/obc.uf2 and puts it on the board
aether monitor              # log lines and decoded packets from the board; Ctrl-C to stop
aether report schedule      # with the times the board measured, once monitor has run 10 s
```

`aether flash` restarts a board that's running an Aether program into its boot loader over USB. The first time, or if the program on the board has stopped, it waits for you to hold the BOOTSEL button while plugging the board in. In boot mode the LED is off; the program starts as soon as the copy finishes.

| Program | Does |
| --- | --- |
| `blink/` | Two short flashes of the LED (GPIO 4) every second, from a task released every 100 ms |
| `thermometer/` | Reads the chip's temperature sensor every second; logs it and sends it as a packet |
| `preemption/` | A 10 ms task that measures its own lateness while a 300 ms busy task runs below it, and a task that overruns its deadline on purpose and restarts |
| `obc/` | The demo (`examples/obc`) on the board: the chip's temperature sensor instead of the thermistor, USB instead of the UART, no battery reading |

If the runtime itself fails (a panic or a hard fault), the LED blinks quickly. If it stays lit, start-up got stuck before the first task ran.

Everything except `blink/` was written while the board was unplugged and hasn't been run on it yet: see the "Sittings 52–57" check-in in `PLAN.md`.
