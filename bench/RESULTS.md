# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Aether / C |
| --- | --: | --: | --: | --: |
| sieve | 73 ms | 44 ms | 43 ms | 1.7× |
| mandelbrot | 81 ms | 61 ms | 71 ms | 1.3× |
| collatz | 901 ms | 867 ms | 641 ms | 1.0× |
| hashmap | 730 ms | — | 251 ms | — |

Median of 10 runs, wall time including start-up, on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). aether 0.0.1; gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; rustc 1.100.1 (20ddd0171 2026-11-25).
