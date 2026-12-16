# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Aether / C |
| --- | --: | --: | --: | --: |
| sieve | 47 ms | 33 ms | 28 ms | 1.4× |
| mandelbrot | 56 ms | 54 ms | 55 ms | 1.0× |
| collatz | 860 ms | 877 ms | 627 ms | 1.0× |
| hashmap | 679 ms | — | 282 ms | — |

Median of 15 runs, wall time including start-up, on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). aether 0.0.1; gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; rustc 1.100.1 (20ddd0171 2026-11-25).
