# Large queue performance checks

The development branch uses Preview 32 (`df9b113`) as its baseline. Keep the same
profile, test data and browser version when making comparisons.

## What the tests cover

| Area | Work avoided | Regression check |
| --- | --- | --- |
| Transfer list | Laying out controls for offscreen rows and allocating a vector per standalone item | In a 300-point viewport, at most seven of 5,000 fixed-height test headers render near the start, middle and end. |
| Selection | Building a visible-ID index on idle frames and repeatedly searching the full list during removal confirmation | An empty selection leaves the input iterator untouched. Filtering 5,000 removal candidates preserves the order of eligible IDs. |
| Archive review | Parsing filenames, grouping mirrors and finding archive gaps on every repaint | Unchanged input reuses the analysis. Changing a filename, fragment, size, selection, verification result, folder, checksum, listed path or expected total invalidates it. |
| Chunk scheduling | Searching finished segments for each buffer | The active-worker index stays consistent during splits, preemption, absorption, completion and restart. Randomized tests check that every byte is written once. |
| Link Grabber | Rescanning the filtered selection after one checkbox changes | A Chromium fixture counts set lookups and verifies exact duplicate suppression, including when two selections have the same length. |

## Repeat locally

Use the Windows build environment described in the README. The browser test
requires Python, Playwright and Chromium. The Rust commands leave live-service
and physical-adapter tests ignored.

```powershell
cargo test --locked -p mdm-engine --lib --test e2e
cargo test --locked -p mdm-app --bin misterdownloadmanager -- --test-threads 3
cargo test --locked -p mdm-app --bin misterdownloadmanager large_batch_5000 -- --nocapture
python tools/test-jetril-link-grabber.py
```

## Interpreting results

For 5,000 selected links, two checkbox changes took 10,000 selection lookups on
Preview 32 and two after the change. Moving to the next page went from 5,100
lookups to 100. These counts measure browser work. Download throughput needs
a separate comparison with the same server, file and network paths.

The desktop still walks the filtered list, and the archive cache compares its
inputs on each repaint. The transfer list estimates unseen row heights, so the
scrollbar can adjust as variable-height rows first appear. Before release,
manually check scrolling with expanded packages, wrapped errors and different
Windows scaling settings.

## Resource checks

The quota counter now reads each row's progress during the existing poll.
Its first observation sets a baseline, and a lower position resets it.
The baseline stays in memory. A running sum lets the scheduler expire old
traffic without adding the entire window on every idle check.

Segment workers allocate on first payload and reuse the buffer returned
by the disk writer. Allocations larger than 512 KiB are released after the
write. During a simulated simultaneous write by 16 workers with exactly
256 KiB each, the combined capacity of pending and replacement buffers
went from 8 MiB to 4 MiB. This calculation excludes sockets, the file
cache and other application memory. An oversized allocation can still be
needed while a slow disk is flushing.

Compact JSON reduces metadata writes while keeping the same checkpoint
frequency and file flush before saving segment positions. In local fixtures,
a 6,000-item playlist was about 32% smaller and a two-segment resume record
about 28% smaller. Paths, history and metadata affect the exact sizes. These
figures exclude the downloaded payload.

Run the checks below to compare serialization sizes, verify old files still
load, and exercise buffer reuse, quota expiration and forced interruption.
The interruption test uses the local test server.

```powershell
cargo test --locked -p mdm-app --bin misterdownloadmanager a_list_of_thousands -- --nocapture
cargo test --locked -p mdm-app --bin misterdownloadmanager quota::tests
cargo test --locked -p mdm-engine --lib save_load_round_trip -- --nocapture
cargo test --locked -p mdm-engine --lib regular_writes_reuse
cargo test --locked -p mdm-app --test cli_crash
```
