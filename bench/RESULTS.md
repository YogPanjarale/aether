# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python | Aether / C |
| --- | --: | --: | --: | --: | --: | --: | --: | --: |
| sieve | 56 ms | 36 ms | 29 ms | 54 ms | 126 ms | 173 ms | 3,099 ms | 1.6× |
| mandelbrot | 58 ms | 55 ms | 57 ms | 58 ms | 119 ms | 125 ms | 3,238 ms | 1.1× |
| collatz | 867 ms | 897 ms | 642 ms | 858 ms | 1,229 ms | 11.1 s | 42.3 s | 1.0× |
| hashmap | 407 ms | — | 226 ms | 429 ms | 761 ms | 388 ms | 1,765 ms | — |

Peak memory (resident set):

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| sieve | 2.7 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.8 MiB | 50.6 MiB | 10.8 MiB |
| mandelbrot | 2.6 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 39.8 MiB | 52.1 MiB | 9.9 MiB |
| collatz | 2.5 MiB | 1.6 MiB | 2.0 MiB | 1.7 MiB | 41.1 MiB | 50.6 MiB | 9.9 MiB |
| hashmap | 34.2 MiB | — | 53.1 MiB | 78.5 MiB | 191.3 MiB | 121.2 MiB | 112.7 MiB |

Median of 15 runs (3 for JavaScript, Python), wall time including start-up, on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). Aether: aether 0.0.1; C: gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; Rust: rustc 1.100.1 (20ddd0171 2026-11-25); Go: go version go1.22.2 linux/amd64; Java: openjdk version "21.0.13.1" 2026-11-17; JavaScript: v22.22.0; Python: Python 3.15.3.
