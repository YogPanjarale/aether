# Compiler reports

Every analysis the compiler runs produces a report. Reports are how you, your reviewers and your mission assurance team see what the compiler proved, what it checked at runtime and what it assumed.

```sh
$ aether report memory      # stack, static, pools, channels per task and system
$ aether report schedule    # response times per mode, utilisation, assumptions
$ aether report effects     # effects of every public function and task
$ aether report contracts   # proven, checked and assumed contracts
$ aether report hardware    # peripheral ownership, register access, interrupts
$ aether report faults      # faults each task can raise and their handlers
$ aether report size        # image size by module; --why <module> traces it to your code
$ aether report topics      # publishers and subscribers of every topic
$ aether report unsafe      # every unsafe site and its @safety note, including dependencies
$ aether report params      # parameter tables: ranges, defaults, readers, timing impact
$ aether report all --format json > target/report.json
```

## The memory report

```sh
$ aether report memory
Memory report · system Obc · profile realtime · thumbv7em

  stack (worst case, measured on optimised code)
    task              budget    worst     path
    sample            2.0 KiB   1.1 KiB   sample → sensors.read → adc.read_result
    build_telemetry   3.0 KiB   2.2 KiB   build_telemetry → Housekeeping.encode → crc16
    downlink (async)  1.0 KiB   0.6 KiB   downlink → uart.write_all
    interrupts        0.5 KiB   0.2 KiB   uart_rx
    total             8.0 KiB   4.1 KiB   ✓ within system budget (8 KiB)

  pools
    frame_pool        32 × 260 B          8.1 KiB
    cmd_pool           8 × 212 B          1.7 KiB
    total                                 9.8 KiB   ✓ within budget (16 KiB)

  static
    channels          readings 16 × 16 B, frames 8 × 4 B, commands 4 × 36 B    0.4 KiB
    task state        sample 24 B, build_telemetry 280 B                         0.3 KiB
    statics           CRC_TABLE 512 B (flash), BOOT_COUNT 4 B                    0.0 KiB RAM
```

All sizes in this guide are illustrative.

## Proven, checked, assumed

Every report sorts its results into the same three buckets:

| Bucket | Meaning |
| --- | --- |
| **Proven** | The compiler established it on every path, from the code and declarations alone |
| **Checked** | It could not be proven, so a runtime check was inserted and raises a fault on failure |
| **Assumed** | It depends on a fact you supplied: an `@wcet`, an `assume`, an `@extern(stack = ...)` bound |

The assumptions list is the most important part of every report. It is the complete set of things a reviewer has to verify outside the compiler, each with its source location and justification.

```sh
$ aether report assumptions
Assumptions · 5

  @wcet(2 ms)                    src/main.ae:14      task sample
  @wcet(15 ms)                   src/main.ae:22      task build_telemetry
  min interval 87 us             board ObcRevB       uart1 rx at 115200 baud
  assume raw < 4096              src/drivers/adc.ae:51  "12-bit ADC: data register upper bits always read as zero"
  @extern(stack = 512 B)         src/ffi/libcsp.ae:3   csp_send
```

## Machine-readable output

`--format json` produces a stable schema for CI pipelines and review tools. A typical flight pipeline fails the build when:

- any budget is exceeded,
- the number of **checked** contracts rises compared with the main branch,
- a new **assumption** appears without a reviewer's approval.

`aether build --flight` writes all reports to `target/<arch>/flight/evidence/`, together with the compiler version and a hash of the inputs, so a report can be traced back to the exact build it describes.

:::warning Reports are evidence, not certification
Reports are designed to support verification and certification processes, such as DO-178C or ECSS software standards, by making analysis results and assumptions explicit. They do not replace those processes, and the compiler itself is not a qualified tool.
:::
