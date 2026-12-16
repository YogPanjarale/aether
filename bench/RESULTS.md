# Benchmark results

Made by `python3 bench/run.py --write`; see `bench/README.md` for what each benchmark does and what the numbers include.

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python | Aether / C |
| --- | --: | --: | --: | --: | --: | --: | --: | --: |
| sieve | 59 ms | 40 ms | 32 ms | 59 ms | 140 ms | 183 ms | 3,418 ms | 1.5× |
| mandelbrot | 59 ms | 55 ms | 58 ms | 59 ms | 120 ms | 130 ms | 3,411 ms | 1.1× |
| collatz | 907 ms | 914 ms | 659 ms | 895 ms | 1,255 ms | 11.5 s | 43.6 s | 1.0× |
| hashmap | 326 ms | — | 245 ms | 444 ms | 797 ms | 413 ms | 1,897 ms | — |
| appendlog | 581 ms | 556 ms | 558 ms | 593 ms | 679 ms | 664 ms | 615 ms | 1.0× |
| echo-latency | 3,304 ms | 3,111 ms | 3,061 ms | 3,936 ms | 3,352 ms | 3,587 ms | 3,199 ms | 1.1× |
| echo-bulk | 442 ms | 544 ms | 501 ms | 511 ms | 414 ms | 919 ms | 499 ms | 0.8× |
| kv | 604 ms | 470 ms | 442 ms | 1,160 ms | 1,112 ms | 1,105 ms | 1,999 ms | 1.3× |
| conns | 617 ms | 676 ms | 459 ms | 409 ms | 591 ms | 8,089 ms | 11.5 s | 0.9× |

Peak memory (resident set):

| Benchmark | Aether | C | Rust | Go | Java | JavaScript | Python |
| --- | --: | --: | --: | --: | --: | --: | --: |
| sieve | 2.7 MiB | 1.7 MiB | 2.1 MiB | 1.7 MiB | 40.8 MiB | 50.7 MiB | 10.8 MiB |
| mandelbrot | 2.6 MiB | 1.6 MiB | 2.0 MiB | 1.7 MiB | 39.8 MiB | 52.0 MiB | 9.9 MiB |
| collatz | 2.6 MiB | 1.6 MiB | 2.1 MiB | 1.7 MiB | 41.0 MiB | 50.5 MiB | 9.9 MiB |
| hashmap | 34.2 MiB | — | 53.1 MiB | 78.3 MiB | 189.7 MiB | 121.2 MiB | 112.8 MiB |
| appendlog | 2.6 MiB | 1.6 MiB | 2.0 MiB | 1.8 MiB | 42.4 MiB | 52.8 MiB | 9.9 MiB |
| echo-latency | 2.2 MiB | 1.2 MiB | 2.1 MiB | 4.0 MiB | 51.5 MiB | 56.0 MiB | 11.9 MiB |
| echo-bulk | 2.2 MiB | 1.2 MiB | 2.1 MiB | 4.0 MiB | 57.0 MiB | 124.1 MiB | 11.2 MiB |
| kv | 34.3 MiB | 49.4 MiB | 53.2 MiB | 81.0 MiB | 199.4 MiB | 139.7 MiB | 114.3 MiB |
| conns | 21.8 MiB | 1.9 MiB | 3.9 MiB | 5.6 MiB | 67.4 MiB | 56.3 MiB | 21.0 MiB |

Median of 15 runs (3 for JavaScript, Python), wall time including start-up (for the servers, the client's time from its first request to its last reply), on AMD Ryzen 7 8845HS w/ Radeon 780M Graphics (Linux 6.18.58.1-microsoft-standard-WSL2). Aether: aether 0.0.1; C: gcc (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0; Rust: rustc 1.100.1 (20ddd0171 2026-11-25); Go: go version go1.22.2 linux/amd64; Java: openjdk version "21.0.13.1" 2026-11-17; JavaScript: v22.22.0; Python: Python 3.15.3.
