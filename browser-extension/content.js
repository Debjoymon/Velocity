(() => {
  if (window.__velocityPanelLoaded) return;
  window.__velocityPanelLoaded = true;

  let panelEnabled = true;
  let mediaList = [];
  let ytMedia = null; // { videoId, watchUrl, title, formats: [...] }
  let activeVideo = null;
  let dismissedVideos = new WeakSet();
  let menuOpen = false;
  let hideTimer = null;
  let rafPending = false;

  const isYouTube = /(^|\.)youtube\.com$/i.test(location.hostname);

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
      .slice(0, 90) || "video";
    const safeExt = (ext || "mp4").toLowerCase().replace(/[^a-z0-9]/g, "");
    if (!safeExt || clean.toLowerCase().endsWith(`.${safeExt}`)) return clean;
    return `${clean}.${safeExt}`;
  }

  function currentYtVideoId() {
    if (!isYouTube) return null;
    try {
      const u = new URL(location.href);
      if (u.pathname === "/watch") return u.searchParams.get("v");
      const mShort = u.pathname.match(/^\/shorts\/([A-Za-z0-9_-]{6,})/);
      if (mShort) return mShort[1];
    } catch {
      // ignore
    }
    return null;
  }

  // Exact IDM 6.43-inspired floating "Download this video" bar inside isolated Shadow DOM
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
        align-items: stretch;
        height: 25px;
        background: linear-gradient(180deg, #fafdff 0%, #dce9f9 55%, #c7dcf5 100%);
        border: 1px solid #6b95c4;
        border-radius: 3px 3px 0 0;
        box-shadow: 0 2px 5px rgba(0, 0, 0, 0.28);
        color: #0f2e56;
        cursor: pointer;
        white-space: nowrap;
        overflow: hidden;
      }
      .bar.inside {
        border-radius: 3px;
      }
      .bar:hover {
        background: linear-gradient(180deg, #ffffff 0%, #e5f1fd 55%, #d1e4fa 100%);
        border-color: #3f75b5;
      }
      .main-btn {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 0 8px 0 6px;
        font-weight: 600;
        font-size: 11.5px;
        color: #0f2e56;
      }
      .main-btn:hover {
        background: rgba(255, 255, 255, 0.45);
      }
      .sep {
        width: 1px;
        background: #9bb8d9;
        margin: 3px 0;
      }
      .icon-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 20px;
        color: #1e426e;
        font-size: 11px;
        line-height: 1;
      }
      .icon-btn:hover {
        background: rgba(58, 122, 194, 0.2);
      }
      .close-btn {
        font-size: 13px;
        color: #334e6e;
      }
      .close-btn:hover {
        background: #d9534f;
        color: #fff;
      }
      .menu {
        display: none;
        margin-top: 0;
        min-width: 268px;
        max-width: 360px;
        max-height: 330px;
        overflow-y: auto;
        background: #ffffff;
        border: 1px solid #7f9db9;
        box-shadow: 0 5px 14px rgba(0, 0, 0, 0.32);
        font-size: 12px;
      }
      .menu.open { display: block; }
      .menu-hdr {
        padding: 5px 10px;
        background: linear-gradient(180deg, #f3f7fc 0%, #e4edf8 100%);
        border-bottom: 1px solid #c5d6ea;
        font-weight: 600;
        font-size: 11.5px;
        color: #1b3b63;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .menu-item {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 5px 10px;
        cursor: pointer;
        color: #152232;
        border-bottom: 1px solid #f0f3f7;
      }
      .menu-item:last-of-type { border-bottom: none; }
      .menu-item:hover {
        background: #d9ecff;
      }
      .menu-left {
        display: inline-flex;
        align-items: center;
        gap: 7px;
        overflow: hidden;
      }
      .fmt-ext {
        font-weight: 700;
        font-size: 11px;
        color: #1d5799;
        min-width: 34px;
      }
      .fmt-res {
        font-weight: 600;
        color: #112233;
      }
      .badge {
        display: inline-block;
        padding: 0 4px;
        border-radius: 2px;
        background: #2f71b8;
        color: #fff;
        font-size: 9.5px;
        font-weight: 700;
        line-height: 15px;
      }
      .badge.k4 { background: #c62828; }
      .badge.audio { background: #2e7d32; }
      .menu-size {
        font-size: 11.5px;
        color: #3a4f66;
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }
      .menu-ftr {
        display: flex;
        justify-content: flex-end;
        gap: 12px;
        padding: 4px 10px;
        background: #f5f7fa;
        border-top: 1px solid #d4dde7;
        font-size: 11px;
        color: #33557a;
      }
      .menu-ftr span { cursor: pointer; }
      .menu-ftr span:hover { text-decoration: underline; }
      .toast {
        display: none;
        margin-top: 3px;
        padding: 4px 9px;
        border-radius: 3px;
        background: #107c10;
        color: #fff;
        font-size: 11px;
        font-weight: 600;
        box-shadow: 0 2px 6px rgba(0,0,0,0.28);
      }
      .toast.err { background: #b03030; }
      .toast.show { display: block; }
    </style>
    <div class="wrap" id="wrap">
      <div class="bar" id="bar">
        <span class="main-btn" id="dlBtn" title="Download this video with Velocity">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none">
            <circle cx="10" cy="11" r="8" fill="#3a9bdc" stroke="#14568a" stroke-width="1.5"/>
            <path d="M5 10.5c2-1 4 .8 6 0s3-1.2 4 0" stroke="#68d16e" stroke-width="2" stroke-linecap="round"/>
            <path d="M7 13h7v-3l6 4.5-6 4.5v-3H7v-3z" fill="#49d13d" stroke="#145e1c" stroke-width="1.2" stroke-linejoin="round"/>
          </svg>
          <span id="btnLabel">Download this video</span>
        </span>
        <span class="sep" id="arrowSep"></span>
        <span class="icon-btn" id="arrowBtn" title="Select resolution / format">&#9662;</span>
        <span class="sep"></span>
        <span class="icon-btn close-btn" id="closeBtn" title="Hide panel for this video">&times;</span>
      </div>
      <div class="menu" id="menu"></div>
      <div class="toast" id="toast"></div>
    </div>
  `;

  document.documentElement.appendChild(host);

  const wrap = shadow.getElementById("wrap");
  const bar = shadow.getElementById("bar");
  const dlBtn = shadow.getElementById("dlBtn");
  const btnLabel = shadow.getElementById("btnLabel");
  const arrowSep = shadow.getElementById("arrowSep");
  const arrowBtn = shadow.getElementById("arrowBtn");
  const closeBtn = shadow.getElementById("closeBtn");
  const menu = shadow.getElementById("menu");
  const toast = shadow.getElementById("toast");

  function showToast(text, isErr = false) {
    toast.textContent = text;
    toast.className = `toast show${isErr ? " err" : ""}`;
    setTimeout(() => {
      toast.className = "toast";
    }, 2400);
  }

  function effectiveMediaForVideo(video) {
    const vid = currentYtVideoId();
    if (vid && ytMedia && ytMedia.videoId === vid && Array.isArray(ytMedia.formats) && ytMedia.formats.length > 0) {
      return {
        isYouTubeList: true,
        title: ytMedia.title || document.title.replace(/\s*-\s*YouTube$/i, "").trim(),
        items: ytMedia.formats.map((f) => ({
          url: f.directUrl || ytMedia.watchUrl,
          format: (f.ext || "MP4").toUpperCase(),
          label: f.label || (f.height ? `${f.height}p` : "Audio"),
          badge: f.badge || "",
          size: f.size || 0,
          ext: f.ext || "mp4",
          filename: f.audioOnly
            ? sanitizeTitle(`${ytMedia.title || "audio"} [Audio]`, f.ext || "m4a")
            : sanitizeTitle(`${ytMedia.title || "video"} [${f.label || `${f.height}p`}]`, f.ext || "mp4"),
          referrer: ytMedia.watchUrl,
          yt_watch_url: ytMedia.watchUrl,
          yt_height: f.audioOnly ? null : (f.height || null),
          yt_audio_only: Boolean(f.audioOnly),
          yt_itag: f.itag || null,
          content_length: f.size || null,
        })),
      };
    }

    const items = [...mediaList];
    const direct = (video && (video.currentSrc || video.src)) || "";
    if (direct && (direct.startsWith("http://") || direct.startsWith("https://"))) {
      if (!items.some((x) => x.url === direct)) {
        items.unshift({
          url: direct,
          format: direct.includes(".webm") ? "WEBM" : direct.includes(".m3u8") ? "M3U8" : "MP4",
          label: direct.includes(".m3u8") ? "Stream" : "Video",
          badge: "",
          size: 0,
          ext: direct.includes(".webm") ? "webm" : "mp4",
          filename: null,
          referrer: location.href,
        });
      }
    }
    return {
      isYouTubeList: false,
      title: document.title.trim().slice(0, 60),
      items,
    };
  }

  function triggerDownload(item) {
    if (!item || !item.url) return;
    const ext = (item.ext || item.format || "mp4").toLowerCase();
    const filename =
      item.filename ||
      sanitizeTitle(document.title, ext === "video" || ext === "media" ? "mp4" : ext);
    chrome.runtime.sendMessage(
      {
        type: "VELOCITY_DOWNLOAD_MEDIA",
        url: item.url,
        filename,
        referrer: item.referrer || location.href,
        yt_watch_url: item.yt_watch_url || null,
        yt_height: item.yt_height || null,
        yt_audio_only: Boolean(item.yt_audio_only),
        yt_itag: item.yt_itag || null,
        content_length: item.content_length || item.size || null,
      },
      (resp) => {
        if (resp && resp.ok) {
          showToast("Sent to Velocity!");
        } else {
          showToast("Open Velocity first!", true);
        }
      }
    );
    menuOpen = false;
    menu.classList.remove("open");
  }

  function videoMiniIcon(isAudio) {
    if (isAudio) {
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none"><path d="M6 12.2a1.8 1.8 0 1 1-1.2-1.7V4.2L12.5 2.5v7.8a1.8 1.8 0 1 1-1.2-1.7V4.7L6 5.9v6.3z" fill="#2e7d32"/></svg>`;
    }
    return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none"><rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="#e8f1fb" stroke="#2f71b8" stroke-width="1.2"/><path d="M6.5 5.4l4.2 2.6-4.2 2.6V5.4z" fill="#2f71b8"/></svg>`;
  }

  function renderMenu(model) {
    menu.innerHTML = "";
    if (model.title) {
      const hdr = document.createElement("div");
      hdr.className = "menu-hdr";
      hdr.textContent = model.title;
      hdr.title = model.title;
      menu.appendChild(hdr);
    }

    model.items.forEach((item) => {
      const row = document.createElement("div");
      row.className = "menu-item";

      const left = document.createElement("div");
      left.className = "menu-left";
      left.innerHTML = videoMiniIcon(Boolean(item.yt_audio_only));

      const extEl = document.createElement("span");
      extEl.className = "fmt-ext";
      extEl.textContent = item.format || "MP4";
      left.appendChild(extEl);

      const resEl = document.createElement("span");
      resEl.className = "fmt-res";
      resEl.textContent = item.label || (item.filename ? item.filename.slice(0, 24) : "Video");
      left.appendChild(resEl);

      if (item.badge) {
        const badge = document.createElement("span");
        const bLow = item.badge.toLowerCase();
        badge.className = `badge${bLow.startsWith("4k") || bLow.startsWith("2k") ? " k4" : item.yt_audio_only ? " audio" : ""}`;
        badge.textContent = item.badge;
        left.appendChild(badge);
      }

      const szEl = document.createElement("span");
      szEl.className = "menu-size";
      const sz = formatSize(item.size);
      szEl.textContent = sz || (item.yt_watch_url ? "Auto" : "Stream");

      row.appendChild(left);
      row.appendChild(szEl);
      row.addEventListener("click", (e) => {
        e.stopPropagation();
        triggerDownload(item);
      });
      menu.appendChild(row);
    });

    const ftr = document.createElement("div");
    ftr.className = "menu-ftr";
    const closeLnk = document.createElement("span");
    closeLnk.textContent = "Close menu";
    closeLnk.addEventListener("click", (e) => {
      e.stopPropagation();
      menuOpen = false;
      menu.classList.remove("open");
    });
    ftr.appendChild(closeLnk);
    menu.appendChild(ftr);
  }

  function positionPanel() {
    rafPending = false;
    if (!panelEnabled || !activeVideo || dismissedVideos.has(activeVideo) || !activeVideo.isConnected) {
      wrap.style.display = "none";
      return;
    }
    const model = effectiveMediaForVideo(activeVideo);
    if (model.items.length === 0) {
      wrap.style.display = "none";
      return;
    }
    const rect = activeVideo.getBoundingClientRect();
    if (rect.width < 200 || rect.height < 120 || rect.bottom < 20 || rect.top > window.innerHeight - 20) {
      wrap.style.display = "none";
      return;
    }

    const showArrow = model.items.length > 1 || model.isYouTubeList;
    arrowBtn.style.display = showArrow ? "inline-flex" : "none";
    arrowSep.style.display = showArrow ? "block" : "none";

    if (model.isYouTubeList) {
      btnLabel.textContent = "Download this video";
    } else if (model.items.length === 1) {
      const sz = formatSize(model.items[0].size);
      btnLabel.textContent = sz ? `Download this video (${sz})` : "Download this video";
    } else {
      btnLabel.textContent = `Download this video (${model.items.length})`;
    }

    if (menuOpen) renderMenu(model);

    // IDM-exact placement: flush just above top-right edge of video player (or inside if top edge < 30px)
    const placeAbove = rect.top >= 32;
    const top = placeAbove ? rect.top - 25 : Math.max(6, rect.top + 8);
    const right = Math.max(6, window.innerWidth - rect.right);
    bar.className = placeAbove ? "bar" : "bar inside";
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

  function toggleMenu() {
    const model = effectiveMediaForVideo(activeVideo);
    if (model.items.length === 0) return;
    menuOpen = !menuOpen;
    if (menuOpen) renderMenu(model);
    menu.classList.toggle("open", menuOpen);
  }

  dlBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    const model = effectiveMediaForVideo(activeVideo);
    if (model.items.length === 0) return;
    if (model.isYouTubeList || model.items.length > 1) {
      toggleMenu();
    } else {
      triggerDownload(model.items[0]);
    }
  });

  arrowBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    toggleMenu();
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
      if (!menuOpen && !isYouTube) wrap.style.display = "none";
    }, 1000);
  });

  document.addEventListener("click", () => {
    if (menuOpen) {
      menuOpen = false;
      menu.classList.remove("open");
    }
  });

  function registerVideoSrc(video) {
    if (!video || isYouTube) return;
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
    if (activeVideo) {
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

  // Receive YouTube multi-resolution metadata from MAIN-world yt_probe.js
  window.addEventListener("message", (e) => {
    if (e.data && e.data.source === "velocity-yt-probe" && e.data.type === "YT_MEDIA" && e.data.payload) {
      ytMedia = e.data.payload;
      chrome.runtime.sendMessage({
        type: "VELOCITY_SET_YT_MEDIA",
        ytMedia,
      });
      scanVideos();
      schedulePosition();
    }
  });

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
      if (resp && resp.ytMedia) {
        ytMedia = resp.ytMedia;
      }
      scanVideos();
      schedulePosition();
    });
    if (isYouTube) {
      window.postMessage({ source: "velocity-content", type: "REQUEST_YT_MEDIA" }, "*");
    }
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
