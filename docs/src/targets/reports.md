# Compiler reports

Reports are how you, your reviewers and your mission assurance team see what the compiler worked out, what it checks at run time and what it assumes.

:::planned Partly available
Four reports are built: `memory`, `schedule`, `size` (web pages only) and `assumptions` (`SPEC.md` 11 and 12). The others below, `--format json`, `--why` and `aether build --flight` aren't. `report assumptions` lists only writes counted as durable by policy so far; the `@wcet` values a program relies on are at the end of `report schedule`.
:::

```sh
$ aether report memory      # stack, static, pools, channels per task and system
$ aether report schedule    # response times, utilisation, assumptions
$ aether report effects     # effects of every public function and task
$ aether report contracts   # proven, checked and assumed contracts
$ aether report hardware    # peripheral ownership, register access, interrupts
$ aether report faults      # faults each task can raise and their handlers
$ aether report size        # download size of a web page, by module
$ aether report topics      # publishers and subscribers of every topic
$ aether report unsafe      # every unsafe site and its @safety note, including dependencies
$ aether report params      # parameter tables: ranges, defaults, readers, timing impact
$ aether report all --format json > target/report.json
```

## The memory report

The report for the demo program, `examples/obc`:

```sh
$ aether report memory
Memory report · system Obc · profile realtime

  stack            size
  sample           288 B
  health_check     112 B
  build_telemetry  960 B
  downlink         192 B
  uplink           416 B
  total            1.9 KiB of 8.0 KiB
  (debug build, compiled Aether code only; the runtime's own frames aren't counted)

  pools       slots  slot size  bitmap  total
  frame_pool  32     264 B      8 B     8.3 KiB
  total                                 8.3 KiB of 16.0 KiB

  static      item             size
  channel     readings         272 B
  channel     to_health        80 B
  channel     frames           80 B
  channel     modes            20 B
  task state  build_telemetry  176 B
  task state  uplink           40 B
  total                        668 B of 8.0 KiB
```

## Proven, checked, assumed

In the full design, every report sorts its results into the same three buckets:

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
