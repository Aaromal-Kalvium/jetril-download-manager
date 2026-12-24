# Preview 31 large-batch checks

The initial local Windows x64 comparison used Preview 31 commit `2486b8d` and Preview 30 commit `33c086a` with the same
`large_batch_5000` test added to both builds. Each process imports 5,000 synthetic
URLs across 2,500 interleaved source pages. It builds the row list ten times,
collapses a package, excludes one unchecked and one blocked link, and checks
the order and count of the 4,998 remaining files. No external downloads run.

| Median of seven runs after warm-up | Preview 30 | Preview 31 |
| --- | ---: | ---: |
| Import | 210.04 ms | 69.83 ms |
| Build rows ten times | 831.34 ms | 12.11 ms |
| Collect selection | 55.59 ms | 7.09 ms |
| Test process peak working set | 15.82 MiB | 14.86 MiB |

Run the release test executable with `large_batch_5000 --nocapture`. Alternate
which version goes first on each pair of runs. The peak working set comes from
Windows process counters sampled during each run. This measures a test process,
without GUI rendering, and varies with hardware and other build activity.

## Other local checks

- `schedule_5000_links` covers occupied slots, paused downloads, retry delay,
  priorities, stable order and standalone downloads sharing the main limit.
- `batch_crash_restart` force-stops isolated processes before and after saving
  the first 2,000 queued items. Restoring the review preserves folder choices
  and exclusions. The final queue contains exactly 4,000 unique downloads.
- `python tools/test-jetril-link-grabber.py` checks selection across pages and
  exports 5,000 links to a simulated native receiver. With all links selected,
  the Link Grabber 1.5.0 Chromium popup used a median 2.68 MB of JavaScript heap after garbage
  collection across three runs, down from 3.98 MB with extension 1.4.0.
  Browser-wide memory and sustained network throughput are outside this test.

## Pre-publication regression checks

- Pasting into a partially queued review must keep queued addresses excluded.
  URL fragments are display hints. Query strings remain part of the address.
- If an autosave disappears while a review is open, the next checkpoint must
  recreate it even when the selections have stayed the same.
- The compact Add download test uses 5,000 long URLs at three window sizes.
- Link Grabber 1.5.1 checks the encoded native message size before enabling
  Send. The browser fixture checks a selection over 1 MiB, then filters to
  one file and verifies the exact delivered address.
