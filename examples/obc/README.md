# The M1 demo: a satellite onboard computer

This is the program from the guide's "A satellite onboard computer" chapter, cut to the M1 subset (`SPEC.md`, Appendix C). Sittings 4–25 make `aether check src/main.ae` accept it; sittings 29–47 make it run in the simulator.

| Task | Timing | Owns | Job |
| --- | --- | --- | --- |
| `health_check` | when a reading arrives, at most every 100 ms; deadline 50 ms | — | Raise faults for implausible temperatures and a low battery |
| `sample` | every 100 ms, deadline 20 ms | `adc1` | Read temperature and battery voltage |
| `build_telemetry` | every 1 s, deadline 200 ms | — | Average readings into a CCSDS housekeeping packet |
| `downlink` | every 100 ms, lowest priority | `uart1` | Send queued packets |

The four rejections the demo shows are one-line changes to this program. They're kept as tests in `tests/ui/m1/`.
