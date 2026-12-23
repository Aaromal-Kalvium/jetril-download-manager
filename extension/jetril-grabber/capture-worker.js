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
