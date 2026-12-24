const el = id => document.getElementById(id);
const types = {
  Archives: "zip rar 7z tar bz2 gz tgz xz zst iso",
  Media: "mp3 mp4 m4a wav ogg flac avi mkv webm mov jpg jpeg png gif webp",
  Documents: "pdf epub doc docx txt ppt pptx csv xls xlsx odt ods mobi azw3",
  Installers: "exe msi dmg apk deb rpm msix",
  Torrents: "torrent"
};
let items = [], visible = [], selectionOnly = false, message = "", error = "";
const picked = new Set();
let buttonsOnly = false, lastDocument;
let sending = false;
let sentBatch = "";
const maxMessageBytes = 1048576;
const encoder = new TextEncoder();
const envelopeBytes = encoder.encode(JSON.stringify({links:[]})).length;
const oversized = "Over 1 MiB. Filter the list or use Copy links.";
function classify(item) {
  item.bytes = encoder.encode(JSON.stringify(item.href)).length;
  const ext = item.name.match(/\.([a-z0-9]{1,7})$/i)?.[1].toLowerCase();
  item.kind = item.magnet ? "Torrents" : /\.(?:7z|zip)\.\d{3}$/i.test(item.name) ? "Archives" :
    Object.keys(types).find(type => types[type].split(" ").includes(ext)) || "Other";
  item.tag = item.magnet ? "magnet" : ext || "link";
}
function marked() { return visible.filter(item => picked.has(item.href)); }
function update() {
  const selected = marked();
  const n = selected.length;
  const bytes = selected.reduce((sum, item) => sum + item.bytes, envelopeBytes + Math.max(0, n - 1));
  const tooLarge = bytes > maxMessageBytes;
  el("all").disabled = !visible.length;
  el("all").checked = !!n && n === visible.length;
  el("all").indeterminate = n > 0 && n < visible.length;
  el("save").disabled = el("copy").disabled = !n;
  el("send").disabled = sending || !n || tooLarge || (!!sentBatch && selected.map(i => i.href).join("\r\n") === sentBatch);
  el("send").textContent = sending ? "Sendingâ€¦" : "Send to Jetril";
  el("status").textContent = tooLarge ? oversized : message || (n + (visible.length > pageSize ? " selected across pages" : " selected"));
  if (!error && !message.startsWith("Scan limit")) message = "";
}
const pageSize = 100;
let offset = 0;
el("prev").onclick = () => showPage(offset - pageSize);
el("next").onclick = () => showPage(offset + pageSize);
function draw() {
  const query = el("search").value.toLowerCase().trim();
  const kind = el("kind").value;
  visible = items.filter(i => (!buttonsOnly || i.button) && (!selectionOnly || i.selected) && (kind === "new" ? i.fresh : !kind || i.kind === kind)
    && (!query || (i.name+" "+i.href).toLowerCase().includes(query)));
  el("page").setAttribute("aria-pressed", String(!selectionOnly && !buttonsOnly));
  el("buttons").setAttribute("aria-pressed",String(buttonsOnly));
  el("highlight").setAttribute("aria-pressed", String(selectionOnly));
  el("count").textContent = visible.length + " of " + items.length + " links";
  el("empty").hidden = !!visible.length;
  el("empty").textContent = error || (!items.length ? "No links found. Open a page containing links and scan again." :
    buttonsOnly && !items.some(i => i.button) ? "No file buttons found. Finish verification, then scan again." :
    selectionOnly && !items.some(i => i.selected) ? "Highlight links on the page, then reopen Jetril." : "Try another search or file type.");
  showPage(0);
}
function showPage(start) {
  offset = Math.max(0, start);
  el("pager").hidden = visible.length <= pageSize;
  el("prev").disabled = !offset;
  el("next").disabled = offset + pageSize >= visible.length;
  el("position").textContent = (1 + offset / pageSize) + "/" + Math.ceil(visible.length / pageSize);
  const list = el("list");
  const rows = document.createDocumentFragment();
  for (const item of visible.slice(offset, offset + pageSize)) {
    const row = document.createElement("label");
    row.className = "row";
    const check = document.createElement("input");
    check.type = "checkbox";
    check.checked = picked.has(item.href);
    check.onchange = () => {
      if (check.checked) picked.add(item.href); else picked.delete(item.href);
      update();
    };
    const text = document.createElement("span");
    const name = document.createElement("b");
    const address = document.createElement("small");
    const type = document.createElement("em");
    name.textContent = item.name;
    address.textContent = item.href;
    row.title = item.href;
    type.textContent = item.tag;
    text.append(name,address);
    row.append(check,text,type);
    rows.append(row);
  }
  list.replaceChildren(rows);
  list.scrollTop = 0;
  update();
}
async function scan() {
  el("refresh").disabled = true;
  const previous = new Set(items.map(i => i.href));
  const checked = new Set(picked);
  items = []; error = "Scanningâ€¦"; message = error;
  el("kind").value = el("search").value = "";
  picked.clear();
  draw();
  try {
    const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
    const [{result,documentId}] = await chrome.scripting.executeScript({target:{tabId:tab.id},func:grabPage});
    if (!result) throw new Error();
    items = result.items;
    items.forEach(classify);
    const samePage = !!documentId && documentId === lastDocument;
    lastDocument = documentId;
    el("kind").querySelector('[value="new"]').disabled = !samePage;
    for (const item of items) item.fresh = samePage && !previous.has(item.href);
    buttonsOnly = samePage && buttonsOnly;
    selectionOnly = !buttonsOnly && items.some(i => i.selected);
    for (const i of items) {
      if (samePage && previous.has(i.href) ? checked.has(i.href) : i.selected) picked.add(i.href);
    }
    error = "";
    message = result.skipped ? "Scan limit reached. Some links were skipped." :
      samePage ? items.filter(i => i.fresh).length + " new links since last scan" : "";
  } catch {
    error = "This tab cannot be scanned. Open a regular HTTP or HTTPS page and try again.";
    message = "Page unavailable";
  } finally {
    el("refresh").disabled = false;
    draw();
  }
}
el("page").onclick = () => { buttonsOnly = selectionOnly = false; draw(); };
el("buttons").onclick = () => { buttonsOnly = true; selectionOnly = false; draw(); };
el("highlight").onclick = () => { buttonsOnly = false; selectionOnly = true; draw(); };
el("refresh").onclick = scan;
el("search").oninput = el("kind").onchange = draw;
el("all").onchange = () => {
  const on = el("all").checked;
  for (const item of visible) if (on) picked.add(item.href); else picked.delete(item.href);
  for (const check of el("list").querySelectorAll("input")) check.checked = on;
  update();
};
function batch() { return marked().map(i => i.href).join("\r\n"); }
el("send").onclick = async () => {
  const links = marked().map(item => item.href);
  if (sending || !links.length) return;
  if (encoder.encode(JSON.stringify({links})).length > maxMessageBytes) {
    el("status").textContent = oversized;
    return;
  }
  sending = true;
  update();
  let note = "Check Jetril for the batch before retrying.";
  try {
    const reply = await chrome.runtime.sendNativeMessage("org.jetril.grabber", {links});
    if (reply?.status === "accepted") {
      sentBatch = links.join("\r\n");
      note = "Sent " + links.length + " to Jetril for review.";
    } else if (reply?.status === "upgrade") {
      note = "Exit the older app, install the latest Jetril version and try again.";
    } else if (["invalid", "rejected"].includes(reply?.status)) {
      note = "Batch rejected. Check the links or copy them.";
    } else if (reply?.status === "offline") {
      note = "Open Jetril and try again.";
    }
  } catch (err) {
    if (/not found|forbidden|failed to start/i.test(err.message)) {
      note = "Install Jetril or use Copy links.";
    }
  } finally {
    sending = false;
    update();
    el("status").textContent = note;
  }
};
el("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(batch());
    el("status").textContent = "Copied. Use Paste matching links for blocked files or Ctrl+V for a new batch.";
  } catch { el("status").textContent = "Clipboard unavailable. Save a text file instead."; }
};
el("save").onclick = () => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([batch()],{type:"text/plain;charset=utf-8"}));
  a.download = "Jetril-links.txt";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
  el("status").textContent = "Drag the saved text file onto Jetril to import.";
};
scan();
