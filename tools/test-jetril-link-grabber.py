"""Run from the repository root with Python, Playwright and Chromium."""
import json
import os
from pathlib import Path
import shutil
import tempfile

from playwright.sync_api import sync_playwright, expect

fixture = '<div id="sel"><a href="/one?x=1&amp;y=2#part01.rar">One</a> https://fixture.test/book.pdf?token=abc!</div>'
fixture += '<a href="/one?x=1&amp;y=2#part01.rar">Duplicate</a>'
fixture += '<a href="magnet:?xt=urn:btih:' + 'a'*40 + '">Torrent</a>'
fixture += ''.join(f'<a href="{url}">Skip</a>' for url in
                   ('#skip','javascript:void(0)','mailto:a@example.org','https://user:pass@fixture.test/'))
fixture += ''.join(f'<a href="/file{i}.zip">Part</a>' for i in range(500))

with sync_playwright() as p, tempfile.TemporaryDirectory() as temp:
    ext = Path(temp)/'extension'
    shutil.copytree('extension/jetril-grabber', ext)
    manifest = json.loads((ext/'manifest.json').read_text())
    assert set(manifest['permissions']) == {'activeTab','scripting','clipboardWrite','nativeMessaging'}
    assert 'host_permissions' not in manifest
    import base64, hashlib
    key = hashlib.sha256(base64.b64decode(manifest['key'])).hexdigest()[:32]
    extension_id = ''.join(chr(ord('a') + int(x, 16)) for x in key)
    host = json.loads(Path('tools/org.jetril.grabber.json').read_text())
    assert host['allowed_origins'] == [f'chrome-extension://{extension_id}/']
    assert host['allowed_origins'][0] in Path('crates/ipc/src/bin/jetril-bridge.rs').read_text()
    # Simulate the browser toolbar grant for the intercepted fixture only.
    manifest['host_permissions'] = ['https://fixture.test/*']
    manifest['background'] = {'service_worker':'test.js'}
    (ext/'manifest.json').write_text(json.dumps(manifest))
    (ext/'test.js').write_text("""
        globalThis.clicks=[];
        chrome.runtime.sendNativeMessage=async (host, data)=>{
            globalThis.clicks.push({host,data});
            return {status:"accepted"};
        };
        importScripts('capture-worker.js');
        chrome.runtime.onInstalled.addListener(()=>{});
    """)
    ctx = p.chromium.launch_persistent_context(
        str(Path(temp)/'user'), headless=True, channel='chromium',
        executable_path=os.getenv('JETRIL_CHROME'),
        args=[f'--disable-extensions-except={ext}', f'--load-extension={ext}'])
    try:
        worker = ctx.service_workers[0] if ctx.service_workers else ctx.wait_for_event('serviceworker')
        page = ctx.pages[0]
        ctx.route('https://fixture.test/**', lambda r:r.fulfill(content_type='text/html',body=fixture))
        page.goto('https://fixture.test/index')
        page.locator('#sel').evaluate('(e)=>window.getSelection().selectAllChildren(e)')
        popup = ctx.new_page()
        popup.set_default_timeout(4000)
        popup.set_viewport_size({'width':410,'height':500})
        # Run the popup in a tab, target the fixture and avoid changing the system clipboard.
        popup.add_init_script("""const queryTabs = chrome.tabs.query.bind(chrome.tabs);
            chrome.tabs.query = () => queryTabs({url:'https://fixture.test/*'});
            Object.defineProperty(navigator,'clipboard',{value:{writeText:async t=>window.copied=t}});""")
        popup.goto(worker.url.replace('test.js','popup.html'))
        expect(popup.locator('#count')).to_have_text('2 of 503 links')
        popup.click('#copy')
        assert popup.evaluate('window.copied').splitlines() == [
            'https://fixture.test/one?x=1&y=2#part01.rar','https://fixture.test/book.pdf?token=abc!']
        popup.click('#page')
        popup.check('#all')
        popup.fill('#search','file')
        expect(popup.locator('#count')).to_have_text('500 of 503 links')
        assert popup.evaluate("document.querySelector('footer').getBoundingClientRect().bottom <= 500")
        popup.evaluate("""() => {
            window.sent = [];
            chrome.runtime.sendNativeMessage = async (host, data) => {
                window.sent.push({host, data});
                return {status: 'accepted'};
            };
        }""")
        popup.click('#send')
        expect(popup.locator('#send')).to_be_disabled()
        popup.click('#copy')
        links = [f'https://fixture.test/file{i}.zip' for i in range(500)]
        assert popup.evaluate('window.copied').splitlines() == links
        assert popup.evaluate('window.sent') == [{'host':host['name'], 'data':{'links':links}}]
        assert popup.evaluate("document.body.scrollWidth <= 410")
        with popup.expect_download() as download:
            popup.click('#save')
        assert download.value.path().read_text().splitlines() == links
        popup.fill('#search','')
        popup.select_option('#kind','Torrents')
        expect(popup.locator('#count')).to_have_text('1 of 503 links')
        popup.uncheck('#all')
        expect(popup.locator('#copy')).to_be_disabled()
        popup.fill('#search','absent')
        expect(popup.locator('#save')).to_be_disabled()
        page.evaluate("""() => {
            window.getSelection().removeAllRanges();
            const root = document.body.appendChild(document.createElement('div')).attachShadow({mode:'open'});
            root.innerHTML = '<button data-download-url="/fresh.zip?sign=x%2By">Save</button>' +
                '<a href="/fresh.zip?sign=x%2By">Same</a><button data-href="javascript:alert(1)">Skip</button>' +
                '<button data-file-url="https://user:test@fixture.test/unsafe.zip">Skip</button>' +
                '<video preload="none"><source src="/movie.mp4"></video><audio src="blob:null/test"></audio>';
            document.body.insertAdjacentHTML('beforeend','<button data-file-url="report.pdf">Get</button>');
        }""")
        popup.click('#refresh')
        expect(popup.locator('#count')).to_have_text('506 of 506 links')
        popup.fill('#search','fresh.zip')
        popup.check('#all')
        popup.click('#copy')
        assert popup.evaluate('window.copied') == 'https://fixture.test/fresh.zip?sign=x%2By'
        print('PASS dynamic buttons, open shadow roots, media sources and signed query preservation')
        ctx.route("https://other.test/**", lambda r:r.fulfill(content_type="text/html",body='<a download href="/hidden.zip">Hidden</a>'))
        page.evaluate("""async () => {
            const frame = document.body.appendChild(document.createElement('iframe'));
            const foreign = document.body.appendChild(document.createElement('iframe'));
            foreign.src = 'https://other.test/check';
            await new Promise(resolve => { foreign.onload = resolve; });
            frame.src = '/folder/check';
            await new Promise(resolve => { frame.onload = resolve; });
            frame.contentDocument.body.innerHTML = '<button data-download-href="item.zip?key=a%2Bb">File</button>' +
                '<div role="button" data-url="./second.7z">Part</div>' +
                '<a download href="report.ods">Report</a><button data-url="javascript:void(0)">Bad</button>';
        }""")
        popup.click('#refresh')
        expect(popup.locator('#count')).to_have_text('509 of 509 links')
        popup.select_option('#kind','new')
        expect(popup.locator('#count')).to_have_text('3 of 509 links')
        expect(popup.locator('#send')).to_be_disabled()
        popup.select_option('#kind','')
        popup.click('#buttons')
        expect(popup.locator('#count')).to_have_text('5 of 509 links')
        popup.click('#copy')
        assert popup.evaluate('window.copied') == 'https://fixture.test/fresh.zip?sign=x%2By'
        popup.fill('#search','/folder/')
        popup.check('#all')
        popup.click('#copy')
        assert popup.evaluate('window.copied').splitlines() == [
            'https://fixture.test/folder/item.zip?key=a%2Bb',
            'https://fixture.test/folder/second.7z',
            'https://fixture.test/folder/report.ods']
        page.evaluate("document.querySelector('iframe').remove()")
        popup.click('#refresh')
        expect(popup.locator('#count')).to_have_text('2 of 506 links')
        popup.click('#copy')
        assert popup.evaluate('window.copied') == 'https://fixture.test/fresh.zip?sign=x%2By'
        print('PASS frame base, file buttons, safe rescan and vanished selection removal')
        # Test the real listener and service worker with a simulated native host.
        page.evaluate("""() => {
            window.normal=0;
            document.addEventListener("click", e=>{e.preventDefault();window.normal++});
            const link=document.createElement("a");
            link.id="capture-test";
            link.href="/movie.7z.001?token=signed%2Btoken";
            link.textContent="Part";
            document.body.prepend(link);
        }""")
        expect(popup.locator('#capture')).not_to_be_checked()
        page.click('#capture-test')
        popup.check('#capture')
        expect(popup.locator('#capture')).to_be_enabled()
        page.click('#capture-test')
        page.click('#capture-test',modifiers=['Alt'])
        page.eval_on_selector('#capture-test', 'a=>a.click()')
        popup.uncheck('#capture')
        expect(popup.locator('#capture')).to_be_enabled()
        page.click('#capture-test')
        assert page.evaluate('window.normal') == 4
        assert worker.evaluate('globalThis.clicks') == [{'host':host['name'],'data':{'links':['https://fixture.test/movie.7z.001?token=signed%2Btoken']}}]
        print('PASS opt-in click capture, Alt bypass, synthetic clicks, disable and signed URL')
        page.evaluate("""() => {
            const links = Array.from({length:5000}, (_,i) => {
                const a = document.createElement('a');
                a.href = '/batch' + i + '.zip';
                a.textContent = 'Part ' + i;
                return a;
            });
            document.body.replaceChildren(...links);
        }""")
        popup.click('#refresh')
        popup.click('#page')
        expect(popup.locator('#count')).to_have_text('5000 of 5000 links')
        expect(popup.locator('.row')).to_have_count(100)
        popup.check('#all')
        popup.click('#next')
        expect(popup.locator('#position')).to_have_text('2/50')
        popup.locator('.row input').first.uncheck()
        popup.click('#prev')
        expect(popup.locator('.row input').first).to_be_checked()
        popup.click('#next')
        expect(popup.locator('.row input').first).not_to_be_checked()
        popup.check('#all')
        popup.click('#send')
        expect(popup.locator('#send')).to_be_disabled()
        assert popup.evaluate('window.sent.at(-1).data.links') == [
            f'https://fixture.test/batch{i}.zip' for i in range(5000)]
        assert popup.evaluate("document.body.scrollWidth <= 410 && document.querySelector('footer').getBoundingClientRect().bottom <= 500")
        # Instrument membership checks, not wall time. A row change must not
        # scan the 5,000-link selection, even when matching a previous send.
        reads = popup.evaluate("""() => {
            let count = 0;
            const has = picked.has;
            picked.has = function (href) { count++; return has.call(this, href); };
            try {
                const row = document.querySelector('.row input');
                row.click();
                if (document.getElementById('send').disabled) throw Error('still sent after unchecking');
                row.click();
                if (!document.getElementById('send').disabled) throw Error('duplicate allowed');
                const toggles = count;
                count = 0;
                document.getElementById('next').click();
                return [toggles, count];
            } finally {
                delete picked.has;
            }
        }""")
        print('Selection lookups for two toggles and paging:', reads)
        assert reads[0] <= 2 and reads[1] <= 100
        expect(popup.locator('#position')).to_have_text('3/50')
        expect(popup.locator('#send')).to_be_disabled()
        popup.fill('#search','batch4999.zip')
        expect(popup.locator('.row')).to_have_count(1)
        expect(popup.locator('#pager')).to_be_hidden()
        print('PASS 5000 links, bounded rows, cross-page selection and complete export')
        page.evaluate("""() => {
            for (const a of document.links) a.search = 'q=' + 'x'.repeat(225);
        }""")
        popup.click('#refresh')
        expect(popup.locator('#count')).to_have_text('5000 of 5000 links')
        popup.check('#all')
        expect(popup.locator('#send')).to_be_disabled()
        expect(popup.locator('#status')).to_contain_text('1 MiB')
        expect(popup.locator('#copy')).to_be_enabled()
        popup.fill('#search','batch4999.zip')
        expect(popup.locator('#send')).to_be_enabled()
        popup.click('#send')
        expect(popup.locator('#send')).to_be_disabled()
        assert popup.evaluate('window.sent.at(-1).data.links') == [
            'https://fixture.test/batch4999.zip?q=' + 'x'*225]
        # Same count with a different URL must remain sendable. Restoring
        # the previous filter should suppress duplicate delivery again.
        popup.fill('#search','batch4998.zip')
        expect(popup.locator('#send')).to_be_enabled()
        popup.fill('#search','batch4999.zip')
        expect(popup.locator('#send')).to_be_disabled()
        popup.locator('.row input').first.uncheck()
        expect(popup.locator('#copy')).to_be_disabled()
        popup.locator('.row input').first.check()
        expect(popup.locator('#copy')).to_be_enabled()
        expect(popup.locator('#send')).to_be_disabled()
        print('PASS oversized selection warning and exact filtered send')
        # Exact wire limit, one additional byte and unsafe input.
        assert worker.evaluate("""() => {
            const links = Array.from({length:65}, (_,n) => "https://fixture.test/"+n+"/"+"a".repeat(16000));
            const n = 1048576 - JSON.stringify({links}).length;
            for (let i = 0; i < n; i++) links[i % links.length] += "b";
            if (splitSelection(links)?.length !== 1) return false;
            links[64] += "c";
            const parts = splitSelection(links);
            return parts?.length === 2 && parts.flat().join(" ") === links.join(" ")
                && ["file:///a","https://user@example.com/","https://example.org/a b",
                    "https://example.org/"+"a".repeat(16384)].every(x => !splitSelection([x]))
                && !splitSelection(Array(5001).fill("https://fixture.test/a"));
        }""")
        print('PASS exact 1 MiB boundary, overflow and unsafe message rejection')
        # Verify native frame sizes and that partial delivery never replays a
        # confirmed part. The helper and page run only in this temporary profile.
        page.evaluate("""() => {
            for (const a of document.links) a.search = 'q=' + 'x'.repeat(460);
        }""")
        popup.click('#refresh')
        expect(popup.locator('#count')).to_have_text('5000 of 5000 links')
        popup.check('#all')
        expect(popup.locator('#split')).to_be_enabled()
        assert popup.evaluate("document.body.scrollWidth <= 410 && document.querySelector('footer').getBoundingClientRect().bottom <= 500")
        worker.evaluate("""() => {
            globalThis.parts = [];
            chrome.runtime.sendNativeMessage = async (host, data) => {
                const bytes = new TextEncoder().encode(JSON.stringify(data)).length;
                const names = data.links.map(url => new URL(url).pathname);
                globalThis.parts.push({host,bytes,names});
                return {status:globalThis.parts.length === 2 ? 'offline' : 'accepted'};
            };
        }""")
        popup.click('#split')
        expect(popup.locator('#status')).to_contain_text('confirmed.',timeout=12000)
        parts = worker.evaluate('globalThis.parts')
        assert len(parts) == 2
        assert all(0 < x['bytes'] <= 1048576 and x['host'] == host['name'] for x in parts)
        accepted = len(parts[0]['names'])
        assert 0 < accepted < 5000
        expect(popup.locator('.row input').first).not_to_be_checked()
        expect(popup.locator('#split')).to_be_enabled()
        popup.click('#split')
        expect(popup.locator('#status')).to_have_text(f'Sent {5000-accepted} to Jetril for review.',timeout=12000)
        parts = worker.evaluate('globalThis.parts')
        assert parts[2]['names'] == parts[1]['names']
        delivered = [name for part in [parts[0], *parts[2:]] for name in part['names']]
        assert delivered == [f'/batch{i}.zip' for i in range(5000)]
        assert all(x['bytes'] <= 1048576 for x in parts)
        expect(popup.locator('#split')).to_be_disabled()
        print('PASS multipart size, partial failure, confirmed selections and ordered resume')
        popup.check('#all')
        worker.evaluate("""() => {
            globalThis.attempts = 0;
            chrome.runtime.sendNativeMessage = async () => {
                globalThis.attempts++;
                throw new Error("lost reply");
            };
        }""")
        popup.click('#split')
        expect(popup.locator('#status')).to_contain_text('Check Jetril before retrying')
        assert worker.evaluate('globalThis.attempts') == 1
        expect(popup.locator('#all')).to_be_checked()
        print('PASS unknown delivery stops without replay')
        # Losing the extension popup on app launch must not cancel the worker.
        popup.check('#all')
        worker.evaluate("""() => {
            globalThis.completed = 0;
            chrome.runtime.sendNativeMessage = async (_,data) => {
                await new Promise(resolve => setTimeout(resolve,300));
                globalThis.completed += data.links.length;
                return {status:'accepted'};
            };
        }""")
        popup.click('#split')
        popup.close()
        import time
        for _ in range(80):
            if worker.evaluate('globalThis.completed') == 5000:
                break
            time.sleep(.1)
        assert worker.evaluate('globalThis.completed') == 5000
        popup = ctx.new_page()
        popup.add_init_script("""const queryTabs = chrome.tabs.query.bind(chrome.tabs);
            chrome.tabs.query = () => queryTabs({url:'https://fixture.test/*'});""")
        popup.goto(worker.url.replace('test.js','popup.html'))
        expect(popup.locator('#status')).to_have_text('Sent 5000 to Jetril for review.')
        print('PASS background delivery after popup closes and receipt on reopen')
        page.goto('about:blank')
        popup.click('#refresh')
        expect(popup.locator('#status')).to_have_text('Page unavailable')
        print('PASS selection, deduplication, URL safety, 500 links, filters, layout, copy, save and unavailable tab')
    finally:
        ctx.close()
