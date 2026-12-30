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

  let lastSocialSyncKey = "";

  const isYouTube = /(^|\.)youtube\.com$/i.test(location.hostname);
  const socialPlatform = detectSocialPlatform(location.hostname);

  function detectSocialPlatform(hostname) {
    const h = (hostname || "").toLowerCase();
    if (/(^|\.)(facebook\.com|fb\.watch)$/i.test(h)) return "facebook";
    if (/(^|\.)instagram\.com$/i.test(h)) return "instagram";
    if (/(^|\.)tiktok\.com$/i.test(h)) return "tiktok";
    if (/(^|\.)(x\.com|twitter\.com)$/i.test(h)) return "x";
    return null;
  }

  function cleanTextSnippet(txt, maxLen = 90) {
    return (txt || "").replace(/\s+/g, " ").trim().slice(0, maxLen);
  }

  function cleanFacebookUrl(rawUrl) {
    if (!rawUrl) return null;
    try {
      const u = new URL(rawUrl, location.href);
      const h = u.hostname.toLowerCase();
      if (!/(^|\.)(facebook\.com|fb\.watch)$/i.test(h)) return null;
      const p = u.pathname || "";
      if (/(^|\.)fb\.watch$/i.test(h)) {
        if (p.length < 2) return null;
        return `https://fb.watch${p}`;
      }
      const isMatch =
        /^\/reel\/[A-Za-z0-9_-]+/i.test(p) ||
        /^\/reels\/[A-Za-z0-9_-]+/i.test(p) ||
        (/^\/watch\/?$/i.test(p) && u.searchParams.has("v")) ||
        /^\/videos\/\d+/i.test(p) ||
        /^\/[^/]+\/videos\/(?:[^/]+\/)?\d+/i.test(p) ||
        /^\/share\/[rv]\/[A-Za-z0-9_-]+/i.test(p) ||
        /^\/stories\/[^/]+\/[A-Za-z0-9_-]+/i.test(p) ||
        /^\/[^/]+\/posts\/[A-Za-z0-9_-]+/i.test(p) ||
        (/^\/permalink\.php$/i.test(p) && (u.searchParams.has("story_fbid") || u.searchParams.has("id")));
      if (!isMatch) return null;

      const out = new URL(`${u.origin}${p}`);
      for (const k of ["v", "story_fbid", "id"]) {
        const val = u.searchParams.get(k);
        if (val) out.searchParams.set(k, val);
      }
      return out.href;
    } catch {
      return null;
    }
  }

  function cleanInstagramUrl(rawUrl) {
    if (!rawUrl) return null;
    try {
      const u = new URL(rawUrl, location.href);
      if (!/(^|\.)instagram\.com$/i.test(u.hostname)) return null;
      const p = u.pathname || "";
      const m =
        p.match(/^\/(?:reel|reels|p|tv)\/([A-Za-z0-9_-]+)/i) ||
        p.match(/^\/stories\/[^/]+\/[A-Za-z0-9_-]+/i);
      if (!m) return null;
      return `${u.origin}${m[0]}`;
    } catch {
      return null;
    }
  }

  function cleanTikTokUrl(rawUrl) {
    if (!rawUrl) return null;
    try {
      const u = new URL(rawUrl, location.href);
      if (!/(^|\.)tiktok\.com$/i.test(u.hostname)) return null;
      const p = u.pathname || "";
      const m =
        p.match(/^\/@[^/]+\/video\/\d+/i) ||
        p.match(/^\/t\/[A-Za-z0-9_-]+/i);
      if (!m) return null;
      return `${u.origin}${m[0]}`;
    } catch {
      return null;
    }
  }

  function cleanXUrl(rawUrl) {
    if (!rawUrl) return null;
    try {
      const u = new URL(rawUrl, location.href);
      if (!/(^|\.)(x\.com|twitter\.com)$/i.test(u.hostname)) return null;
      const p = u.pathname || "";
      let m = p.match(/^\/([A-Za-z0-9_]+)\/status\/(\d+)/i);
      if (m) return `https://x.com/${m[1]}/status/${m[2]}`;
      m = p.match(/^\/i\/status\/(\d+)/i);
      if (m) return `https://x.com/i/status/${m[1]}`;
      m = p.match(/^\/i\/broadcasts\/([A-Za-z0-9_-]+)/i);
      if (m) return `https://x.com/i/broadcasts/${m[1]}`;
      return null;
    } catch {
      return null;
    }
  }

  function findMatchingLinkIn(container, cleaner, preferTimeLink = false) {
    if (!container || typeof container.querySelectorAll !== "function") return null;
    const links = Array.from(container.querySelectorAll("a[href]"));
    if (preferTimeLink) {
      for (const a of links) {
        if (!a.querySelector("time")) continue;
        const cleaned = cleaner(a.getAttribute("href") || a.href);
        if (cleaned) return cleaned;
      }
    }
    for (const a of links) {
      const cleaned = cleaner(a.getAttribute("href") || a.href);
      if (cleaned) return cleaned;
    }
    return null;
  }

  function resolveSocialUrlAndContainer(video, platform) {
    let cleaner = null;
    let preferredSelector = "";
    let maxLevels = 16;
    let preferTimeLink = false;

    if (platform === "facebook") {
      cleaner = cleanFacebookUrl;
      preferredSelector = '[role="article"], [data-pagelet]';
      maxLevels = 18;
    } else if (platform === "instagram") {
      cleaner = cleanInstagramUrl;
      preferredSelector = "article";
      maxLevels = 16;
    } else if (platform === "tiktok") {
      cleaner = cleanTikTokUrl;
      preferredSelector = 'article, [data-e2e="recommend-list-item-container"], [class*="DivItemContainer"]';
      maxLevels = 16;
    } else if (platform === "x") {
      cleaner = cleanXUrl;
      preferredSelector = 'article[data-testid="tweet"]';
      maxLevels = 16;
      preferTimeLink = true;
    } else {
      return null;
    }

    if (video) {
      let cur = video.parentElement;
      // For X quoted tweets, check quoteTweet ancestor before the outer tweet article
      if (platform === "x") {
        let qCur = cur;
        for (let i = 0; i < maxLevels && qCur; i++) {
          if (qCur.matches && qCur.matches('[data-testid="quoteTweet"]')) {
            const qUrl = findMatchingLinkIn(qCur, cleaner, true);
            if (qUrl) return { url: qUrl, container: qCur };
            break;
          }
          qCur = qCur.parentElement;
        }
      }

      // First pass: preferred semantic containers
      let pCur = cur;
      for (let i = 0; i < maxLevels && pCur; i++) {
        if (pCur.matches && pCur.matches(preferredSelector)) {
          const found = findMatchingLinkIn(pCur, cleaner, preferTimeLink);
          if (found) return { url: found, container: pCur };
        }
        pCur = pCur.parentElement;
      }

      // Second pass: any ancestor within maxLevels
      let aCur = cur;
      for (let i = 0; i < maxLevels && aCur; i++) {
        const found = findMatchingLinkIn(aCur, cleaner, preferTimeLink);
        if (found) return { url: found, container: aCur };
        aCur = aCur.parentElement;
      }
    }

    const fallback = cleaner(location.href);
    if (fallback) return { url: fallback, container: null };
    return null;
  }

  function extractSocialTitle(platform, container) {
    const scope = container || document;
    let raw = "";

    if (platform === "facebook") {
      const msg = scope.querySelector && scope.querySelector('[data-ad-preview="message"]');
      if (msg && msg.textContent) raw = cleanTextSnippet(msg.textContent);
      if (!raw && container) {
        const hdr = container.querySelector("h2, h3, h4, strong");
        if (hdr && hdr.textContent) raw = cleanTextSnippet(hdr.textContent);
      }
      if (!raw) {
        raw = document.title
          .replace(/^\(\d+\)\s*/, "")
          .replace(/\s*\|\s*Facebook\s*$/i, "")
          .replace(/\s*-\s*Facebook\s*$/i, "")
          .trim();
      }
      return cleanTextSnippet(raw) || "Facebook Video";
    }

    if (platform === "instagram") {
      const authorEl = scope.querySelector && scope.querySelector('header a[href^="/"]');
      const author = authorEl ? cleanTextSnippet(authorEl.textContent, 32) : "";
      const captionEl = scope.querySelector && scope.querySelector('h1, span[dir="auto"]');
      const caption = captionEl ? cleanTextSnippet(captionEl.textContent, 60) : "";
      if (author && caption && !caption.toLowerCase().includes(author.toLowerCase())) {
        raw = `${author} - ${caption}`;
      } else {
        raw = caption || author;
      }
      if (!raw) {
        raw = document.title
          .replace(/\s*[•|]\s*Instagram.*$/i, "")
          .replace(/\s+on Instagram:?.*$/i, "")
          .trim();
      }
      return cleanTextSnippet(raw) || "Instagram Video";
    }

    if (platform === "tiktok") {
      const descEl =
        scope.querySelector &&
        (scope.querySelector('[data-e2e="video-desc"]') || scope.querySelector('[data-e2e="browse-video-desc"]'));
      const desc = descEl ? cleanTextSnippet(descEl.textContent, 65) : "";
      const authorEl = scope.querySelector && scope.querySelector('[data-e2e="video-author-uniqueid"]');
      const author = authorEl ? cleanTextSnippet(authorEl.textContent, 30) : "";
      if (author && desc) raw = `${author} - ${desc}`;
      else raw = desc || author;
      if (!raw) {
        raw = document.title.replace(/\s*\|\s*TikTok\s*$/i, "").trim();
      }
      return cleanTextSnippet(raw) || "TikTok Video";
    }

    if (platform === "x") {
      const textEl = scope.querySelector && scope.querySelector('[data-testid="tweetText"]');
      const tweetText = textEl ? cleanTextSnippet(textEl.textContent, 65) : "";
      const userEl = scope.querySelector && scope.querySelector('[data-testid="User-Name"]');
      const user = userEl ? cleanTextSnippet((userEl.textContent || "").split("@")[0], 30) : "";
      if (user && tweetText) raw = `${user} - ${tweetText}`;
      else raw = tweetText || user;
      if (!raw) {
        raw = document.title.replace(/\s*\/\s*(X|Twitter)\s*$/i, "").trim();
      }
      return cleanTextSnippet(raw) || "X Video";
    }

    return cleanTextSnippet(document.title) || "video";
  }

  function buildSocialModel(platform, watchUrl, title) {
    const presets = [
      { label: "Best", badge: "HD", ext: "mp4", height: null, audioOnly: false },
      { label: "1080p", badge: "HD", ext: "mp4", height: 1080, audioOnly: false },
      { label: "720p", badge: "HD", ext: "mp4", height: 720, audioOnly: false },
      { label: "480p", badge: "", ext: "mp4", height: 480, audioOnly: false },
      { label: "Audio", badge: "M4A", ext: "m4a", height: null, audioOnly: true },
    ];
    const items = presets.map((f) => ({
      url: watchUrl,
      format: f.ext.toUpperCase(),
      label: f.label,
      badge: f.badge,
      size: 0,
      ext: f.ext,
      filename: f.audioOnly
        ? sanitizeTitle(`${title} [Audio]`, f.ext)
        : sanitizeTitle(`${title} [${f.label}]`, f.ext),
      referrer: location.href,
      yt_watch_url: watchUrl,
      yt_height: f.audioOnly ? null : f.height,
      yt_audio_only: f.audioOnly,
      yt_itag: null,
      content_length: null,
    }));
    const syncFormats = presets.map((f) => ({
      label: f.label,
      badge: f.badge,
      ext: f.ext,
      height: f.height,
      fps: 30,
      size: 0,
      audioOnly: f.audioOnly,
      itag: null,
      directUrl: null,
    }));
    return {
      isFormatList: true,
      platform,
      watchUrl,
      title,
      items,
      syncPayload: {
        videoId: watchUrl,
        watchUrl,
        title,
        formats: syncFormats,
      },
    };
  }

  function resolveSocialMediaForVideo(video) {
    if (!socialPlatform) return null;
    const resolved = resolveSocialUrlAndContainer(video, socialPlatform);
    if (!resolved || !resolved.url) return null;
    const title = extractSocialTitle(socialPlatform, resolved.container);
    return buildSocialModel(socialPlatform, resolved.url, title);
  }

  function isVideoVisible(v) {
    if (!v || !v.isConnected) return false;
    const r = v.getBoundingClientRect();
    if (r.width < 160 || r.height < 120) return false;
    const cs = window.getComputedStyle(v);
    if (cs.visibility === "hidden" || cs.opacity === "0") return false;
    return true;
  }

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
        isFormatList: true,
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

    if (socialPlatform) {
      const socialModel = resolveSocialMediaForVideo(video);
      if (socialModel) {
        if (socialModel.watchUrl !== lastSocialSyncKey) {
          lastSocialSyncKey = socialModel.watchUrl;
          chrome.runtime.sendMessage({
            type: "VELOCITY_SET_YT_MEDIA",
            ytMedia: socialModel.syncPayload,
          });
        }
        return socialModel;
      }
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
      isFormatList: false,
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
    if (rect.width < 160 || rect.height < 120 || rect.bottom < 20 || rect.top > window.innerHeight - 20) {
      wrap.style.display = "none";
      return;
    }

    const showArrow = model.items.length > 1 || model.isFormatList;
    arrowBtn.style.display = showArrow ? "inline-flex" : "none";
    arrowSep.style.display = showArrow ? "block" : "none";

    if (model.isFormatList) {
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
    if (model.isFormatList || model.items.length > 1) {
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
      if (!menuOpen && !isYouTube && !socialPlatform) wrap.style.display = "none";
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
    if (socialPlatform && resolveSocialMediaForVideo(video)) return;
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
      if (!isVideoVisible(v)) continue;
      const r = v.getBoundingClientRect();
      if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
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
        if (!activeVideo && isVideoVisible(v)) activeVideo = v;
        schedulePosition();
      });
      v.addEventListener("play", () => {
        activeVideo = v;
        registerVideoSrc(v);
        schedulePosition();
      });
    });

    if (!activeVideo || !activeVideo.isConnected) {
      activeVideo = videos.find((v) => !dismissedVideos.has(v) && isVideoVisible(v)) || null;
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
      if (isYouTube && resp && resp.ytMedia) {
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

  // Download capture is handled in background.js via chrome.downloads using real HTTP MIME/Content-Disposition
  // headers so HTML landing pages whose URLs end in .zip/.rar (e.g. datanodes.to) open normally.
  syncState();
})();
