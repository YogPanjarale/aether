# The M1 demo: a satellite onboard computer

This is the program from the guide's "A satellite onboard computer" chapter, cut to the M1 subset (`SPEC.md`, Appendix C). `aether check src/main.ae` accepts it, and it runs on the simulator:

```sh
aether sim src/main.ae                               # 10 simulated seconds
aether sim --script test/eclipse.sim src/main.ae     # a sagging battery, a lost link and a failing ADC
```

The ground side prints each housekeeping packet it receives, and the run ends with a summary line. The script's voltages are at the ADC pin, so the battery's 1:2 divider halves them; the guide's version of the script gives battery voltages instead.

| Task | Timing | Owns | Job |
| --- | --- | --- | --- |
| `health_check` | when a reading arrives, at most every 100 ms; deadline 50 ms | — | Raise faults for implausible temperatures and a low battery |
| `sample` | every 100 ms, deadline 20 ms | `adc1` | Read temperature and battery voltage |
| `build_telemetry` | every 1 s, deadline 200 ms | — | Average readings into a CCSDS housekeeping packet |
| `downlink` | every 100 ms, lowest priority | `uart1` | Send queued packets |

The four rejections the demo shows are one-line changes to this program. They're kept as tests in `tests/ui/m1/`.
