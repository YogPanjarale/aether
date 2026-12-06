# Sitting 49: the guide matches M1 where M1 is concrete

## Done

The guide is the design reference, so it still describes the whole language. Where it shows a command or its output that M1 now has, it now shows what M1 really prints:

- **"Hello, Satellite"** (`docs/src/getting-started/hello-satellite.md`): `aether new`, `build` and `sim --for 3s` output, the schedule report with its `~` estimate, and the `E0702` error (now at `17:20`, by task `blink_fast`, with M1's help). Every output was produced by the compiler. The page used to say "Replace `src/main.ae`"; `aether new` now writes that program, so it says so.
- **"Testing and simulation":** `--for` instead of `--duration`, and no `--board`, since the board comes from the program. The script's voltages are now at the ADC pin. The guide's own program halves the battery through a 1:2 divider, so its old script set 3.95 V on a 3.3 V pin.
- **"A satellite onboard computer", Run it:** M1's line format (`[t] ...`, the ground side's `Housekeeping` lines and the summary line), with the guide program's own mode change kept. Its times follow from the script: the battery crosses 3.3 V at about 5 min 28 s, and packets stop at the 5-minute disconnect. The fault count is left as `…` because it depends on supervision that M1 doesn't have. The `E0702` help now matches the compiler.
- **The diagnostics index** lists the 25 codes SPEC 14 added (all but the internal `E0001`), each linked to the guide page that covers it. SPEC 14 says so.
- SPEC 15, question 3 notes that "Hello, Satellite" now shows the real reports. The reports page and the onboard computer's reports are still illustrative, pending the owner's answer.

The guide builds (`npm run build`: 62 pages).
