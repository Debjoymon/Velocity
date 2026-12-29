const BRIDGE = "http://127.0.0.1:17420";
const statusEl = document.getElementById("status");
const toggleEl = document.getElementById("toggle");

async function refresh() {
  try {
    const res = await fetch(`${BRIDGE}/ping`);
    if (res.ok) {
      statusEl.textContent = "Connected";
      statusEl.className = "ok";
    } else {
      statusEl.textContent = "Offline";
      statusEl.className = "off";
    }
  } catch {
    statusEl.textContent = "Velocity not running";
    statusEl.className = "off";
  }
}

chrome.storage.local.get({ enabled: true }, ({ enabled }) => {
  toggleEl.checked = Boolean(enabled);
});

toggleEl.addEventListener("change", () => {
  chrome.storage.local.set({ enabled: toggleEl.checked });
});

refresh();
