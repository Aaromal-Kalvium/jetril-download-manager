// Injected in Chrome's isolated world using the toolbar's current-page grant.
function fileClicks(enable) {
  const key = "__jetrilFileClicks";
  if (!/^https?:$/.test(location.protocol)) return null;
  if (enable === false && globalThis[key]) {
    document.removeEventListener("click", globalThis[key], true);
    delete globalThis[key];
  }
  if (enable === true && !globalThis[key]) {
    const pending = new Set();
    const listener = async event => {
      if (!event.isTrusted || event.defaultPrevented || !event.cancelable || event.button !== 0 ||
          event.altKey || event.ctrlKey || event.shiftKey || event.metaKey) return;
      const link = event.composedPath().find(node => node instanceof HTMLAnchorElement);
      if (!link || !link.hasAttribute("href") || link.hasAttribute("onclick") ||
          link.getAttribute("href").trim().startsWith("#")) return;
      let file;
      try { file = new URL(link.href); } catch { return; }
      if (!/^https?:$/.test(file.protocol) || file.username || file.password ||
          file.href.length > 16384 || !/\.(?:zip|rar|7z|tar|gz|xz|iso|exe|msi|msix|apk|pdf|epub|mp4|mkv|mp3|flac|gguf|safetensors|(?:zip|7z)\.\d{3})$/i.test(file.pathname)) return;
      if (!chrome.runtime?.id) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (pending.has(file.href)) return;
      pending.add(file.href);
      let reply;
      try {
        reply = await chrome.runtime.sendMessage({fileClick:file.href});
      } catch { /* The browser can still handle this click. */ }
      finally { pending.delete(file.href); }
      if (reply !== "accepted" && confirm("Jetril did not confirm receipt. Check the review window to avoid duplicates. Open this file in the browser?")) {
        const fallback = document.createElement("a");
        fallback.href = file.href;
        fallback.rel = "noopener noreferrer";
        if (link.hasAttribute("download")) fallback.download = link.download;
        fallback.click();
      }
    };
    globalThis[key] = listener;
    document.addEventListener("click", listener, true);
  }
  return Boolean(globalThis[key]);
}

const capture = document.getElementById("capture");
async function setCapture(change) {
  capture.disabled = true;
  try {
    const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
    const [{result}] = await chrome.scripting.executeScript({
      target:{tabId:tab.id},func:fileClicks,args:change ? [capture.checked] : []
    });
    capture.checked = result === true;
    capture.disabled = result === null;
  } catch {
    capture.checked = false;
    if (change) document.getElementById("status").textContent = "Reopen the extension on a regular web page.";
  }
}
capture.onchange = () => setCapture(true);
setCapture(false);
