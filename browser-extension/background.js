const BRIDGE = "http://127.0.0.1:17420";

async function isBridgeReady() {
  try {
    const res = await fetch(`${BRIDGE}/ping`, { method: "GET" });
    if (!res.ok) return false;
    const data = await res.json();
    return Boolean(data && data.enabled);
  } catch {
    return false;
  }
}

async function isExtensionEnabled() {
  const { enabled } = await chrome.storage.local.get({ enabled: true });
  return Boolean(enabled);
}

chrome.downloads.onCreated.addListener(async (item) => {
  if (!item || !item.url) return;
  if (!item.url.startsWith("http://") && !item.url.startsWith("https://")) return;

  const extEnabled = await isExtensionEnabled();
  if (!extEnabled) return;

  const ready = await isBridgeReady();
  if (!ready) return;

  try {
    const resp = await fetch(`${BRIDGE}/capture`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        url: item.finalUrl || item.url,
        filename: item.filename || null,
        referrer: item.referrer || null,
      }),
    });
    if (resp.ok) {
      chrome.downloads.cancel(item.id, () => {
        chrome.downloads.erase({ id: item.id });
      });
    }
  } catch {
    // Fallback to browser download if bridge failed
  }
});
