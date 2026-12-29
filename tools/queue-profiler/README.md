# Jetril queue profiler

This standalone Cargo workspace compiles the desktop scheduler directly from
`crates/app/src/queue.rs`. It supplies a minimal priority enum and translation
marker. Its profiling dependencies stay outside the app and its lockfile.

Run these commands from the repository root in a Rust development shell.
Keep the build cache outside the source package.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jetril-queue-profiler'
$manifest = 'tools/queue-profiler/Cargo.toml'
cargo test --release --manifest-path $manifest --locked
cargo run --release --manifest-path $manifest --locked -- --bench --save-baseline before
# Repeat after changing the scheduler, using the same target directory.
cargo run --release --manifest-path $manifest --locked -- --bench --baseline before
```

Each fixture holds 5,000 IDs with a four-file limit. The normal queue starts
the first four. The mixed queue promotes the final two ahead of normal and
low priorities. The late queue has three active files at the end. The full
queue has four active files at the start. Each run checks the expected IDs.
The first four benchmarks time selection against a prebuilt map. The four
`rows-` cases include constructing the map from compact rows and checking
for standalone transfers. All active IDs in these fixtures belong to the
main queue, so both implementations must choose identical files. These
cases exclude real item conversion, UI, disk I/O and network traffic.
Compare on an idle machine.

## Allocation and timing diagnostics

Build each mode separately. Run from a scratch directory because DHAT writes
`queue-heap.json` and Tracy capture writes a local trace. Choose a new
directory for each comparison.

```powershell
$scratch = New-Item -ItemType Directory (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))
$exe = Join-Path $env:CARGO_TARGET_DIR 'release/jetril-queue-profiler.exe'
cargo build --release --manifest-path $manifest --locked --features heap
Push-Location $scratch
& $exe
Pop-Location
cargo build --release --manifest-path $manifest --locked --features trace
$process = Start-Process -FilePath $exe -WorkingDirectory $scratch -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 1
tracy-capture.exe -a 127.0.0.1 -o "$scratch/queue.tracy" -s 5
$process.WaitForExit()
tracy-csvexport.exe "$scratch/queue.tracy"
```

Use Tracy 0.15.1 utilities on PATH. The client waits up to 30 seconds for
a local capture and emits 300 rounds of four zones. DHAT prints deltas for
100 passes per fixture. Instrumentation changes timings, so use Criterion
for speed comparisons. The fixture uses synthetic IDs and no user profiles.

## Correctness and trade-offs

One lookup returns state and priority together. The scheduler keeps candidates
in insertion order within each priority, then trims them to the slots left
after counting active transfers. This avoids a second pass. A queue that
turns out to be full near the end can temporarily allocate candidates it
discards. A queue already full at the front still exits immediately.

The reference test checks five states or priority combinations per entry,
five entries including two outside the saved queue, and six concurrency
settings. Separate tests cover retry delays and the 5,000-entry lookup count.
Recheck full desktop behavior when changing the membership map or how the
app combines requested downloads with saved queues.
