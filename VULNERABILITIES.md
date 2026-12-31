# Preview 33 dependency review · 31 December 2026

Cargo audit checked 884 dependencies in the root lockfile. The initial scan
reported RUSTSEC-2026-0724, RUSTSEC-2026-0740 and RUSTSEC-2026-0741.
The lockfile now selects zbus and zbus_macros 5.19.2, zvariant 5.15.2
and zvariant_utils 4.2.1. The repeat scan reported zero known vulnerabilities
and four maintenance warnings for chrono, zbus_names, zvariant and
zvariant_derive. Only chrono appeared in the Windows x64 desktop and
bridge dependency tree. The development profiler has a separate lockfile
and does not ship with the Windows binaries.

## Historical review · 15 December 2026

Preview 26 removes the GTK dependency chain containing glib 0.18.5 (GHSA-wrw7-89jp-8q8g) from Cargo.lock. See vendor/drag-windows for the Windows-only drag implementation. The scan counts below describe the older snapshot. Recheck the current lockfile in CI and the vendored source separately.

Scope: OSV batch queries for the 918 external package/version entries in Cargo.lock, plus six distinct Git revisions. All six revision queries returned no matching advisories. Matching a Git fork by its registry name and version is approximate. No claim is made about unpublished issues, bundled third-party source inside dependencies or non-Rust programs.

## Changes in the candidate

Updated serde_json 1.0.154 → 1.0.157, url 2.5.8 → 2.5.9 and rmcp 3.8.0 → 3.9.0. The rescan no longer returns RUSTSEC-2026-0649, 0650, 0659, 0592 or 0462. Five maintenance warnings and one affected library remain. glib has two identifiers for the same issue.

### Dependency audit fixes

- RUSTSEC-2026-0293. The pinned upstream librqbit-utp change permits ringbuf 0.5.3. Remove the patch once the torrent engine accepts a published fixed version.
- RUSTSEC-2026-0344. The pinned upstream wholesym revision uses object 0.40 and ruzstd 0.9.1. The local adapter in crates/wholesym-compat resolves symbol and path handles for minidump-unwind 0.27. Remove it with the patch when the released APIs align. Test native crash reports before changing either pin.

The Windows inventory has 669 packages, including 654 external notices. Run the full lockfile audit in addition to the OSV scan. No advisories are excluded by these changes.

## Remaining matches

| Dependency | Advisory | In Windows desktop normal or build tree |
|---|---|---|
| chrono 0.4.45 | [RUSTSEC-2026-0543](https://osv.dev/vulnerability/RUSTSEC-2026-0543) — chrono is unmaintained | Yes |
| glib 0.18.5 | [GHSA-wrw7-89jp-8q8g](https://osv.dev/vulnerability/GHSA-wrw7-89jp-8q8g) — Unsoundness in `Iterator` and `DoubleEndedIterator` impls for `glib::VariantStrIter` | No |
| glib 0.18.5 | [RUSTSEC-2024-0429](https://osv.dev/vulnerability/RUSTSEC-2024-0429) — Unsoundness in `Iterator` and `DoubleEndedIterator` impls for `glib::VariantStrIter` | No |
| proc-macro-error 1.0.4 | [RUSTSEC-2024-0370](https://osv.dev/vulnerability/RUSTSEC-2024-0370) — proc-macro-error is unmaintained | No |
| zbus_names 4.3.5 | [RUSTSEC-2026-0371](https://osv.dev/vulnerability/RUSTSEC-2026-0371) — `zbus_names` is unmaintained | No |
| zvariant 5.15.1 | [RUSTSEC-2026-0370](https://osv.dev/vulnerability/RUSTSEC-2026-0370) — `zvariant` is unmaintained | No |
| zvariant_derive 5.15.1 | [RUSTSEC-2026-0372](https://osv.dev/vulnerability/RUSTSEC-2026-0372) — `zvariant_derive` is unmaintained | No |

## Decisions

- chrono is a maintenance warning. Track replacement or resumed upstream maintenance.
- glib remains in the wider lockfile. Apply the upstream fix (glib 0.20.0 or newer) before shipping affected targets or tooling. No non-Windows build is cleared by this review.
- Reproduce with Python 3.11+, requests and python tools/scan_dependencies.py. It sends public package coordinates and Git revisions to OSV and writes JSON results under target/. Use cargo tree --locked -p mdm-app --edges normal,build on the target machine to distinguish the desktop build from the wider workspace.
