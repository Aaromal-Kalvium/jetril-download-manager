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

## Range integrity

The lab test sends a wrong final byte in Content-Range and, separately, a changed ETag in a partial response. Neither response should produce a finished file, even with no checksum supplied. The range comparison follows [aria2's segment checks](https://github.com/aria2/aria2/blob/master/src/HttpRequest.cc#L114-L124). See also [RFC 9110 on combining ranges](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.3.7.3). A server that silently changes content without changing its validators can still defeat header checks. Supply a trusted checksum when available.

~~~powershell
cargo test --locked --release -p mdm-engine --test e2e -- rejects_inconsistent_bonded_ranges
~~~

The optional live test downloads the same 11,030,264-byte [Python Windows embedded archive](https://www.python.org/downloads/release/python-3120/) twice, once with curl and once with Jetril. It compares every byte and checks the SHA-256 pinned from the reference download. It never runs the archive. Change the adapter name as needed. This checks one adapter only.

~~~powershell
$env:JETRIL_TEST_ADAPTER = 'Wi-Fi'
$ip = (Get-NetIPAddress -InterfaceAlias $env:JETRIL_TEST_ADAPTER -AddressFamily IPv4 -AddressState Preferred | Select-Object -First 1).IPAddress
if (!$ip) { throw 'No preferred IPv4 address' }
$env:JETRIL_CURL_REFERENCE = (New-TemporaryFile).FullName
try {
    curl.exe --interface $ip --noproxy '*' --fail --max-time 90 --max-filesize 11030264 -o $env:JETRIL_CURL_REFERENCE https://www.python.org/ftp/python/3.12.0/python-3.12.0-embed-amd64.zip
    if ($LASTEXITCODE) { throw 'Reference download failed' }
    cargo test --locked --release -p mdm-engine --test e2e -- --ignored --exact compare_bound_https_with_curl
    if ($LASTEXITCODE) { throw 'Comparison failed' }
} finally {
    Remove-Item -LiteralPath $env:JETRIL_CURL_REFERENCE
}
~~~

## Physical verification still needed

Repeat with Wi-Fi and two separately routed connections, a trusted range-capable file, a known digest and an agreed data allowance. Compare each connection alone against the combined transfer. Record overlapping activity, payload bytes by route, wall time and the final digest. Disconnect and restore a contributing adapter twice. Verify that a manual pause remains paused. Avoid storing private URLs or network addresses in reports.

## Preview 16

Windows uses a local patch to the locked hyper-util connector. It sets and reads back the unicast interface before connecting a bound TCP socket. Loopback fixtures exercise scheduling only. A missing or ambiguous source address fails the connection. The default, unbound client keeps ordinary routing.

For eligible direct HTTP transfers, spare workers follow recent throughput. A 429 or 503 delays the responding adapter, with a 300-second maximum wait. Two slow writes reduce new work until write latency recovers. Already assigned writes continue. A slow final range of at most 256 KiB can be requested on an idle adapter if the file has a validator or checksum. This can spend extra network data. The worker commits only one copy. A capped route cannot be used as the helper and active speed limits disable the race.

Run the engine library tests and the e2e tests matching "bonded_" to exercise these cases. Verify physical adapters separately. The performance figures above are historical.
