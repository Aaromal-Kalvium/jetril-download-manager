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
let sentBatch = [];
const maxMessageBytes = 1048576;
const encoder = new TextEncoder();
const envelopeBytes = encoder.encode(JSON.stringify({links:[]})).length;
const oversized = "Over 1 MiB. Send in parts or narrow your selection.";
function classify(item) {
  item.bytes = encoder.encode(JSON.stringify(item.href)).length;
  const ext = item.name.match(/\.([a-z0-9]{1,7})$/i)?.[1].toLowerCase();
  item.kind = item.magnet ? "Torrents" : /\.(?:7z|zip)\.\d{3}$/i.test(item.name) ? "Archives" :
    Object.keys(types).find(type => types[type].split(" ").includes(ext)) || "Other";
  item.tag = item.magnet ? "magnet" : ext || "link";
}
function marked() { return visible.filter(item => picked.has(item.href)); }
// Rebuild only on bulk changes, filtering or a new delivery.
// The scanner deduplicates URLs. Marking the previous delivery as an ordered
// subsequence lets a single checkbox update its exact sent state in O(1).
let selectedCount = 0, selectedBytes = 0, selectedFromLast = 0;
function countItem(item, delta) {
  selectedCount += delta;
  selectedBytes += delta * item.bytes;
  if (item.inLast) selectedFromLast += delta;
}
function recount() {
  selectedCount = selectedBytes = selectedFromLast = 0;
  let next = 0;
  for (const item of visible) {
    item.inLast = item.href === sentBatch[next];
    if (item.inLast) next++;
    if (picked.has(item.href)) countItem(item, 1);
  }
}
function update() {
  const n = selectedCount;
  const bytes = envelopeBytes + selectedBytes + Math.max(0, n - 1);
  const tooLarge = bytes > maxMessageBytes;
  el("all").disabled = !visible.length;
  el("all").checked = !!n && n === visible.length;
  el("all").indeterminate = n > 0 && n < visible.length;
  el("save").disabled = el("copy").disabled = !n;
  const sent = n > 0 && selectedFromLast === n && sentBatch.length === n;
  el("send").hidden = tooLarge;
  el("send").disabled = sending || !n || tooLarge || sent;
  el("split").hidden = !tooLarge;
  el("split").disabled = sending || !tooLarge || !lastDocument || sent;
  el("send").textContent = sending ? "Sending…" : "Send to Jetril";
  el("status").textContent = sent ? "Already sent for review." : tooLarge ? oversized : message || (n + (visible.length > pageSize ? " selected across pages" : " selected"));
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
  recount();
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
      if (check.checked === picked.has(item.href)) return;
      if (check.checked) picked.add(item.href); else picked.delete(item.href);
      countItem(item, check.checked ? 1 : -1);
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
  items = []; error = "Scanning…"; message = error;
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
    if (!samePage) {
      sentBatch = [];
      void latestDelivery(documentId);
    }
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
  recount();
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
      sentBatch = links;
      recount();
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
function deliveryNote(job) {
  if (job.status === "accepted") return "Sent " + job.confirmed + " to Jetril for review.";
  if (job.status === "busy") return "Another batch is being sent. Try again when it finishes.";
  const counts = job.confirmed + " of " + job.total + " confirmed. ";
  switch (job.status) {
    case "sending": return counts + "Sending the remaining links…";
    case "offline": return counts + "Open Jetril, then send the remaining selection.";
    case "upgrade": return counts + "Install the latest Jetril helper.";
    case "invalid":
    case "rejected": return counts + "Check the remaining links or use Copy links.";
    default: return counts + "Check Jetril before retrying. The last part may have arrived.";
  }
}

async function latestDelivery(doc) {
  if (!doc || sending || lastDocument !== doc) return;
  try {
    const job = await chrome.runtime.sendMessage({action:"bulkStatus",document:doc});
    if (!job || sending || lastDocument !== doc) return;
    el("status").textContent = deliveryNote(job);
    if (job.status === "sending") setTimeout(() => latestDelivery(doc), 500);
  } catch { /* The extension may have been updated while the popup was open. */ }
}

el("split").onclick = async () => {
  const links = marked().map(item => item.href);
  if (sending || !links.length || !lastDocument || el("split").disabled || el("split").hidden) return;
  sending = true;
  const main = document.querySelector("main");
  main.inert = true;
  el("refresh").disabled = true;
  update();
  el("status").textContent = "Sending in parts for review…";
  let job = {status:"uncertain",confirmed:0,total:links.length};
  try {
    const reply = await chrome.runtime.sendMessage({action:"bulkReview",document:lastDocument,links});
    if (Number.isInteger(reply?.confirmed) && reply.confirmed >= 0 && reply.confirmed <= links.length) {
      job = {...reply,total:links.length};
    }
  } catch { /* Never replay an unacknowledged part. */ }
  finally {
    sending = false;
    main.inert = false;
    el("refresh").disabled = false;
  }
  if (job.status === "accepted") {
    sentBatch = links;
  } else if (job.confirmed) {
    for (const url of links.slice(0, job.confirmed)) picked.delete(url);
  }
  recount();
  showPage(offset);
  el("status").textContent = deliveryNote(job);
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
