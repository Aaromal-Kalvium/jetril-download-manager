# Bonding recovery checks, 18 December 2026

The Windows test server used three IPv4 loopback addresses. Each address shared a single bandwidth allowance across its simultaneous requests. These measurements describe a controlled simulation. They cannot predict the throughput of three physical connections.

## Results

Each trial downloaded the same generated 24 MiB object with seed 23. Elapsed time includes the engine's SHA-256 check. All trials passed. Rates below use the median elapsed time.

| Routes and simulated limits | Trial 1 | Trial 2 | Trial 3 | Median speed |
| --- | ---: | ---: | ---: | ---: |
| A, 8 MiB/s | 3.126 s | 3.121 s | 3.143 s | 7.68 MiB/s |
| B, 5 MiB/s | 4.964 s | 4.968 s | 5.098 s | 4.83 MiB/s |
| C, 3 MiB/s | 8.259 s | 8.251 s | 8.329 s | 2.91 MiB/s |
| A + B + C | 1.634 s | 1.622 s | 1.701 s | 14.69 MiB/s |

All three paths contributed in every combined run. For the median run, their payload counters were 12,644,352, 7,802,880 and 4,718,592 bytes respectively, totaling 25,165,824. The combined median throughput was 1.91 times the fastest individual median.

In a separate 96 MiB transfer, each simulated route had a 2 MiB/s allowance. The test cut the primary route for 1.3 seconds, verified progress on another route and waited for the primary to contribute again. It repeated the procedure with the third route. The file passed SHA-256 verification. The counters in one run were 24,821,760, 41,877,504 and 33,964,032 bytes, totaling 100,663,296. The independent interruption fixture also completed with three dropped responses.

## Repeat the checks

Run from the repository root. Use an idle machine for throughput measurements.

~~~powershell
cargo test --locked --release -p mdm-engine --test e2e -- local_bond_comparison --nocapture
cargo test --locked --release -p mdm-engine --test e2e -- bonded_repeated_loss_and_return --nocapture
cargo test --locked --release -p mdm-app --bin misterdownloadmanager -- graph_clocks_restart live_limits_restart
~~~

## Physical verification still needed

Repeat with Wi-Fi and two separately routed connections, a trusted range-capable file, a known digest and an agreed data allowance. Compare each connection alone against the combined transfer. Record overlapping activity, payload bytes by route, wall time and the final digest. Disconnect and restore a contributing adapter twice. Verify that a manual pause remains paused. Avoid storing private URLs or network addresses in reports.
