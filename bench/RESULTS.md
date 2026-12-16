# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python | Aether / C |
| --- | --: | --: | --: | --: | --: | --: | --: | --: |
| sieve | 54 ms | 39 ms | 31 ms | 57 ms | 127 ms | 172 ms | 3,311 ms | 1.4× |
| mandelbrot | 58 ms | 55 ms | 58 ms | 58 ms | 116 ms | 125 ms | 3,296 ms | 1.1× |
| collatz | 898 ms | 904 ms | 644 ms | 878 ms | 1,250 ms | 11.3 s | 43.3 s | 1.0× |
| hashmap | 327 ms | — | 248 ms | 448 ms | 768 ms | 412 ms | 1,731 ms | — |
| appendlog | 559 ms | 541 ms | 555 ms | 566 ms | 661 ms | 648 ms | 643 ms | 1.0× |
| echo-latency | 3,057 ms | 2,879 ms | 2,868 ms | 3,663 ms | 2,962 ms | 3,301 ms | 3,058 ms | 1.1× |
| echo-bulk | 496 ms | 450 ms | 430 ms | 531 ms | 413 ms | 951 ms | 473 ms | 1.1× |
| kv | 589 ms | 430 ms | 449 ms | 1,118 ms | 1,020 ms | 991 ms | 1,954 ms | 1.4× |
| conns | 6,310 ms | 5,479 ms | 422 ms | 392 ms | 571 ms | 7,774 ms | 11.6 s | 1.2× |

Peak memory (resident set):

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| sieve | 2.7 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.8 MiB | 50.7 MiB | 10.6 MiB |
| mandelbrot | 2.6 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 39.8 MiB | 52.1 MiB | 9.9 MiB |
| collatz | 2.6 MiB | 1.6 MiB | 2.1 MiB | 1.6 MiB | 40.9 MiB | 50.4 MiB | 10.4 MiB |
| hashmap | 34.2 MiB | — | 53.2 MiB | 78.2 MiB | 191.0 MiB | 121.2 MiB | 112.8 MiB |
| appendlog | 2.6 MiB | 1.6 MiB | 2.0 MiB | 1.8 MiB | 41.1 MiB | 52.9 MiB | 9.9 MiB |
| echo-latency | 2.1 MiB | 1.2 MiB | 2.1 MiB | 3.8 MiB | 49.7 MiB | 56.1 MiB | 11.1 MiB |
| echo-bulk | 2.2 MiB | 1.2 MiB | 2.1 MiB | 3.8 MiB | 54.7 MiB | 114.9 MiB | 11.1 MiB |
| kv | 34.3 MiB | 49.4 MiB | 53.2 MiB | 80.3 MiB | 200.4 MiB | 139.6 MiB | 114.1 MiB |
| conns | 2.5 MiB | 1.2 MiB | 3.1 MiB | 4.6 MiB | 65.2 MiB | 56.6 MiB | 20.7 MiB |

Median of 15 runs (3 for JavaScript, Python), wall time including start-up (for the servers, the client's time from its first request to its last reply), on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). Aether: aether 0.0.1; C: gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; Rust: rustc 1.100.1 (20ddd0171 2026-11-25); Go: go version go1.22.2 linux/amd64; Java: openjdk version "21.0.13.1" 2026-11-17; JavaScript: v22.22.0; Python: Python 3.15.3.
