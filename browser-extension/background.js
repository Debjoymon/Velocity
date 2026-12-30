const BRIDGE = "http://127.0.0.1:17420";
const MENU_DL_LINK = "velocity-download-link";
const MENU_DL_ALL = "velocity-download-all";
const MAX_MEDIA_PER_TAB = 25;

const DEFAULT_CONFIG = {
  enabled: true,
  ctx_download: true,
  ctx_download_all: true,
  panel_enabled: true,
  panel_min_kb: 100,
  capture_extensions: [],
  excluded_sites: [],
};

let cachedConfig = { ...DEFAULT_CONFIG };
let lastConfigAt = 0;

// In-memory map mirrored to chrome.storage.session so MV3 service worker restarts stay seamless
const tabMediaMap = new Map();
const tabYtMediaMap = new Map();
const recentlyCaptured = new Map();
const capturedDownloadIds = new Set();
const inFlightDownloadIds = new Set();
const inFlightUrls = new Set();
let lastOfflineAt = 0;

const MEDIA_EXT_RE = /\.(mp4|webm|mkv|m4v|mov|flv|avi|wmv|mp3|m4a|aac|ogg|opus|wav|flac|m3u8|mpd)(\?.*|#.*)?$/i;
const STREAM_EXT_RE = /\.(m3u8|mpd)(\?.*|#.*)?$/i;
const TS_EXT_RE = /\.ts(\?.*|#.*)?$/i;

function safeUrl(u) {
  try {
    return new URL(u);
  } catch {
    return null;
  }
}

function getBaseDomain(host) {
  const parts = (host || "").toLowerCase().split(".").filter(Boolean);
  if (parts.length <= 2) return parts.join(".");
  return parts.slice(-2).join(".");
}

function isHttpUrl(u) {
  return typeof u === "string" && (u.startsWith("http://") || u.startsWith("https://"));
}

async function fetchBridgeConfig(force = false) {
  const now = Date.now();
  if (!force && now - lastConfigAt < 10000) {
    return cachedConfig;
  }
  try {
    const res = await fetch(`${BRIDGE}/config`, { method: "GET" });
    if (res.ok) {
      lastOfflineAt = 0;
      const data = await res.json();
      cachedConfig = { ...DEFAULT_CONFIG, ...data };
      lastConfigAt = now;
      chrome.storage.local.set({
        captureExtensions: cachedConfig.capture_extensions || [],
        excludedSites: cachedConfig.excluded_sites || [],
        bridgePanelEnabled: cachedConfig.panel_enabled !== false,
        bridgePanelMinKb: cachedConfig.panel_min_kb || 100,
      }).catch(() => {});
      return cachedConfig;
    }
  } catch {
    // Bridge offline
  }
  return cachedConfig;
}

async function isBridgeReady() {
  try {
    const res = await fetch(`${BRIDGE}/ping`, { method: "GET" });
    if (!res.ok) return false;
    lastOfflineAt = 0;
    const data = await res.json();
    return Boolean(data && data.enabled);
  } catch {
    lastOfflineAt = Date.now();
    return false;
  }
}

async function getLocalPrefs() {
  return chrome.storage.local.get({ enabled: true, panelEnabled: true });
}

async function getCookieHeader(targetUrl, referrerUrl) {
  const merged = new Map();
  const addCookies = async (url) => {
    if (!isHttpUrl(url)) return;
    try {
      const list = await chrome.cookies.getAll({ url });
      for (const c of list || []) {
        if (c && c.name) {
          merged.set(c.name, c.value || "");
        }
      }
    } catch {
      // Ignore cookie permission/URL edge cases
    }
  };

  await addCookies(targetUrl);

  if (isHttpUrl(referrerUrl)) {
    const u1 = safeUrl(targetUrl);
    const u2 = safeUrl(referrerUrl);
    if (
      merged.size === 0 ||
      (u1 && u2 && getBaseDomain(u1.hostname) === getBaseDomain(u2.hostname))
    ) {
      await addCookies(referrerUrl);
    }
  }

  if (merged.size === 0) return null;
  return Array.from(merged.entries())
    .map(([k, v]) => `${k}=${v}`)
    .join("; ");
}

function isRecentlyCaptured(url) {
  const now = Date.now();
  for (const [k, ts] of recentlyCaptured.entries()) {
    if (now - ts > 6000) recentlyCaptured.delete(k);
  }
  const prev = recentlyCaptured.get(url);
  return typeof prev === "number" && now - prev < 1000;
}

function markCaptured(url) {
  recentlyCaptured.set(url, Date.now());
}

async function sendCapture({
  url,
  filename = null,
  referrer = null,
  skipDedup = false,
  yt_watch_url = null,
  yt_height = null,
  yt_audio_only = false,
  yt_itag = null,
  content_length = null,
}) {
  if (!isHttpUrl(url)) return false;
  if (!skipDedup && (isRecentlyCaptured(url) || inFlightUrls.has(url))) return true;
  if (Date.now() - lastOfflineAt < 2000 && !skipDedup) return false;

  const cookies = await getCookieHeader(url, referrer);
  const userAgent =
    typeof navigator !== "undefined" && navigator.userAgent
      ? navigator.userAgent
      : null;

  inFlightUrls.add(url);
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 800);
  try {
    const resp = await fetch(`${BRIDGE}/capture`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      signal: ctrl.signal,
      body: JSON.stringify({
        url,
        filename: filename || null,
        referrer: referrer || null,
        user_agent: userAgent,
        cookies,
        yt_watch_url: yt_watch_url || null,
        yt_height: typeof yt_height === "number" ? yt_height : null,
        yt_audio_only: Boolean(yt_audio_only),
        yt_itag: typeof yt_itag === "number" ? yt_itag : null,
        content_length: typeof content_length === "number" && content_length > 0 ? content_length : null,
      }),
    });
    if (resp.ok) {
      lastOfflineAt = 0;
      markCaptured(url);
      return true;
    }
    return false;
  } catch {
    lastOfflineAt = Date.now();
    return false;
  } finally {
    inFlightUrls.delete(url);
    clearTimeout(timer);
  }
}

async function sendBatchCapture({ links, referrer = null }) {
  if (!Array.isArray(links) || links.length === 0) return false;
  const cookies = isHttpUrl(referrer) ? await getCookieHeader(referrer, null) : null;
  const userAgent =
    typeof navigator !== "undefined" && navigator.userAgent
      ? navigator.userAgent
      : null;

  try {
    const resp = await fetch(`${BRIDGE}/capture-batch`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        referrer: referrer || null,
        user_agent: userAgent,
        cookies,
        links,
      }),
    });
    return resp.ok;
  } catch {
    return false;
  }
}

