(() => {
  if (window.__velocityPanelLoaded) return;
  window.__velocityPanelLoaded = true;

  let panelEnabled = true;
  let mediaList = [];
  let activeVideo = null;
  let dismissedVideos = new WeakSet();
  let menuOpen = false;
  let hideTimer = null;
  let rafPending = false;

  function formatSize(bytes) {
    if (!bytes || bytes <= 0) return "";
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function sanitizeTitle(title, ext) {
    const clean = (title || "video")
      .replace(/[\\/:*?"<>|]+/g, "_")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 80) || "video";
    const safeExt = (ext || "mp4").toLowerCase().replace(/[^a-z0-9]/g, "");
    if (!safeExt || clean.toLowerCase().endsWith(`.${safeExt}`)) return clean;
    return `${clean}.${safeExt}`;
  }

  // Isolated Shadow DOM container matching IDM's floating "Download this video" bar
  const host = document.createElement("div");
  host.id = "velocity-dl-panel-host";
  const shadow = host.attachShadow({ mode: "closed" });

  shadow.innerHTML = `
    <style>
      :host { all: initial; }
      .wrap {
        position: fixed;
        display: none;
        flex-direction: column;
        align-items: flex-end;
        font-family: "Segoe UI", Tahoma, Arial, sans-serif;
        font-size: 12px;
        pointer-events: auto;
        user-select: none;
        z-index: 2147483647;
      }
      .bar {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 26px;
        padding: 0 4px 0 6px;
        background: linear-gradient(180deg, #ffffff 0%, #e7f0fb 100%);
        border: 1px solid #6b95c4;
        border-radius: 3px;
        box-shadow: 0 2px 6px rgba(0, 0, 0, 0.28);
        color: #152b47;
        cursor: pointer;
        white-space: nowrap;
      }
      .bar:hover {
        background: linear-gradient(180deg, #f4f9ff 0%, #d4e5f8 100%);
        border-color: #3d75b5;
      }
      .main-btn {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        font-weight: 600;
        padding-right: 2px;
      }
      .pill {
        background: #2f71b8;
        color: #fff;
        font-size: 10px;
        font-weight: 600;
        padding: 1px 5px;
        border-radius: 2px;
      }
      .icon-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 18px;
        height: 20px;
        border-radius: 2px;
        color: #2c4a6e;
        font-size: 12px;
        line-height: 1;
      }
      .icon-btn:hover {
        background: rgba(47, 113, 184, 0.16);
      }
      .close-btn:hover {
        background: #d9534f;
        color: #fff;
      }
      .menu {
        display: none;
        margin-top: 2px;
        min-width: 220px;
        max-width: 340px;
        max-height: 220px;
        overflow-y: auto;
        background: #fff;
        border: 1px solid #6b95c4;
        border-radius: 3px;
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.3);
        padding: 3px 0;
      }
      .menu.open { display: block; }
      .menu-item {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 6px 10px;
        cursor: pointer;
        color: #1c2836;
      }
      .menu-item:hover {
        background: #e5f1fb;
      }
      .menu-fmt {
        font-weight: 600;
        color: #1f5ca6;
      }
      .menu-meta {
        font-size: 11px;
        color: #556677;
      }
      .toast {
        display: none;
        margin-top: 3px;
        padding: 3px 8px;
        border-radius: 3px;
        background: #107c10;
        color: #fff;
        font-size: 11px;
        font-weight: 600;
        box-shadow: 0 2px 6px rgba(0,0,0,0.25);
      }
      .toast.err { background: #b03030; }
      .toast.show { display: block; }
    </style>
    <div class="wrap" id="wrap">
      <div class="bar" id="bar">
        <span class="main-btn" id="dlBtn" title="Download this video with Velocity">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none">
            <circle cx="10" cy="11" r="8" fill="#3a9bdc" stroke="#14568a" stroke-width="1.5"/>
            <path d="M7 13h7v-3l6 4.5-6 4.5v-3H7v-3z" fill="#49d13d" stroke="#145e1c" stroke-width="1.2" stroke-linejoin="round"/>
          </svg>
          <span>Download this video</span>
          <span class="pill" id="pill">VIDEO</span>
        </span>
        <span class="icon-btn" id="arrowBtn" title="Choose quality / format" style="display:none;">&#9662;</span>
        <span class="icon-btn close-btn" id="closeBtn" title="Hide panel for this video">&times;</span>
      </div>
      <div class="menu" id="menu"></div>
      <div class="toast" id="toast"></div>
    </div>
  `;

  document.documentElement.appendChild(host);

  const wrap = shadow.getElementById("wrap");
  const dlBtn = shadow.getElementById("dlBtn");
  const pill = shadow.getElementById("pill");
  const arrowBtn = shadow.getElementById("arrowBtn");
  const closeBtn = shadow.getElementById("closeBtn");
  const menu = shadow.getElementById("menu");
  const toast = shadow.getElementById("toast");

  function showToast(text, isErr = false) {
    toast.textContent = text;
    toast.className = `toast show${isErr ? " err" : ""}`;
    setTimeout(() => {
      toast.className = "toast";
    }, 2200);
  }

  function effectiveMediaForVideo(video) {
    const items = [...mediaList];
    const direct = (video && (video.currentSrc || video.src)) || "";
    if (direct && (direct.startsWith("http://") || direct.startsWith("https://"))) {
      if (!items.some((x) => x.url === direct)) {
        items.unshift({
          url: direct,
          format: direct.includes(".webm") ? "WEBM" : direct.includes(".m3u8") ? "M3U8" : "MP4",
          size: 0,
          filename: null,
          referrer: location.href,
        });
      }
    }
    return items;
  }

  function triggerDownload(item) {
    if (!item || !item.url) return;
    const ext = (item.format || "mp4").toLowerCase();
    const filename = item.filename || sanitizeTitle(document.title, ext === "video" || ext === "media" ? "mp4" : ext);
    chrome.runtime.sendMessage(
      {
        type: "VELOCITY_DOWNLOAD_MEDIA",
        url: item.url,
        filename,
        referrer: item.referrer || location.href,
      },
      (resp) => {
        if (resp && resp.ok) {
          showToast("Sent to Velocity!");
        } else {
          showToast("Start Velocity first", true);
        }
      }
    );
    menuOpen = false;
    menu.classList.remove("open");
  }

  function renderMenu(items) {
    menu.innerHTML = "";
    items.forEach((item) => {
      const row = document.createElement("div");
      row.className = "menu-item";
      const fmt = document.createElement("span");
      fmt.className = "menu-fmt";
      fmt.textContent = item.format || "VIDEO";
      const meta = document.createElement("span");
      meta.className = "menu-meta";
      const sz = formatSize(item.size);
      const shortName = item.filename ? item.filename.slice(0, 26) : "";
      meta.textContent = [sz, shortName].filter(Boolean).join(" • ") || "Stream";
      row.appendChild(fmt);
      row.appendChild(meta);
      row.addEventListener("click", (e) => {
        e.stopPropagation();
        triggerDownload(item);
      });
      menu.appendChild(row);
    });
  }

  function positionPanel() {
    rafPending = false;
    if (!panelEnabled || !activeVideo || dismissedVideos.has(activeVideo) || !activeVideo.isConnected) {
      wrap.style.display = "none";
      return;
    }
    const items = effectiveMediaForVideo(activeVideo);
    if (items.length === 0) {
      wrap.style.display = "none";
      return;
    }
    const rect = activeVideo.getBoundingClientRect();
    if (rect.width < 200 || rect.height < 120 || rect.bottom < 20 || rect.top > window.innerHeight - 20) {
      wrap.style.display = "none";
      return;
    }

    const primary = items[0];
    const sz = formatSize(primary.size);
    pill.textContent = sz ? `${primary.format || "VIDEO"} • ${sz}` : primary.format || "VIDEO";
    arrowBtn.style.display = items.length > 1 ? "inline-flex" : "none";
    renderMenu(items);

    const top = Math.max(6, Math.min(window.innerHeight - 36, rect.top + 6));
    const right = Math.max(6, window.innerWidth - rect.right + 6);
    wrap.style.top = `${top}px`;
    wrap.style.right = `${right}px`;
    wrap.style.left = "auto";
    wrap.style.display = "flex";
  }

  function schedulePosition() {
    if (!rafPending) {
      rafPending = true;
      requestAnimationFrame(positionPanel);
    }
  }

  dlBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    const items = effectiveMediaForVideo(activeVideo);
    if (items.length === 0) return;
    if (items.length === 1) {
      triggerDownload(items[0]);
    } else {
      menuOpen = !menuOpen;
      menu.classList.toggle("open", menuOpen);
    }
  });

  arrowBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    menuOpen = !menuOpen;
    menu.classList.toggle("open", menuOpen);
  });

  closeBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    if (activeVideo) dismissedVideos.add(activeVideo);
    menuOpen = false;
    menu.classList.remove("open");
    wrap.style.display = "none";
  });

  wrap.addEventListener("pointerenter", () => {
    if (hideTimer) clearTimeout(hideTimer);
  });

  wrap.addEventListener("pointerleave", () => {
    if (menuOpen) return;
    hideTimer = setTimeout(() => {
      if (!menuOpen) wrap.style.display = "none";
    }, 900);
  });

  function registerVideoSrc(video) {
    if (!video) return;
    const candidates = new Set();
    if (video.currentSrc) candidates.add(video.currentSrc);
    if (video.src) candidates.add(video.src);
    video.querySelectorAll("source[src]").forEach((s) => {
      if (s.src) candidates.add(s.src);
    });
    candidates.forEach((u) => {
      if (u.startsWith("http://") || u.startsWith("https://")) {
        chrome.runtime.sendMessage({
          type: "VELOCITY_ADD_DOM_MEDIA",
          url: u,
          referrer: location.href,
        });
      }
    });
  }

  function findBestVideoAtPoint(x, y) {
    const videos = Array.from(document.querySelectorAll("video"));
    for (const v of videos) {
      if (dismissedVideos.has(v)) continue;
      const r = v.getBoundingClientRect();
      if (r.width >= 200 && r.height >= 120 && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
        return v;
      }
    }
    return null;
  }

  function scanVideos() {
    const videos = Array.from(document.querySelectorAll("video"));
    videos.forEach((v) => {
      if (v.dataset.velBound) return;
      v.dataset.velBound = "1";
      registerVideoSrc(v);
      v.addEventListener("loadedmetadata", () => {
        registerVideoSrc(v);
        if (!activeVideo) activeVideo = v;
        schedulePosition();
      });
      v.addEventListener("play", () => {
        activeVideo = v;
        registerVideoSrc(v);
        schedulePosition();
      });
    });

    if (!activeVideo || !activeVideo.isConnected) {
      activeVideo = videos.find((v) => {
        const r = v.getBoundingClientRect();
        return !dismissedVideos.has(v) && r.width >= 200 && r.height >= 120;
      }) || null;
    }
    if (activeVideo && mediaList.length > 0) {
      schedulePosition();
    }
  }

  document.addEventListener("mousemove", (e) => {
    const v = findBestVideoAtPoint(e.clientX, e.clientY);
    if (v) {
      if (hideTimer) clearTimeout(hideTimer);
      activeVideo = v;
      registerVideoSrc(v);
      schedulePosition();
    }
  }, { passive: true });

  window.addEventListener("scroll", schedulePosition, { passive: true });
  window.addEventListener("resize", schedulePosition, { passive: true });

  chrome.runtime.onMessage.addListener((msg) => {
    if (msg && msg.type === "VELOCITY_MEDIA_UPDATE" && Array.isArray(msg.media)) {
      mediaList = msg.media;
      scanVideos();
      schedulePosition();
    }
  });

  function syncState() {
    chrome.runtime.sendMessage({ type: "VELOCITY_GET_CONFIG" }, (cfg) => {
      if (cfg && typeof cfg.show_panel === "boolean") {
        panelEnabled = cfg.show_panel;
      }
      schedulePosition();
    });
    chrome.runtime.sendMessage({ type: "VELOCITY_GET_MEDIA" }, (resp) => {
      if (resp && Array.isArray(resp.media)) {
        mediaList = resp.media;
      }
      scanVideos();
      schedulePosition();
    });
  }

  const mo = new MutationObserver(() => {
    scanVideos();
  });
  mo.observe(document.documentElement, { childList: true, subtree: true });

  // ---------- Layer 1 Direct Link-Click Interceptor ----------
  const DEFAULT_EXTS = [
    "3gp","7z","aac","ace","aif","apk","arj","asf","avi","bin","bz2","doc","docx",
    "exe","flac","gz","gzip","img","iso","lzh","m4a","m4v","mkv","mov","mp3","mp4",
    "mpa","mpe","mpeg","mpg","msi","msu","ogg","ogv","pdf","plj","pps","ppt","pptx",
    "qt","rar","rm","rmvb","sea","sit","sitx","tar","tif","tiff","wav","webm","wma",
    "wmv","xls","xlsx","z","zip",
  ];
  let captureExtSet = new Set(DEFAULT_EXTS);
  let excludedSitePatterns = [];
  let extEnabled = true;
  let bypassNextClick = false;

  function loadInterceptorPrefs() {
    chrome.storage.local.get(
      { enabled: true, captureExtensions: [], excludedSites: [] },
      (res) => {
        extEnabled = Boolean(res.enabled);
        if (Array.isArray(res.captureExtensions) && res.captureExtensions.length > 0) {
          captureExtSet = new Set(
            res.captureExtensions.map((e) => String(e).replace(/[^a-z0-9]/gi, "").toLowerCase()).filter(Boolean)
          );
        }
        if (Array.isArray(res.excludedSites)) {
          excludedSitePatterns = res.excludedSites.map((s) => String(s).trim().toLowerCase()).filter(Boolean);
        }
      }
    );
  }

  function isExcludedHost(host) {
    const h = (host || "").toLowerCase();
    return excludedSitePatterns.some((pat) => {
      if (pat.startsWith("*.")) {
        const suffix = pat.slice(1);
        return h.endsWith(suffix) || h === pat.slice(2);
      }
      return h === pat || h.endsWith(`.${pat}`);
    });
  }

  function looksLikeDownloadLink(anchor) {
    const rawHref = anchor.href || anchor.getAttribute("href") || "";
    if (!rawHref.startsWith("http://") && !rawHref.startsWith("https://")) return false;
    let parsed;
    try {
      parsed = new URL(rawHref);
    } catch {
      return false;
    }
    if (isExcludedHost(parsed.hostname)) return false;
    if (anchor.hasAttribute("download")) return true;
    const path = parsed.pathname.toLowerCase();
    const dot = path.lastIndexOf(".");
    if (dot >= 0 && dot > path.lastIndexOf("/")) {
      const ext = path.slice(dot + 1);
      if (captureExtSet.has(ext)) return true;
    }
    return false;
  }

  document.addEventListener(
    "click",
    (e) => {
      if (bypassNextClick) {
        bypassNextClick = false;
        return;
      }
      if (!extEnabled || e.button !== 0 || e.ctrlKey || e.shiftKey || e.metaKey || e.altKey) {
        return;
      }
      const anchor = e.target && e.target.closest ? e.target.closest("a[href]") : null;
      if (!anchor || !looksLikeDownloadLink(anchor)) return;

      const url = anchor.href;
      const dlName = anchor.getAttribute("download") || null;

      e.preventDefault();
      e.stopPropagation();

      chrome.runtime.sendMessage(
        {
          type: "VELOCITY_CAPTURE_LINK",
          url,
          filename: dlName && dlName.trim() ? dlName.trim() : null,
          referrer: location.href,
        },
        (resp) => {
          if (chrome.runtime.lastError || !resp || !resp.ok) {
            // Velocity offline or disabled: fall back seamlessly to normal browser download
            bypassNextClick = true;
            anchor.click();
          }
        }
      );
    },
    true
  );

  chrome.storage.onChanged.addListener(() => {
    loadInterceptorPrefs();
  });
  loadInterceptorPrefs();

  syncState();
})();
