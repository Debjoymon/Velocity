(() => {
  if (window.__velocityYtProbeLoaded) return;
  window.__velocityYtProbeLoaded = true;

  const FALLBACK_FORMATS = [
    { label: "1080p", badge: "HD", ext: "mp4", height: 1080, fps: 30, size: 0, audioOnly: false, itag: null, directUrl: null },
    { label: "720p", badge: "HD", ext: "mp4", height: 720, fps: 30, size: 0, audioOnly: false, itag: null, directUrl: null },
    { label: "480p", badge: "", ext: "mp4", height: 480, fps: 30, size: 0, audioOnly: false, itag: null, directUrl: null },
    { label: "360p", badge: "", ext: "mp4", height: 360, fps: 30, size: 0, audioOnly: false, itag: null, directUrl: null },
    { label: "240p", badge: "", ext: "mp4", height: 240, fps: 30, size: 0, audioOnly: false, itag: null, directUrl: null },
    { label: "Audio", badge: "M4A", ext: "m4a", height: null, fps: 0, size: 0, audioOnly: true, itag: null, directUrl: null },
  ];

  let lastPlayerResp = null;
  let lastEmittedKey = "";

  function getVideoIdFromUrl() {
    try {
      const u = new URL(location.href);
      if (u.pathname === "/watch") return u.searchParams.get("v");
      const mShort = u.pathname.match(/^\/shorts\/([A-Za-z0-9_-]{6,})/);
      if (mShort) return mShort[1];
      const mEmbed = u.pathname.match(/^\/embed\/([A-Za-z0-9_-]{6,})/);
      if (mEmbed) return mEmbed[1];
    } catch {
      // ignore
    }
    return null;
  }

  function qualityBadge(height, fps) {
    if (!height) return "";
    if (height >= 2160) return fps >= 50 ? "4K60" : "4K";
    if (height >= 1440) return fps >= 50 ? "2K60" : "2K";
    if (height >= 1080) return fps >= 50 ? "HD60" : "HD";
    if (height >= 720) return fps >= 50 ? "HD60" : "HD";
    return fps >= 50 ? "60fps" : "";
  }

  function estimateBytes(fmt, durationSecs) {
    const cl = parseInt(fmt && fmt.contentLength, 10);
    if (cl > 0) return cl;
    const br = parseInt(fmt && (fmt.averageBitrate || fmt.bitrate), 10);
    if (br > 0 && durationSecs > 0) {
      return Math.round((br * durationSecs) / 8);
    }
    return 0;
  }

  function extFromMime(mimeType) {
    const m = (mimeType || "").toLowerCase();
    if (m.includes("video/mp4") || m.includes("audio/mp4")) return m.startsWith("audio/") ? "m4a" : "mp4";
    if (m.includes("video/webm") || m.includes("audio/webm")) return "webm";
    if (m.includes("video/3gpp")) return "3gp";
    return m.startsWith("audio/") ? "m4a" : "mp4";
  }

  function getActivePlayerResponse() {
    const urlVid = getVideoIdFromUrl();
    try {
      const mp = document.getElementById("movie_player");
      if (mp && typeof mp.getPlayerResponse === "function") {
        const pr = mp.getPlayerResponse();
        if (pr && pr.videoDetails && (!urlVid || pr.videoDetails.videoId === urlVid)) {
          return pr;
        }
      }
    } catch {
      // ignore
    }
    if (lastPlayerResp && lastPlayerResp.videoDetails && (!urlVid || lastPlayerResp.videoDetails.videoId === urlVid)) {
      return lastPlayerResp;
    }
    try {
      const init = window.ytInitialPlayerResponse;
      if (init && init.videoDetails && (!urlVid || init.videoDetails.videoId === urlVid)) {
        return init;
      }
    } catch {
      // ignore
    }
    return null;
  }

  function buildFormatsFromPlayer(pr) {
    const vidDetails = (pr && pr.videoDetails) || {};
    const durationSecs = parseInt(vidDetails.lengthSeconds || "0", 10) || 0;
    const streaming = (pr && pr.streamingData) || {};
    const combined = Array.isArray(streaming.formats) ? streaming.formats : [];
    const adaptive = Array.isArray(streaming.adaptiveFormats) ? streaming.adaptiveFormats : [];

    // Find best M4A / WebM audio size so adaptive HD sizes reflect final merged file
    let bestM4aAudioSize = 0;
    let bestWebmAudioSize = 0;
    let bestM4aAudio = null;
    let bestWebmAudio = null;

    for (const f of adaptive) {
      const mt = (f.mimeType || "").toLowerCase();
      if (!mt.startsWith("audio/")) continue;
      const sz = estimateBytes(f, durationSecs);
      if (mt.includes("mp4") && (!bestM4aAudio || (f.bitrate || 0) > (bestM4aAudio.bitrate || 0))) {
        bestM4aAudio = f;
        bestM4aAudioSize = sz;
      } else if (mt.includes("webm") && (!bestWebmAudio || (f.bitrate || 0) > (bestWebmAudio.bitrate || 0))) {
        bestWebmAudio = f;
        bestWebmAudioSize = sz;
      }
    }

    const bestByKey = new Map();

    const addVideoFmt = (f, isAdaptive) => {
      const mt = (f.mimeType || "").toLowerCase();
      if (!mt.startsWith("video/")) return;
      const height = parseInt(f.height || "0", 10);
      if (!height || height < 144) return;
      const fps = parseInt(f.fps || "30", 10) || 30;
      const isHighFps = fps >= 50;
      const ext = extFromMime(mt);
      // Prefer MP4 over WebM if same height+fps unless WebM is the only option for high res
      const key = `${height}_${isHighFps ? "60" : "30"}_${ext}`;
      let size = estimateBytes(f, durationSecs);
      if (isAdaptive && size > 0) {
        size += ext === "webm" ? (bestWebmAudioSize || bestM4aAudioSize) : bestM4aAudioSize;
      }
      const bitrate = parseInt(f.averageBitrate || f.bitrate || "0", 10) || 0;
      const existing = bestByKey.get(key);
      if (existing && existing._br >= bitrate) return;

      bestByKey.set(key, {
        label: isHighFps ? `${height}p60` : `${height}p`,
        badge: qualityBadge(height, fps),
        ext,
        height,
        fps,
        size,
        audioOnly: false,
        itag: parseInt(f.itag, 10) || null,
        directUrl: !isAdaptive && typeof f.url === "string" ? f.url : null,
        _br: bitrate,
      });
    };

    combined.forEach((f) => addVideoFmt(f, false));
    adaptive.forEach((f) => addVideoFmt(f, true));

    // Keep MP4 for each height+fps; only keep WebM if no MP4 exists for that height+fps (e.g. 4K VP9/AV1)
    const grouped = new Map();
    for (const item of bestByKey.values()) {
      const hk = `${item.height}_${item.fps >= 50 ? "60" : "30"}`;
      const prev = grouped.get(hk);
      if (!prev) {
        grouped.set(hk, item);
      } else if (prev.ext !== "mp4" && item.ext === "mp4") {
        grouped.set(hk, item);
      }
    }

    const videoFormats = Array.from(grouped.values())
      .sort((a, b) => (b.height - a.height) || (b.fps - a.fps))
      .map(({ _br, ...rest }) => rest);

    if (videoFormats.length === 0) {
      return FALLBACK_FORMATS.map((x) => ({ ...x }));
    }

    if (bestM4aAudio) {
      videoFormats.push({
        label: "Audio",
        badge: "M4A",
        ext: "m4a",
        height: null,
        fps: 0,
        size: bestM4aAudioSize,
        audioOnly: true,
        itag: parseInt(bestM4aAudio.itag, 10) || null,
        directUrl: null,
      });
    } else {
      videoFormats.push({
        label: "Audio",
        badge: "M4A",
        ext: "m4a",
        height: null,
        fps: 0,
        size: 0,
        audioOnly: true,
        itag: null,
        directUrl: null,
      });
    }
    if (bestWebmAudio) {
      videoFormats.push({
        label: "Audio",
        badge: "WEBM",
        ext: "webm",
        height: null,
        fps: 0,
        size: bestWebmAudioSize,
        audioOnly: true,
        itag: parseInt(bestWebmAudio.itag, 10) || null,
        directUrl: null,
      });
    }

    return videoFormats;
  }

  function emit(force = false) {
    const videoId = getVideoIdFromUrl();
    if (!videoId) return;

    const pr = getActivePlayerResponse();
    const watchUrl = `https://www.youtube.com/watch?v=${videoId}`;
    const rawTitle =
      (pr && pr.videoDetails && pr.videoDetails.title) ||
      document.title.replace(/\s*-\s*YouTube$/i, "").trim() ||
      "YouTube Video";
    const formats = pr ? buildFormatsFromPlayer(pr) : FALLBACK_FORMATS.map((x) => ({ ...x }));
    const key = `${videoId}|${rawTitle}|${formats.length}|${formats[0] ? formats[0].size : 0}`;
    if (!force && key === lastEmittedKey) return;
    lastEmittedKey = key;

    window.postMessage(
      {
        source: "velocity-yt-probe",
        type: "YT_MEDIA",
        payload: {
          videoId,
          watchUrl,
          title: rawTitle,
          formats,
        },
      },
      "*"
    );
  }

  // Intercept /youtubei/v1/player SPA fetches for fresh streamingData on video change
  const origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = async function (...args) {
      const resp = await origFetch.apply(this, args);
      try {
        const reqUrl = typeof args[0] === "string" ? args[0] : (args[0] && args[0].url) || "";
        if (reqUrl.includes("/youtubei/v1/player")) {
          resp.clone().json().then((data) => {
            if (data && data.videoDetails && data.streamingData) {
              lastPlayerResp = data;
              setTimeout(() => emit(true), 120);
            }
          }).catch(() => {});
        }
      } catch {
        // ignore
      }
      return resp;
    };
  }

  window.addEventListener("message", (e) => {
    if (e.data && e.data.source === "velocity-content" && e.data.type === "REQUEST_YT_MEDIA") {
      emit(true);
    }
  });

  window.addEventListener("yt-navigate-finish", () => {
    setTimeout(() => emit(true), 300);
    setTimeout(() => emit(false), 1200);
  });
  window.addEventListener("yt-page-data-updated", () => {
    setTimeout(() => emit(false), 250);
  });
  window.addEventListener("popstate", () => {
    setTimeout(() => emit(true), 300);
  });

  let lastHref = location.href;
  setInterval(() => {
    if (location.href !== lastHref) {
      lastHref = location.href;
      emit(true);
    }
  }, 800);

  setTimeout(() => emit(true), 400);
  setTimeout(() => emit(false), 1800);
})();