function setupContextMenus() {
  try {
    chrome.contextMenus.removeAll(() => {
      chrome.contextMenus.create({
        id: MENU_DL_LINK,
        title: "Download with Velocity",
        contexts: ["link", "image", "video", "audio"],
      });
      chrome.contextMenus.create({
        id: MENU_DL_ALL,
        title: "Download all links with Velocity",
        contexts: ["page", "selection"],
      });
    });
  } catch {
    // Ignore context menu creation race
  }
}

chrome.runtime.onInstalled.addListener(() => {
  setupContextMenus();
  fetchBridgeConfig(true);
});

chrome.runtime.onStartup.addListener(() => {
  setupContextMenus();
  fetchBridgeConfig(true);
});

function extractLinksFromPage() {
  const seen = new Set();
  const out = [];
  const push = (rawUrl, text) => {
    if (!rawUrl || typeof rawUrl !== "string") return;
    let abs = rawUrl.trim();
    try {
      abs = new URL(abs, location.href).href;
    } catch {
      return;
    }
    if (!abs.startsWith("http://") && !abs.startsWith("https://")) return;
    if (seen.has(abs)) return;
    seen.add(abs);
    const cleanText = (text || "").replace(/\s+/g, " ").trim().slice(0, 120);
    out.push({ url: abs, text: cleanText || null });
  };

  const sel = window.getSelection();
  if (sel && !sel.isCollapsed && sel.rangeCount > 0) {
    const range = sel.getRangeAt(0);
    const frag = range.cloneContents();
    frag.querySelectorAll("a[href]").forEach((a) => push(a.getAttribute("href"), a.textContent));
    frag.querySelectorAll("video[src], audio[src], source[src], img[src]").forEach((el) =>
      push(el.getAttribute("src"), el.getAttribute("title") || el.getAttribute("alt") || "")
    );
    if (out.length > 0) return out;
    const textMatch = sel.toString().match(/https?:\/\/[^\s"'<>]+/gi);
    if (textMatch) {
      textMatch.forEach((u) => push(u, null));
      if (out.length > 0) return out;
    }
  }

  document.querySelectorAll("a[href]").forEach((a) => {
    push(a.href || a.getAttribute("href"), a.textContent || a.title);
  });
  document.querySelectorAll("video[src], audio[src], source[src]").forEach((el) => {
    push(el.src || el.getAttribute("src"), el.getAttribute("title") || document.title);
  });

  return out.slice(0, 400);
}

async function captureAllLinksFromTab(tab) {
  if (!tab || !tab.id || !isHttpUrl(tab.url || "")) return false;
  try {
    const results = await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func: extractLinksFromPage,
    });
    const links = results && results[0] && Array.isArray(results[0].result) ? results[0].result : [];
    if (links.length === 0) return false;
    return await sendBatchCapture({ links, referrer: tab.url || null });
  } catch {
    return false;
  }
}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const ready = await isBridgeReady();
  if (!ready) return;

  if (info.menuItemId === MENU_DL_LINK) {
    const targetUrl = info.linkUrl || info.srcUrl;
    if (!isHttpUrl(targetUrl)) return;
    await sendCapture({
      url: targetUrl,
      filename: null,
      referrer: info.pageUrl || (tab && tab.url) || null,
      skipDedup: true,
    });
  } else if (info.menuItemId === MENU_DL_ALL) {
    await captureAllLinksFromTab(tab);
  }
});

