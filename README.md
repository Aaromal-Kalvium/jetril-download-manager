# Jetril for Windows - Preview 33

Jetril is an independent fork of [Mister Download Manager](https://github.com/anefzaoui/misterdownloadmanager). It can split a supported file across Wi-Fi, Ethernet and USB tethering. One connection is enough for ordinary downloads. The server must support byte ranges for bonding, and combining connections can be slower on some networks.

**Modified 31 December 2026.** This source snapshot packages the 0.5.2-based Jetril changes, including the Windows dashboard, multi-adapter range scheduling, adapter budgets, persistent transfer graphs, Link Grabber recovery, page import and a local signed update flow. See [Changes and licensing](NOTICE.md). Original credits and warranty notices remain in place.

## Preview 33 performance

Large queues share slots with standalone downloads and preserve list order for equal priorities. Workers reuse write buffers and Jetril saves more compact download lists and resume files. See the [performance checks](docs/preview33-performance.md).

## Preview 32 batch recovery

- **Add download** flags suspect lines. Above 64 KiB, use **Problem lines only** to isolate errors or **Edit full text** to edit the whole batch. Review the valid file links first, then return to **Resume draft** for the remaining text and magnets. Check link boundaries before accepting **Split joined lines** or **Extract links**. Use **Undo edit** immediately to restore the original text.
- Choose **Save draft** to protect up to 4 MB of editor text with your Windows account. This includes any private text you pasted. Use **Open draft** from an empty editor to restore it. Unsaved editor text is temporary.
- Link Grabber reviews remember which files need sign-in, a fresh link or another manual retry. Preview 32 reads earlier reviews. Reviews containing held links use a newer format that older builds cannot reopen.
- **Send in parts** transfers large browser selections for review. Check the confirmed count before retrying if a send stops.

## Large batches

For Chrome or Edge integration, use the Windows installer and load the extracted **Jetril Link Grabber 1.6.1** folder. The portable ZIP does not register a browser helper. See the [extension instructions](extension/jetril-grabber/README.md) and [local test results](docs/preview31-batches.md).

Link Grabber groups imported links by package and shows 100 results per page in the extension. **Select filtered** applies across pages. Browser batches are limited to 5,000 links and 1 MiB per message.

The scheduler fills free slots by package priority, preserving queue order within each priority. Paused files stay paused. Recovery checkpoints keep a digest of the last saved review in memory.

## Preview 30 consolidation

This branch brings the desktop, browser extension, recovery and connection work through Preview 29 together for review against main. It also updates bytes, serde, rquickjs and the GitHub checkout action. Preview 29 remains the downloadable prerelease.

## Preview 29 browser-assisted bulk review

Use **Open page** to complete verification yourself. **Retry site** rechecks blocked links with the same protocol, host and port. It skips ready, known and busy rows. Browser cookies stay in the browser.

For new direct addresses, open Link Grabber 1.6.1 and choose **File buttons**. Use **Scan again** and the **New links** filter for content loaded while the popup stays open. Copy checked links, then choose **Paste matching links** in Jetril. Review and select the verified files before starting. Ambiguous names need individual review.

## Preview 28 connection controls

In connection settings, give adapters display names and weights (1 to 10). Extra chunk workers favor faster, higher-weight routes on new segmented transfers. A stalled route gets less work. Phone cooling is optional traffic pacing on managed routes. It caps sustained traffic after three minutes above your chosen rate and releases after a minute below half that rate. It does not read device temperature.

Automatic checks are off by default. Enabling them sends a small HTTPS request to www.gstatic.com about once per minute per eligible address family while Jetril is running. Google can see public IP addresses. Results are advisory and do not disable transfers.

## Preview 27 network diagnostics

In Connections, select a transfer to see each adapter's assignment and recent speed. Eligibility means the adapter meets the local bonding settings. A download can still use a single route. Automatic bonding needs an unlimited primary connection.

**Check connection** sends one optional HTTPS request to www.gstatic.com through the selected adapter using the configured DNS settings. Google sees the adapter's public IP. This uses a small amount of network data outside the file payload budget. The result expires after a minute or a route change. A failed check can mean the check site itself is blocked. It never changes routing. Checks are skipped for excluded or exhausted connections, explicit adapter selection and applicable proxies.

## Preview 26

Link Grabber counts duplicate URLs and groups split archives when the server supplies the filenames. Edited package settings take precedence. Public repository file links include Codeberg and Gitea. Sign-in and site challenges still require a browser.

Use **Package settings** for priority, names, extraction and session-only passwords. Move a package before any file starts. **Retry failed** targets failed files in the visible group. **Extract** opens extraction for a completed archive. Link Grabber 1.3 can capture direct file clicks on the current page with your permission. Reloading stops capture.

## Local bonding recovery in Preview 25

On supported segmented transfers, Jetril reassigns unfinished ranges when a connection drops. It uses shorter ranges after a failure, tries returning connections after a brief delay, and respects server retry times. A connection is reported as rejoined after 256 KiB of new payload. Automatic bonding needs an unlimited primary connection. All data budgets remain unlimited by default.

To compare simulated 8, 5 and 3 MiB/s connections and test a complete outage locally, run `cargo test --offline --locked --release -p mdm-engine --test e2e -- --test-threads=1 --nocapture local_bond_comparison bonded_repeated_loss_and_return`. These tests use loopback and verify SHA-256. Physical adapter performance and reconnection with a new IP address need separate testing.

## Website links and multipart downloads in Preview 24

Paste public GitHub, GitLab.com or Hugging Face file pages into Add download. Jetril requests the file version of ordinary HTTPS file pages. It leaves URLs with query strings alone on these hosts. Folder pages and gated files can still require browser interaction.

In Link Grabber, links ending in filename hints such as `#Blue%20Sky.part001.rar` can form one package per archive and host even if the path contains only an ID. The hint helps group and check parts. It cannot establish the file's identity or enable extraction by itself. For FuckingFast links, Jetril can read an unambiguous public download button. Sign-in and verification still happen in the browser.

Developers can run `cargo test --locked -p mdm-engine --test e2e live_repository_files -- --ignored --nocapture` to fetch 44 small [SharpCompress test volumes](https://github.com/adamhathcock/sharpcompress/tree/f13ee8245915f1acb0886d645c96922c543e865f/tests/TestArchives/Archives), compare their sizes and Git blob IDs, and check public GitLab and Hugging Face files. The test uses a temporary directory and does not extract archives.

## Browser verification in Preview 23

In **Review and choose folder**, keep link checks enabled. Select a blocked row and click **Open page**. Complete any sign-in or verification yourself. Jetril retries that address once on return. Browser cookies stay in the browser.

If a page reveals several direct file links, open Link Grabber 1.2, click **Scan again**, select the files and use **Copy links**. Back in the existing review, choose **Paste matching links**. Only blocked rows with unique filenames are replaced. Jetril checks the new URLs and leaves them unchecked for your review. Check the source and select the files you want. A matching filename does not establish file integrity. For opaque addresses choose one row and use **Paste direct link**.

Link review converts ordinary Dropbox file shares and public GitHub file pages to download addresses. A protected file or a browser-only stream may still require downloading on the website.

## Recovering a download in Preview 22

- If a server keeps ignoring range requests, Jetril can read the whole file on the unlimited primary connection. This can use as much data as downloading the file again. It checks saved bytes against the response and writes only missing portions. If interrupted during this check, the previous checkpoint stays in place.
- For a failed HTTP download, choose **Refresh link**, replace the address in File Properties and resume. Use a link to the same file. Jetril checks the full replacement against the partial file and verifies any expected checksum before completion. Changing hosts clears the old browser credentials. This recovery path requires a full HTTP GET response with a known matching length.
- A running queue retries temporary failures after 30, 60, 120, 240 and then 300 seconds, subject to the queue retry limit. Access, integrity and file errors that need attention wait for manual action.
- In Link Grabber, **Import trusted SHA256SUMS** takes a checksum list from a source you trust. Review possible mirrors and conflicting sizes before queuing. Matching expected hashes are hints until the files are verified. Nothing is merged or discarded automatically.

## Managing packages

Paste a batch with **Ctrl+V** and review the links in Link Grabber. Expand a package to select individual files. Use **Pause package** for that group, or **Pause shown** when a filter limits the list. **Pause file** and **Resume file** control a single part in an expanded package. Manual pauses survive restarting Jetril once the queue has been saved. Older profiles do not distinguish interrupted transfers from manual pauses. **Pause all** affects the entire queue. When every pending file is paused, **Resume all** releases those pauses.

Open Settings to configure network bonding, destination folders and browser integration. Narrow windows use tabs in place of the settings sidebar.

Open **Package settings** to rename a group, set High, Normal or Low priority, and choose whether to extract future archives. Equal priorities keep their queue order. Priority controls the next available slot and leaves active transfers alone. Recycling is optional and follows successful extraction. Passwords stay in memory only.

Choose an existing folder before any part starts. Jetril rejects conflicting names and keeps the original package intact. Changes apply to the entire package even if search hides some files.

## Published Windows prerelease (Preview 33)

Use [Link Grabber 1.6.1](https://github.com/Aaromal-Kalvium/jetril-download-manager/releases/download/preview-33/Jetril-Link-Grabber-1.6.1.zip) with the installed app.

[Windows x64 Setup](https://github.com/Aaromal-Kalvium/jetril-download-manager/releases/download/preview-33/Jetril-Preview-33-Windows-x64-Setup.exe) | [Portable ZIP](https://github.com/Aaromal-Kalvium/jetril-download-manager/releases/download/preview-33/Jetril-Preview-33-Windows-x64-Portable.zip) | [Source and checksums](https://github.com/Aaromal-Kalvium/jetril-download-manager/releases/tag/preview-33)

Preview 33 is a test build without a publicly trusted Windows signature. Read the [open dependency findings](VULNERABILITIES.md) and verify SHA256SUMS.txt before use. Setup installs for the current user. For portable use, extract the entire ZIP to a writable folder and keep data beside Jetril.exe. Keep a backup of existing profiles before upgrading. Back up newer saved reviews before returning to an earlier version.

## Review a batch

Paste one URL per line in Add download. If the clipboard includes surrounding text, use **Extract links from text** to replace it with the detected URLs. For public HTTPS listings, **Collect from pages** scans up to 20 addresses and keeps unexpanded links for review. Editing the input cancels collection. The combined limit is 2,000 links and four million URL bytes.

Choose **Review and choose folder**. With link checks enabled, only selected ready files can start. **Retry unresolved** checks problem links again and leaves successful checks alone. A browser challenge may need manual verification or a fresh direct link. A successful check cannot guarantee that a URL will still work later.

## Browser extension

[Link Grabber](extension/jetril-grabber/README.md) adds **Send to Jetril** with the Windows installer. Portable builds and [Link Grabber 1.0.1 for Preview 14](https://github.com/Aaromal-Kalvium/jetril-download-manager/releases/tag/link-grabber-v1.0.1) support clipboard import with **Ctrl+V**.

## Help build Jetril

We are looking for a **volunteer technical co-maintainer** with Rust and Windows networking experience. Start with a review or a reproducible test. [Find an opening or task](https://github.com/Aaromal-Kalvium/jetril-download-manager/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) and see [how reviews work](CONTRIBUTING.md). This is an unpaid community project. Testers with one network are welcome.

## Build an isolated Windows copy

Use a 64-bit Windows machine with Rust stable (1.95 or newer, MSVC toolchain), Visual Studio C++ Build Tools, a Windows SDK and Git. Run PowerShell from this directory. The first build downloads registry and pinned Git dependencies. Fetching needs internet access.

~~~powershell
cargo fetch --locked
cargo build --locked -p mdm-app
New-Item -ItemType Directory -Force target/sandbox/data | Out-Null
Copy-Item target/debug/misterdownloadmanager.exe target/sandbox/Jetril.exe
./target/sandbox/Jetril.exe
~~~

Keep the sandbox separate from installed copies. The adjacent data folder enables portable mode. A normal developer build needs no signing key. The Cargo package name and binary stem are inherited from MDM. The dashboard version comes from tools/preview-version.txt.

## Where to start

- [Architecture and bonding](ARCHITECTURE.md) explains how transfers move through the app.
- [Contributing](CONTRIBUTING.md) lists tests and review requirements.
- [Security and releases](SECURITY.md) explains trust boundaries and pending release work.
- [Source audit](AUDIT.md) records what was checked and what still needs review.

The files under upstream/ describe the original project. Its installer, donation links, releases and issue tracker belong to MDM. Jetril has a [project issue tracker](https://github.com/Aaromal-Kalvium/jetril-download-manager/issues) and [release destination](https://github.com/Aaromal-Kalvium/jetril-download-manager/releases). The Windows updater checks a staged signed package first, then GitHub preview releases containing both release.txt and Jetril.exe. Enable **Check GitHub daily** in Tools for optional checks. Downloads from GitHub and installation require confirmation. Exit Jetril from the tray when prompted. The updater replaces only Jetril.exe. Install the full setup for changes to the browser bridge.

To roll back, exit Jetril and run tools/Restore-Preview.ps1 from this source tree with -Target pointing to Jetril.exe, -Backup pointing to the previous executable under the adjacent backup folder, and -ExpectedHash set to the SHA-256 of the previous executable from an independently verified copy. The displaced executable stays in backup. Settings and queued files are unchanged by the script.

See [notice review](NOTICE-REVIEW.md) and [dependency scan](VULNERABILITIES.md). To rebuild the fork icons on Windows, run ./tools/icon/build-jetril.ps1 before building.

## Package a Windows preview

Use Python 3.11+, NSIS 3.13 and the Windows toolchain above. Start from a clean checkout. Use a fresh output directory outside the repository. Run the source checks before building. Release uploads are manual.

~~~powershell
python tools/check_source.py
$env:RUSTFLAGS="--remap-path-prefix=$env:USERPROFILE=/build -C link-arg=/PDBALTPATH:%_PDB%"
$env:CARGO_PROFILE_RELEASE_DEBUG="0"
$env:CARGO_PROFILE_RELEASE_LTO="off"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16"
cargo build --locked --release -p mdm-app -p mdm-ipc
python tools/package-jetril.py target/release/misterdownloadmanager.exe ../Jetril-output
~~~

The packaging script checks the desktop build markers against the current commit and preview number. It creates the installer, portable ZIP, source ZIP, extension ZIP and SHA256SUMS.txt together. For a source ZIP without Git history, build the executable with Cargo or check out the release tag to reproduce packaging. Run the installer smoke test in a disposable account and verify the portable profile before distribution.
