# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python | Aether / C |
| --- | --: | --: | --: | --: | --: | --: | --: | --: |
| sieve | 56 ms | 39 ms | 33 ms | 60 ms | 124 ms | 175 ms | 3,109 ms | 1.5× |
| mandelbrot | 58 ms | 55 ms | 57 ms | 59 ms | 122 ms | 130 ms | 3,340 ms | 1.0× |
| collatz | 889 ms | 897 ms | 640 ms | 869 ms | 1,231 ms | 11.4 s | 43.6 s | 1.0× |
| hashmap | 310 ms | — | 236 ms | 428 ms | 767 ms | 380 ms | 1,823 ms | — |
| appendlog | 536 ms | 509 ms | 508 ms | 535 ms | 626 ms | 617 ms | 587 ms | 1.1× |
| echo-latency | 2,989 ms | 2,849 ms | 2,847 ms | 3,589 ms | 2,929 ms | 3,243 ms | 2,974 ms | 1.0× |
| echo-bulk | 433 ms | 519 ms | 456 ms | 445 ms | 433 ms | 907 ms | 428 ms | 0.8× |
| kv | 587 ms | 436 ms | 429 ms | 1,159 ms | 1,025 ms | 1,055 ms | 1,870 ms | 1.3× |

Peak memory (resident set):

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| sieve | 2.6 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.8 MiB | 50.7 MiB | 10.7 MiB |
| mandelbrot | 2.5 MiB | 1.6 MiB | 2.0 MiB | 1.7 MiB | 39.8 MiB | 52.0 MiB | 9.9 MiB |
| collatz | 2.5 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 40.9 MiB | 50.4 MiB | 9.9 MiB |
| hashmap | 34.2 MiB | — | 53.1 MiB | 78.3 MiB | 191.6 MiB | 121.2 MiB | 112.9 MiB |
| appendlog | 2.5 MiB | 1.6 MiB | 2.0 MiB | 1.8 MiB | 41.1 MiB | 53.0 MiB | 9.8 MiB |
| echo-latency | 2.1 MiB | 1.2 MiB | 2.1 MiB | 3.8 MiB | 50.8 MiB | 55.9 MiB | 11.1 MiB |
| echo-bulk | 2.1 MiB | 1.2 MiB | 2.1 MiB | 3.8 MiB | 53.5 MiB | 115.2 MiB | 11.1 MiB |
| kv | 34.2 MiB | 49.4 MiB | 53.2 MiB | 80.4 MiB | 199.0 MiB | 138.9 MiB | 114.0 MiB |

Median of 15 runs (3 for JavaScript, Python), wall time including start-up (for the servers, the client's time from its first request to its last reply), on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). Aether: aether 0.0.1; C: gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; Rust: rustc 1.100.1 (20ddd0171 2026-11-25); Go: go version go1.22.2 linux/amd64; Java: openjdk version "21.0.13.1" 2026-11-17; JavaScript: v22.22.0; Python: Python 3.15.3.
