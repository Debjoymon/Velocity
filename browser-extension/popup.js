const BRIDGE = "http://127.0.0.1:17420";
const statusEl = document.getElementById("status");
const toggleEl = document.getElementById("toggle");
const panelToggleEl = document.getElementById("panelToggle");
const allLinksBtn = document.getElementById("allLinksBtn");
const mediaListEl = document.getElementById("mediaList");

let activeTab = null;

function formatSize(bytes) {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

async function refreshStatus() {
  try {
    const res = await fetch(`${BRIDGE}/ping`);
    if (res.ok) {
      const data = await res.json();
      if (data && data.enabled) {
        statusEl.textContent = "Connected (127.0.0.1:17420)";
        statusEl.className = "ok";
        return;
      }
    }
    statusEl.textContent = "Integration disabled";
    statusEl.className = "off";
  } catch {
    statusEl.textContent = "Velocity not running";
    statusEl.className = "off";
  }
}

function renderMedia(items) {
  if (!Array.isArray(items) || items.length === 0) {
    mediaListEl.className = "media-empty";
    mediaListEl.textContent = "No media detected on this tab yet.";
    return;
  }
  mediaListEl.className = "";
  mediaListEl.innerHTML = "";
  items.slice(0, 8).forEach((item) => {
    const row = document.createElement("div");
    row.className = "media-item";
    const info = document.createElement("div");
    info.className = "media-info";
    const sz = formatSize(item.size);
    const label = [item.format || "MEDIA", sz, item.filename || ""].filter(Boolean).join(" • ");
    info.textContent = label || item.url;
    info.title = item.url;

    const btn = document.createElement("button");
    btn.className = "dl-mini";
    btn.textContent = "Download";
    btn.addEventListener("click", () => {
      btn.textContent = "Sent";
      btn.disabled = true;
      chrome.runtime.sendMessage({
        type: "VELOCITY_DOWNLOAD_MEDIA",
        url: item.url,
        filename: item.filename || null,
        referrer: item.referrer || (activeTab && activeTab.url) || null,
      });
    });

    row.appendChild(info);
    row.appendChild(btn);
    mediaListEl.appendChild(row);
  });
}

chrome.storage.local.get({ enabled: true, panelEnabled: true }, ({ enabled, panelEnabled }) => {
  toggleEl.checked = Boolean(enabled);
  panelToggleEl.checked = Boolean(panelEnabled);
});

toggleEl.addEventListener("change", () => {
  chrome.storage.local.set({ enabled: toggleEl.checked });
});

panelToggleEl.addEventListener("change", () => {
  chrome.storage.local.set({ panelEnabled: panelToggleEl.checked });
});

allLinksBtn.addEventListener("click", () => {
  if (!activeTab) return;
  allLinksBtn.textContent = "Sending links...";
  chrome.runtime.sendMessage(
    { type: "VELOCITY_CAPTURE_ALL_LINKS", tabId: activeTab.id },
    (resp) => {
      allLinksBtn.textContent = resp && resp.ok ? "Sent to Velocity!" : "No links / offline";
      setTimeout(() => {
        allLinksBtn.textContent = "Download all links on page";
      }, 1800);
    }
  );
});

chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
  activeTab = tabs && tabs[0] ? tabs[0] : null;
  if (activeTab && typeof activeTab.id === "number") {
    chrome.runtime.sendMessage({ type: "VELOCITY_GET_MEDIA", tabId: activeTab.id }, (resp) => {
      renderMedia(resp && resp.media ? resp.media : []);
    });
  }
});

refreshStatus();