// Intercept browser downloads immediately (pause synchronously before async IPC!)
async function handleBrowserDownload(item, isFallback = false) {
  if (!item || typeof item.id !== "number") return;
  if (capturedDownloadIds.has(item.id) || inFlightDownloadIds.has(item.id)) return;
  const targetUrl = item.finalUrl || item.url;
  if (!isHttpUrl(targetUrl)) return;
  const mimeLow = (item.mime || "").toLowerCase();
  if (mimeLow.startsWith("text/html") || mimeLow.startsWith("application/xhtml")) {
    return;
  }

  // Claim synchronously before any await so onCreated + onDeterminingFilename don't race
  inFlightDownloadIds.add(item.id);
  let paused = false;
  try {
    // Pause synchronously BEFORE any await so tiny/fast files don't finish before Velocity catches them
    try {
      chrome.downloads.pause(item.id, () => {
        void chrome.runtime.lastError;
      });
      paused = true;
    } catch {
      // Ignore
    }

    const { enabled } = await getLocalPrefs();
    if (!enabled) {
      if (paused) chrome.downloads.resume(item.id, () => { void chrome.runtime.lastError; });
      return;
    }

    const ok = await sendCapture({
      url: targetUrl,
      filename: item.filename || null,
      referrer: item.referrer || null,
      skipDedup: true,
    });

    if (ok) {
      if (capturedDownloadIds.size > 500) {
        const dropCount = capturedDownloadIds.size - 250;
        let dropped = 0;
        for (const oldId of capturedDownloadIds) {
          capturedDownloadIds.delete(oldId);
          dropped += 1;
          if (dropped >= dropCount) break;
        }
      }
      capturedDownloadIds.add(item.id);
      chrome.downloads.cancel(item.id, () => {
        void chrome.runtime.lastError;
        chrome.downloads.erase({ id: item.id }, () => { void chrome.runtime.lastError; });
      });
    } else if (paused) {
      chrome.downloads.resume(item.id, () => { void chrome.runtime.lastError; });
    }
  } finally {
    inFlightDownloadIds.delete(item.id);
  }
}

chrome.downloads.onCreated.addListener((item) => {
  handleBrowserDownload(item, false);
});

chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
  if (item && !capturedDownloadIds.has(item.id) && isHttpUrl(item.finalUrl || item.url)) {
    handleBrowserDownload(item, true);
  }
  if (typeof suggest === "function") suggest();
});

