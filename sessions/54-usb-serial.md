# Sitting 54: USB serial and the ADC on the Shrike-Lite

Done first in the board row (before 52–53), so that the board can report what its scheduler does. The owner has no peripherals besides the board, so this uses the RP2040's own temperature sensor and its USB port.

**Done when:** the board's log lines and packets reach the PC, and `aether flash` needs no button.

## Done

- **USB serial** (`runtime/aether_rt/src/rp2040/usb.rs`), with `usb-device` 0.3 and `usbd-serial` 0.2, the versions `rp2040-hal` 0.12 uses:
  - The device is a CDC-ACM serial port, ID `2e8a:000a`, named "Aether on Shrike-Lite".
  - The USB interrupt drives it. The rest of the runtime only queues bytes, into a 4 KiB buffer, with interrupts masked.
  - **What the board sends,** as lines of text: log and fault lines as the simulator prints them; bytes written to `usb` as `#<ns> <hex>`.
  - **When the buffer is full:** `usb.write` returns `Busy` and a log line is dropped.
  - **Opening the port at 1200 baud** restarts the board into the boot ROM's USB boot loader.
- **The ADC:** channels 0–3 read GPIO 26–29, and channel 4 the temperature sensor, with a 100 us timeout. It comes out of reset after the clocks start: its reset can't finish without its clock.
- **Start-up:** the LED is lit from reset until the first task changes it, so a hang shows as a steady light.
- **`aether flash`** first tries the 1200-baud restart (`compiler/aether/src/serial.rs`); if no board answers, it waits for BOOTSEL as before.
- **`examples/shrike/thermometer`:** logs the chip's temperature every second and sends it as a packet.

**On the board:** the first USB build gave a dark LED: start-up hung taking the ADC out of reset before its clock ran. The fix is in, but wasn't flashed, because the board was unplugged by the time it was ready. So USB is **not yet seen working on the board.**

**Left:** a flash of the fixed build (hold BOOTSEL once), then `aether monitor`.
