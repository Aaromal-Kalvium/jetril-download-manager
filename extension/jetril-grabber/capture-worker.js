chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.id !== chrome.runtime.id || !sender.tab || sender.frameId !== 0 ||
      !/^https?:\/\//.test(sender.url || "") || typeof message?.fileClick !== "string" ||
      message.fileClick.length > 16384) return;
  let url;
  try { url = new URL(message.fileClick); } catch { return; }
  if (!/^https?:$/.test(url.protocol) || url.username || url.password) return;
  chrome.runtime.sendNativeMessage("org.jetril.grabber", {links:[url.href]})
    .then(reply => respond(reply?.status || "unknown"), () => respond("unavailable"));
  return true;
});

// Launching Jetril may dismiss the popup. Keep the ordered send in the
// background worker. Retain only counts and a document ID after completion.
let bulkJob;
const bulkLimit = 1048576;
function splitSelection(urls) {
  if (!Array.isArray(urls) || !urls.length || urls.length > 5000) return null;
  const encoder = new TextEncoder();
  const envelope = encoder.encode(JSON.stringify({links:[]})).length;
  let size = envelope, total = 0, part = [];
  const parts = [];
  for (const raw of urls) {
    if (typeof raw !== "string" || !raw || raw.length > 16384 || /[\s\x00-\x1f\x7f]/.test(raw)) return null;
    total += raw.length;
    if (total > 4000000 || !/^(https?:\/\/|magnet:\?)/.test(raw)) return null;
    let url;
    try { url = new URL(raw); } catch { return null; }
    if (url.username || url.password || url.href !== raw) return null;
    const bytes = encoder.encode(JSON.stringify(raw)).length;
    if (bytes + envelope > bulkLimit) return null;
    if (size + bytes + (part.length ? 1 : 0) > bulkLimit) {
      parts.push(part);
      part = [];
      size = envelope;
    }
    size += bytes + (part.length ? 1 : 0);
    part.push(raw);
  }
  parts.push(part);
  return parts;
}

async function sendSelection(parts, job) {
  let status = "accepted";
  for (const links of parts) {
    try {
      const reply = await chrome.runtime.sendNativeMessage("org.jetril.grabber", {links});
      if (reply?.status !== "accepted") {
        status = ["invalid","rejected","offline","upgrade"].includes(reply?.status)
          ? reply.status : "uncertain";
        break;
      }
      job.confirmed += links.length;
    } catch {
      status = "uncertain";
      break;
    }
  }
  job.status = status;
  job.finished = Date.now();
  return job;
}

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.id !== chrome.runtime.id || sender.url !== chrome.runtime.getURL("popup.html") ||
      typeof message?.document !== "string" || !message.document) return;
  if (message.action === "bulkStatus") {
    const recent = bulkJob && (bulkJob.status === "sending" || Date.now() - bulkJob.finished < 120000);
    respond(recent && bulkJob.document === message.document ? bulkJob : null);
    return;
  }
  if (message.action !== "bulkReview") return;
  if (bulkJob?.status === "sending") {
    respond({status:"busy", confirmed:0});
    return;
  }
  const parts = splitSelection(message.links);
  if (!parts || parts.length < 2) {
    respond({status:"invalid", confirmed:0});
    return;
  }
  bulkJob = {document:message.document, total:message.links.length, confirmed:0, status:"sending"};
  sendSelection(parts, bulkJob).then(respond);
  return true;
});