// ---------- Per-tab Media Sniffer for Floating Video Download Panel ----------
function guessFormat(contentType, url) {
  const ct = (contentType || "").toLowerCase();
  if (ct.includes("mpegurl") || /\.m3u8(\?|$|#)/i.test(url)) return "M3U8";
  if (ct.includes("dash+xml") || /\.mpd(\?|$|#)/i.test(url)) return "MPD";
  if (ct.includes("mp4") || /\.mp4(\?|$|#)/i.test(url)) return "MP4";
  if (ct.includes("webm") || /\.webm(\?|$|#)/i.test(url)) return "WEBM";
  if (ct.includes("matroska") || /\.mkv(\?|$|#)/i.test(url)) return "MKV";
  if (ct.includes("quicktime") || /\.mov(\?|$|#)/i.test(url)) return "MOV";
  if (ct.includes("x-flv") || /\.flv(\?|$|#)/i.test(url)) return "FLV";
  if (ct.includes("mpeg") || /\.mp3(\?|$|#)/i.test(url)) return "MP3";
  if (ct.includes("aac") || /\.aac(\?|$|#)/i.test(url)) return "AAC";
  if (ct.includes("m4a") || /\.m4a(\?|$|#)/i.test(url)) return "M4A";
  if (ct.includes("ogg") || /\.ogg(\?|$|#)/i.test(url)) return "OGG";
  if (ct.includes("wav") || /\.wav(\?|$|#)/i.test(url)) return "WAV";
  if (ct.startsWith("video/")) return "VIDEO";
  if (ct.startsWith("audio/")) return "AUDIO";
  return "MEDIA";
}

function parseFilenameFromDisposition(val) {
  if (!val) return null;
  const utf = val.match(/filename\*\s*=\s*UTF-8''([^;]+)/i);
  if (utf) {
    try {
      return decodeURIComponent(utf[1].trim().replace(/^"|"$/g, ""));
    } catch {
      return utf[1].trim().replace(/^"|"$/g, "");
    }
  }
  const std = val.match(/filename\s*=\s*"?([^";]+)"?/i);
  return std ? std[1].trim() : null;
}

async function getTabMedia(tabId) {
  if (tabMediaMap.has(tabId)) return tabMediaMap.get(tabId);
  try {
    const key = `media_${tabId}`;
    const stored = await chrome.storage.session.get({ [key]: [] });
    const list = Array.isArray(stored[key]) ? stored[key] : [];
    tabMediaMap.set(tabId, list);
    return list;
  } catch {
    return [];
  }
}

async function recordTabMedia(tabId, entry) {
  if (tabId < 0 || !entry || !isHttpUrl(entry.url)) return;
  const list = [...(await getTabMedia(tabId))];
  const existingIdx = list.findIndex((x) => x.url === entry.url);
  if (existingIdx >= 0) {
    list[existingIdx] = {
      ...list[existingIdx],
      ...entry,
      size: entry.size || list[existingIdx].size || 0,
      filename: entry.filename || list[existingIdx].filename || null,
    };
  } else {
    list.unshift(entry);
    if (list.length > MAX_MEDIA_PER_TAB) {
      list.length = MAX_MEDIA_PER_TAB;
    }
  }
  tabMediaMap.set(tabId, list);
  try {
    await chrome.storage.session.set({ [`media_${tabId}`]: list });
  } catch {
    // Ignore session storage errors
  }
  chrome.tabs.sendMessage(tabId, { type: "VELOCITY_MEDIA_UPDATE", media: list }).catch(() => {});
}

async function clearTabMedia(tabId) {
  tabMediaMap.delete(tabId);
  tabYtMediaMap.delete(tabId);
  try {
    await chrome.storage.session.remove([`media_${tabId}`, `yt_${tabId}`]);
  } catch {
    // Ignore
  }
}

chrome.tabs.onRemoved.addListener((tabId) => {
  clearTabMedia(tabId);
});

chrome.tabs.onUpdated.addListener((tabId, changeInfo) => {
  if (changeInfo.url) {
    clearTabMedia(tabId);
  }
});

chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (!details || details.tabId < 0 || !isHttpUrl(details.url)) return;
    if (details.url.startsWith(BRIDGE)) return;
    if (details.statusCode < 200 || details.statusCode >= 300) return;

    const headers = details.responseHeaders || [];
    let contentType = "";
    let contentLength = 0;
    let contentDisp = "";

    for (const h of headers) {
      const name = (h.name || "").toLowerCase();
      if (name === "content-type") contentType = h.value || "";
      else if (name === "content-length") contentLength = parseInt(h.value || "0", 10) || 0;
      else if (name === "content-disposition") contentDisp = h.value || "";
    }

    const ctLower = contentType.toLowerCase();
    const isMediaMime =
      ctLower.startsWith("video/") ||
      ctLower.startsWith("audio/") ||
      ctLower.includes("mpegurl") ||
      ctLower.includes("dash+xml");
    const isMediaExt = MEDIA_EXT_RE.test(details.url);
    if (!isMediaMime && !isMediaExt) return;

    // Skip tiny HLS .ts segments unless they look like a full file
    if (TS_EXT_RE.test(details.url) && contentLength > 0 && contentLength < 2 * 1024 * 1024) {
      return;
    }

    const minBytes = Math.max(0, (cachedConfig.panel_min_kb || 100) * 1024);
    const isStream = STREAM_EXT_RE.test(details.url) || ctLower.includes("mpegurl") || ctLower.includes("dash+xml");
    if (isStream) {
      return;
    }
    if (contentLength > 0 && contentLength < minBytes) {
      return;
    }

    const format = guessFormat(contentType, details.url);
    const filename = parseFilenameFromDisposition(contentDisp);
    recordTabMedia(details.tabId, {
      url: details.url,
      format,
      size: contentLength,
      mime: contentType.split(";")[0].trim(),
      filename,
      referrer: details.initiator || details.documentUrl || null,
      ts: Date.now(),
    });
  },
  { urls: ["http://*/*", "https://*/*"] },
  ["responseHeaders"]
);

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || !msg.type) return false;

  if (msg.type === "VELOCITY_GET_CONFIG") {
    (async () => {
      const cfg = await fetchBridgeConfig(false);
      const prefs = await getLocalPrefs();
      sendResponse({
        ...cfg,
        ext_enabled: Boolean(prefs.enabled),
        local_panel_enabled: Boolean(prefs.panelEnabled),
        show_panel: Boolean(prefs.panelEnabled && cfg.panel_enabled !== false),
      });
    })();
    return true;
  }

  if (msg.type === "VELOCITY_GET_MEDIA") {
    const tabId = typeof msg.tabId === "number" ? msg.tabId : sender.tab && sender.tab.id;
    (async () => {
      const list = typeof tabId === "number" && tabId >= 0 ? await getTabMedia(tabId) : [];
      let yt = typeof tabId === "number" && tabId >= 0 ? (tabYtMediaMap.get(tabId) || null) : null;
      if (!yt && typeof tabId === "number" && tabId >= 0) {
        try {
          const st = await chrome.storage.session.get({ [`yt_${tabId}`]: null });
          yt = st[`yt_${tabId}`] || null;
          if (yt) tabYtMediaMap.set(tabId, yt);
        } catch {
          // ignore
        }
      }
      sendResponse({ media: list, ytMedia: yt });
    })();
    return true;
  }

  if (msg.type === "VELOCITY_SET_YT_MEDIA") {
    const tabId = sender.tab && sender.tab.id;
    if (typeof tabId === "number" && tabId >= 0 && msg.ytMedia) {
      tabYtMediaMap.set(tabId, msg.ytMedia);
      chrome.storage.session.set({ [`yt_${tabId}`]: msg.ytMedia }).catch(() => {});
    }
    sendResponse({ ok: true });
    return false;
  }

  if (msg.type === "VELOCITY_ADD_DOM_MEDIA") {
    const tabId = sender.tab && sender.tab.id;
    if (typeof tabId === "number" && tabId >= 0 && isHttpUrl(msg.url)) {
      const format = guessFormat(msg.mime || "", msg.url);
      recordTabMedia(tabId, {
        url: msg.url,
        format,
        size: 0,
        mime: msg.mime || "",
        filename: msg.filename || null,
        referrer: (sender.tab && sender.tab.url) || msg.referrer || null,
        ts: Date.now(),
      });
    }
    sendResponse({ ok: true });
    return false;
  }

  if (msg.type === "VELOCITY_CAPTURE_LINK") {
    (async () => {
      const { enabled } = await getLocalPrefs();
      if (!enabled) {
        sendResponse({ ok: false, disabled: true });
        return;
      }
      const ok = await sendCapture({
        url: msg.url,
        filename: msg.filename || null,
        referrer: msg.referrer || (sender.tab && sender.tab.url) || null,
      });
      sendResponse({ ok });
    })();
    return true;
  }

  if (msg.type === "VELOCITY_DOWNLOAD_MEDIA") {
    (async () => {
      const ok = await sendCapture({
        url: msg.url,
        filename: msg.filename || null,
        referrer: msg.referrer || (sender.tab && sender.tab.url) || null,
        skipDedup: Boolean(msg.yt_watch_url),
        yt_watch_url: msg.yt_watch_url || null,
        yt_height: typeof msg.yt_height === "number" ? msg.yt_height : null,
        yt_audio_only: Boolean(msg.yt_audio_only),
        yt_itag: typeof msg.yt_itag === "number" ? msg.yt_itag : null,
        content_length: typeof msg.content_length === "number" ? msg.content_length : null,
      });
      sendResponse({ ok });
    })();
    return true;
  }

  if (msg.type === "VELOCITY_CAPTURE_ALL_LINKS") {
    (async () => {
      let tab = sender.tab;
      if (!tab && typeof msg.tabId === "number") {
        try {
          tab = await chrome.tabs.get(msg.tabId);
        } catch {
          tab = null;
        }
      }
      const ok = await captureAllLinksFromTab(tab);
      sendResponse({ ok });
    })();
    return true;
  }

  return false;
});
