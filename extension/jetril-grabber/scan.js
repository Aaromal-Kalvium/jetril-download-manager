// Injected only on a toolbar click. Keep this function self-contained.
function grabPage() {
  if (!/^https?:$/.test(location.protocol)) return null;
  const selection = window.getSelection();
  const items = new Map();
  let skipped = false, bytes = 0;
  function add(raw, selected, caption = "", base = document.baseURI, button = false) {
    if (!raw || raw.startsWith("#") || raw.length > 16384) return;
    let url;
    try { url = new URL(raw, base); } catch { return; }
    const magnet = url.protocol === "magnet:" && /^urn:btih:(?:[a-f0-9]{40}|[a-z2-7]{32})$/i.test(url.searchParams.get("xt"));
    if ((!magnet && !/^https?:$/.test(url.protocol)) || url.username || url.password) return;
    const href = url.href;
    if (href.length > 16384) { skipped = true; return; }
    if (items.has(href)) {
      if (button) items.get(href).button = true;
      if (selected) items.get(href).selected = true;
      return;
    }
    if (items.size >= 5000 || bytes + href.length > 4000000) { skipped = true; return; }
    bytes += href.length;
    let name = magnet ? url.searchParams.get("dn") || "Magnet link" : url.pathname.split("/").pop();
    if (url.hash && /\.[a-z0-9]{2,7}$/i.test(url.hash)) name = url.hash.slice(1);
    try { name = decodeURIComponent(name); } catch { /* keep the encoded name */ }
    items.set(href, {href, selected, button, name: (name || caption || url.hostname).slice(0,240), magnet});
  }
  function plain(text, selected) {
    for (const m of text.matchAll(/(?:https?:\/\/|magnet:\?)[^\s<>"`]+/gi)) {
      // A query or fragment may end in literal punctuation, including signed tokens.
      let value = m[0];
      if (!/[?#]/.test(value)) value = value.replace(/[.,;!]+$/, "");
      if (m.index > 0 && text[m.index - 1] === "(" && value.endsWith(")") &&
          value.split(")").length > value.split("(").length) value = value.slice(0,-1);
      add(value, selected);
    }
  }
  // Snapshot rendered controls after a user gesture. Never click, run site code,
  // read form fields or inspect network requests to discover a download.
  const roots = [document];
  let visited = 0;
  scan: for (const root of roots) {
    const doc = root.ownerDocument || root;
    const nodes = doc.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
    for (let node = nodes.nextNode(); node; node = nodes.nextNode()) {
      if (++visited > 100000) { skipped = true; break scan; }
      if (node.shadowRoot) roots.push(node.shadowRoot);
      // contentDocument is null for cross-origin and opaque sandboxed frames.
      if (node.matches("iframe,frame")) {
        const child = node.contentDocument;
        if (child && child.location.origin === location.origin) roots.push(child);
      }
      const anchor = node.matches("a[href],area[href]");
      const media = node.matches("audio[src],video[src],audio source[src],video source[src]");
      const control = node.matches("[data-download-url],[data-file-url],[data-download-href],:is(button,[role=button]):is([data-href],[data-url])");
      if (!anchor && !media && !control) continue;
      const selected = !!selection && !selection.isCollapsed && selection.containsNode(node,true);
      if (anchor) add(node.getAttribute("href").trim(),selected,node.textContent.trim().slice(0,240),node.baseURI,node.hasAttribute("download"));
      if (media) add(node.getAttribute("src").trim(),selected,"",node.baseURI);
      if (control) {
        for (const attr of ["data-download-url","data-file-url","data-download-href","data-href","data-url"]) {
          const raw = node.getAttribute(attr)?.trim();
          if (raw && !/[\s<>"`]/.test(raw) && /^(?:https?:\/\/|\.{0,2}\/|[^:?#]+\.[a-z0-9]{1,8}(?:[?#]|$))/i.test(raw))
            add(raw,selected,"",node.baseURI,true);
        }
      }
    }
  }
  if (selection && !selection.isCollapsed) plain(selection.toString(), true);
  plain(document.body?.innerText || "", false);
  return {items: [...items.values()], skipped};
}
