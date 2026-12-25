# Jetril Link Grabber 1.6.0

Collect links from a page in Chrome or Edge and review them in Jetril for Windows Preview 32. Exit older copies from the system tray and run the Preview 32 installer to register the helper for this Windows account.

1. Extract Jetril-Link-Grabber-1.6.0.zip into a permanent folder. Keep that folder after installation.
2. Open chrome://extensions or edge://extensions and enable Developer mode.
3. Click **Load unpacked** and choose the extracted folder containing manifest.json. Pin Jetril Link Grabber.
4. Visit a normal web page. Optionally highlight a group of links before clicking the extension. Highlighted links start selected.
5. After signing in or completing a browser check, click **Scan again** to find newly rendered file buttons, media sources and links inside open shadow roots. Search or filter by file type. Tick individual links or **Select filtered** to select matches across all pages. Each page shows up to 100 links. Only checked links matching the current filters are exported.
6. Click **Send to Jetril**. For selections over 1 MiB, choose **Send in parts**. Each part waits for confirmation before the next one starts. If delivery stops, the open popup deselects confirmed links. Keep it open to retain that selection. If you close it, delivery can continue in the background. A recent count may appear when you reopen the popup on the same page. Check the desktop editor before sending again. The helper opens Jetril if needed and appends your selection to the Add download window. If the response is uncertain, check the app before trying again.
7. For portable copies or manual transfer, click **Copy links**, switch to the Jetril dashboard and press **Ctrl+V**. Review the batch before starting it. Alternatively, save a .txt file and drag it onto Jetril for web links.

The popup scans the top page and accessible same-origin frames on demand. **File buttons** shows download controls. It reads hyperlinks, visible web addresses and BitTorrent v1 magnet links. File types are inferred from names. Scroll to load more content before scanning. Scanning the same document again keeps checked links that still exist. Choose **New links** in the type menu to show addresses added since the last scan. Closing the popup clears the selection and scan history.

The scan stops collecting at 5,000 distinct links or roughly four million URL characters. Individual addresses longer than 16,384 characters are ignored. Browser settings pages and cross-origin frames are outside its scope. A link can lead to a web page, require verification or expire. The extension does not resolve protected links or send cookies to Jetril.

The extension uses activeTab and scripting to read the current page when invoked, clipboardWrite for copying and nativeMessaging to pass selected URLs to the local Jetril helper. It makes no network requests. Review exported links before sharing since URLs can contain private tokens.

## Development

From the repository root, install Python Playwright and its Chromium browser. Run python tools/test-jetril-link-grabber.py. The test uses a temporary copy with access to an intercepted fixture and simulated clipboard and native message responses. For a manual check, load the original folder, click the toolbar icon on a regular website and send links with Jetril closed and again with an existing draft. Check that downloads wait for confirmation.

Distributed under the included GPL license.

After manual verification, try **Retry site** to recheck blocked links on that site. If you have fresh direct links for an existing Preview 32 review, use **Copy links** and then **Paste matching links** in the desktop review. Only unique filenames match. Review the addresses and check the files you want. Use **Paste direct link** for an individual opaque URL. Session cookies stay in the browser. Scripts, blob URLs and protected streams may require downloading in the browser.

## Optional click capture

On a page you trust, open the extension and enable **Open file clicks in Jetril on this page**. Ordinary left clicks on recognized direct files go to the installed app for review. This setting ends when the page reloads. Hold Alt or disable the switch to use the browser. It does not inspect network traffic, login forms, blob downloads or other tabs. A file URL may include a private access token. If delivery is uncertain, check Jetril before accepting the browser fallback.
