# The M1 demo: a satellite onboard computer

This is the program from the guide's "A satellite onboard computer" chapter, cut to the M1 subset (`SPEC.md`, Appendix C). `aether check src/main.ae` accepts it, and it runs on the simulator:

```sh
aether sim src/main.ae                               # 10 simulated seconds
aether sim --script test/eclipse.sim src/main.ae     # a sagging battery, a lost link and a failing ADC
aether sim --script test/command.sim src/main.ae     # the ground commands safe mode, then nominal mode
```

The ground side prints each housekeeping packet it receives, and the run ends with a summary line. The script's voltages are at the ADC pin, so the battery's 1:2 divider halves them; the guide's version of the script gives battery voltages instead.

| Task | Timing | Owns | Job |
| --- | --- | --- | --- |
| `health_check` | when a reading arrives, at most every 100 ms; deadline 50 ms | — | Raise faults for implausible temperatures and a low battery |
| `sample` | every 100 ms, deadline 20 ms | `adc1` | Read temperature and battery voltage |
| `build_telemetry` | every 1 s, deadline 200 ms | — | Average readings into a CCSDS housekeeping packet |
| `downlink` | every 100 ms, lowest priority | `uart1` | Send queued packets |
| `uplink` | every 100 ms, lowest priority | `uart2` | Decode `SetMode` commands from the ground and pass the mode to `build_telemetry` |

Commands are `SetMode` telecommands (`src/commands.ae`). The ground sends them up `uart2`: a script's `uart2 send SetMode op_mode=Safe`, or the dashboard's Send button through the simulator's bridge (`examples/web/dashboard`). Each housekeeping packet reports the mode the satellite is in. In safe mode the satellite saves power: it sends housekeeping every 5 s instead of every second, the first packet straight after the change.

The four rejections the demo shows are one-line changes to this program. They're kept as tests in `tests/ui/m1/`.
