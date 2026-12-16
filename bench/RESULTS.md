# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python | Aether / C |
| --- | --: | --: | --: | --: | --: | --: | --: | --: |
| sieve | 58 ms | 38 ms | 31 ms | 59 ms | 130 ms | 185 ms | 3,234 ms | 1.5× |
| mandelbrot | 57 ms | 55 ms | 57 ms | 57 ms | 116 ms | 132 ms | 3,412 ms | 1.0× |
| collatz | 891 ms | 898 ms | 645 ms | 872 ms | 1,231 ms | 11.3 s | 42.9 s | 1.0× |
| hashmap | 479 ms | — | 261 ms | 492 ms | 834 ms | 487 ms | 2,077 ms | — |
| appendlog | 573 ms | 564 ms | 569 ms | 607 ms | 688 ms | 671 ms | 626 ms | 1.0× |

Peak memory (resident set):

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| sieve | 2.7 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.9 MiB | 50.5 MiB | 10.8 MiB |
| mandelbrot | 2.5 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 39.7 MiB | 52.1 MiB | 9.9 MiB |
| collatz | 2.5 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 41.0 MiB | 50.5 MiB | 9.9 MiB |
| hashmap | 34.2 MiB | — | 53.1 MiB | 78.5 MiB | 187.1 MiB | 121.1 MiB | 112.9 MiB |
| appendlog | 2.5 MiB | 1.6 MiB | 2.1 MiB | 1.8 MiB | 41.0 MiB | 52.6 MiB | 9.8 MiB |

Median of 15 runs (3 for JavaScript, Python), wall time including start-up, on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). Aether: aether 0.0.1; C: gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; Rust: rustc 1.100.1 (20ddd0171 2026-11-25); Go: go version go1.22.2 linux/amd64; Java: openjdk version "21.0.13.1" 2026-11-17; JavaScript: v22.22.0; Python: Python 3.15.3.
