use crate::bridge::{
    spawn_capture_bridge, spawn_clipboard_watcher, BatchCaptureRequest, CaptureRequest,
};
use crate::engine::{probe_url, DownloadManager, ExtraRequestHeaders, ProbeResult};
use crate::model::{
    AppSettings, CompletionOptions, DownloadItem, DownloadStatus, ShutdownMode, SpeedLimitConfig,
};
use crate::storage::{
    load_downloads, load_settings, open_file, open_folder, run_completion_power_action,
    save_downloads, save_settings, set_launch_on_startup,
};
use crate::ui::raster::win32::NativeIcons;
use crate::ui::win32_util::{create_ui_font, rgb};
use chrono::Local;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use uuid::Uuid;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH, HFONT};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarFilter {
    All,
    Category(String),
    Unfinished,
    UnfinishedCategory(String),
    Finished,
    FinishedCategory(String),
    Grabber,
    Queue(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    FileName,
    Size,
    Status,
    TimeLeft,
    Rate,
    LastTry,
    Description,
}

pub struct DownloadInfoState {
    pub hwnd: HWND,
    pub url_edit: HWND,
    pub cat_combo: HWND,
    pub save_edit: HWND,
    pub rem_check: HWND,
    pub rem_group: HWND,
    pub rem_dir_edit: HWND,
    pub desc_edit: HWND,
    pub icon_ctrl: HWND,
    pub size_label: HWND,
    pub preview_box: HWND,
    pub url: String,
    pub final_url: Option<String>,
    pub file_name: String,
    pub category: String,
    pub content_length: Option<u64>,
    pub resume_capable: bool,
    pub headers_preview: Vec<(String, String)>,
    pub probing: bool,
    pub probe_error: Option<String>,
    pub show_preview: bool,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub auth_user: Option<String>,
    pub auth_pass: Option<String>,
    pub yt_watch_url: Option<String>,
    pub yt_height: Option<u32>,
    pub yt_audio_only: bool,
    pub yt_itag: Option<u32>,
    pub user_edited_path: bool,
    pub user_edited_cat: bool,
}

pub struct ProgressWinState {
    pub hwnd: HWND,
    pub tab_ctrl: HWND,
    pub card_hwnd: HWND,
    pub url_lbl: HWND,
    pub status_lbl: HWND,
    pub size_lbl: HWND,
    pub dl_lbl: HWND,
    pub rate_lbl: HWND,
    pub eta_lbl: HWND,
    pub resume_lbl: HWND,
    pub pbar_hwnd: HWND,
    pub details_btn: HWND,
    pub pause_btn: HWND,
    pub cancel_btn: HWND,
    pub seg_caption: HWND,
    pub seg_bar: HWND,
    pub seg_list: HWND,
    // Speed limiter tab controls
    pub sl_check: HWND,
    pub sl_lbl: HWND,
    pub sl_edit: HWND,
    pub sl_unit: HWND,
    pub sl_rem: HWND,
    // Completion tab controls
    pub cp_dlg: HWND,
    pub cp_open_file: HWND,
    pub cp_open_dir: HWND,
    pub cp_exit: HWND,
    pub cp_shut_lbl: HWND,
    pub cp_shut_combo: HWND,
    pub show_details: bool,
    pub current_tab: i32,
    // Zero-flicker diff cache
    pub last_title: String,
    pub last_status: String,
    pub last_size: String,
    pub last_dl: String,
    pub last_rate: String,
    pub last_eta: String,
    pub last_resume: String,
    pub last_pause_btn: String,
    pub last_pct_pos: i32,
    pub last_downloaded: u64,
    pub last_seg_rows: Vec<(String, String, String)>,
}

pub struct OptionsWinState {
    pub hwnd: HWND,
    pub tab_ctrl: HWND,
    pub header_icon: HWND,
    pub header_title: HWND,
    pub draft: AppSettings,
    pub current_tab: i32,
    pub panels: [Vec<HWND>; 9],
    // Tab 0: General
    pub gen_startup: HWND,
    pub gen_clip: HWND,
    pub gen_browsers_lv: HWND,
    // Tab 1: File types
    pub ft_ext_edit: HWND,
    pub ft_excl_sites: HWND,
    // Tab 2: Save to
    pub sav_cat_combo: HWND,
    pub sav_cat_exts: HWND,
    pub sav_dir_edit: HWND,
    pub sav_dir_lbl: HWND,
    pub sav_ext_lbl: HWND,
    pub sav_last_chk: HWND,
    pub sav_set_date: HWND,
    pub sav_tmp_edit: HWND,
    pub selected_save_cat: String,
    // Tab 3: Downloads
    pub dl_show_start: HWND,
    pub dl_queue_only: HWND,
    pub dl_show_comp: HWND,
    pub dl_start_while: HWND,
    pub dl_q_later: HWND,
    pub dl_q_batch: HWND,
    pub dl_ign_mod: HWND,
    pub dl_dup_combo: HWND,
    pub dl_ua_edit: HWND,
    // Tab 4: Connection
    pub conn_max_combo: HWND,
    pub conn_ex_lv: HWND,
    pub conn_ex_del: HWND,
    pub conn_ex_edit: HWND,
    pub conn_lim_check: HWND,
    pub conn_lim_mb: HWND,
    pub conn_lim_hr: HWND,
    pub conn_lim_warn: HWND,
    // Tab 5: Proxy / Socks
    pub prx_browser_err: HWND,
    pub prx_r_none: HWND,
    pub prx_r_sys: HWND,
    pub prx_r_pac: HWND,
    pub prx_pac_edit: HWND,
    pub prx_r_man: HWND,
    pub prx_host: HWND,
    pub prx_port: HWND,
    pub prx_user: HWND,
    pub prx_pass: HWND,
    pub prx_http: HWND,
    pub prx_https: HWND,
    pub prx_ftp: HWND,
    pub prx_adv_btn: HWND,
    pub prx_pasv: HWND,
    // Tab 6: Sites Logins
    pub log_lv: HWND,
    pub log_edit_btn: HWND,
    pub log_rem_btn: HWND,
    // Tab 7: Dial Up / VPN
    pub du_enable: HWND,
    pub du_conn_combo: HWND,
    pub du_user: HWND,
    pub du_pass: HWND,
    pub du_save_pw: HWND,
    pub du_apply: HWND,
    pub du_attempts: HWND,
    pub du_delay: HWND,
    // Tab 8: Sounds
    pub snd_lv: HWND,
    pub snd_browse: HWND,
    pub snd_play: HWND,
}

pub struct SchedulerWinState {
    pub hwnd: HWND,
    pub conc_combo: HWND,
    pub start_chk: HWND,
    pub start_edit: HWND,
    pub stop_chk: HWND,
    pub stop_edit: HWND,
}

pub struct BatchWinState {
    pub hwnd: HWND,
    pub lv: HWND,
    pub req: BatchCaptureRequest,
}

pub struct PropertiesWinState {
    pub hwnd: HWND,
    pub item_id: Uuid,
    pub url_edit: HWND,
    pub ref_edit: HWND,
    pub cat_combo: HWND,
    pub save_edit: HWND,
    pub desc_edit: HWND,
    pub user_edit: HWND,
    pub pass_edit: HWND,
}

pub struct RefreshAddrWinState {
    pub hwnd: HWND,
    pub item_id: Uuid,
    pub url_edit: HWND,
    pub ref_edit: HWND,
    pub cookies_edit: HWND,
    pub resume_chk: HWND,
    pub status_lbl: HWND,
}

pub struct SpeedLimiterWinState {
    pub hwnd: HWND,
    pub enable_chk: HWND,
    pub kbps_edit: HWND,
}

pub struct UpdaterWinState {
    pub hwnd: HWND,
    pub status_lbl: HWND,
    pub details_lbl: HWND,
    pub pbar: HWND,
    pub repo_edit: HWND,
    pub token_edit: HWND,
    pub auto_chk: HWND,
    pub check_btn: HWND,
    pub install_btn: HWND,
    pub latest: Option<crate::updater::ReleaseCheckResult>,
    pub busy: bool,
}

pub struct NativeApp {
    pub runtime: tokio::runtime::Handle,
    pub manager: DownloadManager,
    pub settings: AppSettings,
    pub settings_shared: Arc<Mutex<AppSettings>>,
    pub bridge_enabled: Arc<AtomicBool>,
    pub capture_rx: mpsc::UnboundedReceiver<CaptureRequest>,
    pub batch_rx: mpsc::UnboundedReceiver<BatchCaptureRequest>,
    pub probe_tx: mpsc::UnboundedSender<(String, Result<ProbeResult, String>)>,
    pub probe_rx: mpsc::UnboundedReceiver<(String, Result<ProbeResult, String>)>,
    pub update_tx: mpsc::UnboundedSender<crate::updater::UpdateEvent>,
    pub update_rx: mpsc::UnboundedReceiver<crate::updater::UpdateEvent>,

    pub downloads: Vec<DownloadItem>,
    pub displayed_ids: Vec<Uuid>,
    pub selected_id: Option<Uuid>,
    pub selected_ids: Vec<Uuid>,
    pub search_query: String,
    pub filter: SidebarFilter,
    pub sort_col: SortColumn,
    pub sort_asc: bool,
    pub show_categories: bool,
    pub active_queues: HashSet<String>,

    pub icons: NativeIcons,
    pub font_ui: HFONT,
    pub font_bold: HFONT,
    pub font_small: HFONT,
    pub font_opt: HFONT,
    pub font_opt_bold: HFONT,
    pub brush_bg: HBRUSH,
    pub brush_white: HBRUSH,
    pub brush_toolbar: HBRUSH,
    pub brush_shade: HBRUSH,

    pub main_hwnd: HWND,
    pub main_menu_hwnd: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
    pub toolbar_hwnd: HWND,
    pub cat_label_hwnd: HWND,
    pub cat_close_hwnd: HWND,
    pub search_lbl_hwnd: HWND,
    pub search_edit_hwnd: HWND,
    pub search_clear_hwnd: HWND,
    pub status_badge_hwnd: HWND,
    pub tree_hwnd: HWND,
    pub list_hwnd: HWND,
    pub hover_tb_idx: i32,

    pub add_url_hwnd: HWND,
    pub ext_setup_hwnd: HWND,
    pub download_info: Option<DownloadInfoState>,
    pub options_win: Option<OptionsWinState>,
    pub scheduler_win: Option<SchedulerWinState>,
    pub batch_win: Option<BatchWinState>,
    pub properties_win: Option<PropertiesWinState>,
    pub refresh_addr_win: Option<RefreshAddrWinState>,
    pub speed_limiter_win: Option<SpeedLimiterWinState>,
    pub updater_win: Option<UpdaterWinState>,
    pub progress_wins: HashMap<Uuid, ProgressWinState>,
    pub complete_wins: HashMap<Uuid, HWND>,

    pub last_save: Instant,
    pub last_sched_check: Instant,
    pub last_sched_stop_hm: String,
    pub dirty: bool,
    pub last_list_rows: Vec<(Uuid, [String; 8], i32, i32)>,
    pub force_exit: bool,
    pub tray_notified_close: bool,
    pub last_tray_tip: String,
    pub prevent_sleep_active: bool,
}

thread_local! {
    pub static APP: RefCell<Option<NativeApp>> = const { RefCell::new(None) };
    pub static BG_BRUSH: std::cell::Cell<HBRUSH> = const { std::cell::Cell::new(null_mut()) };
    pub static WHITE_BRUSH: std::cell::Cell<HBRUSH> = const { std::cell::Cell::new(null_mut()) };
    pub static TAB_BG_BRUSH: std::cell::Cell<HBRUSH> = const { std::cell::Cell::new(null_mut()) };
}

impl NativeApp {
    pub fn new(runtime: tokio::runtime::Handle) -> Self {
        let settings = load_settings();
        set_launch_on_startup(settings.general.launch_on_startup);
        let downloads = load_downloads();
        let _ = crate::storage::sync_embedded_extension();
        let settings_shared = Arc::new(Mutex::new(settings.clone()));
        let bridge_enabled = Arc::new(AtomicBool::new(settings.general.browser_integration_enabled));

        let (capture_tx, capture_rx) = mpsc::unbounded_channel();
        let (batch_tx, batch_rx) = mpsc::unbounded_channel();
        let (probe_tx, probe_rx) = mpsc::unbounded_channel();
        let (update_tx, update_rx) = mpsc::unbounded_channel();

        spawn_capture_bridge(
            runtime.clone(),
            settings.general.bridge_port,
            bridge_enabled.clone(),
            settings_shared.clone(),
            capture_tx.clone(),
            batch_tx,
        );
        spawn_clipboard_watcher(settings_shared.clone(), capture_tx);

        let manager = DownloadManager::new(runtime.clone());
        manager.set_global_speed_limit(
            settings.speed_limiter.enabled,
            settings.speed_limiter.max_kb_per_sec,
        );
        let icons = NativeIcons::new();

        // Spacious readable 10.5pt ClearType Segoe UI for Home/Download/Progress,
        // plus exact 9pt font_opt for the pixel-verified 9-tab Options & utility dialogs.
        let font_ui = create_ui_font(-14, false);
        let font_bold = create_ui_font(-15, true);
        let font_small = create_ui_font(-12, false);
        let font_opt = create_ui_font(-12, false);
        let font_opt_bold = create_ui_font(-13, true);

        let brush_bg = unsafe { CreateSolidBrush(rgb(240, 240, 240)) };
        let brush_white = unsafe { CreateSolidBrush(rgb(255, 255, 255)) };
        let brush_tab_bg = unsafe { CreateSolidBrush(rgb(249, 249, 249)) };
        let brush_toolbar = unsafe { CreateSolidBrush(rgb(245, 246, 247)) };
        let brush_shade = unsafe { CreateSolidBrush(rgb(198, 192, 204)) };
        BG_BRUSH.with(|c| c.set(brush_bg));
        WHITE_BRUSH.with(|c| c.set(brush_white));
        TAB_BG_BRUSH.with(|c| c.set(brush_tab_bg));

        Self {
            runtime,
            manager,
            settings,
            settings_shared,
            bridge_enabled,
            capture_rx,
            batch_rx,
            probe_tx,
            probe_rx,
            update_tx,
            update_rx,
            downloads,
            displayed_ids: Vec::new(),
            selected_id: None,
            selected_ids: Vec::new(),
            search_query: String::new(),
            filter: SidebarFilter::All,
            sort_col: SortColumn::LastTry,
            sort_asc: false,
            show_categories: true,
            active_queues: HashSet::new(),
            icons,
            font_ui,
            font_bold,
            font_small,
            font_opt,
            font_opt_bold,
            brush_bg,
            brush_white,
            brush_toolbar,
            brush_shade,
            main_hwnd: null_mut(),
            main_menu_hwnd: null_mut(),
            toolbar_hwnd: null_mut(),
            cat_label_hwnd: null_mut(),
            cat_close_hwnd: null_mut(),
            search_lbl_hwnd: null_mut(),
            search_edit_hwnd: null_mut(),
            search_clear_hwnd: null_mut(),
            status_badge_hwnd: null_mut(),
            tree_hwnd: null_mut(),
            list_hwnd: null_mut(),
            hover_tb_idx: -1,
            add_url_hwnd: null_mut(),
            ext_setup_hwnd: null_mut(),
            download_info: None,
            options_win: None,
            scheduler_win: None,
            batch_win: None,
            properties_win: None,
            refresh_addr_win: None,
            speed_limiter_win: None,
            updater_win: None,
            progress_wins: HashMap::new(),
            complete_wins: HashMap::new(),
            last_save: Instant::now(),
            last_sched_check: Instant::now(),
            last_sched_stop_hm: String::new(),
            dirty: false,
            last_list_rows: Vec::new(),
            force_exit: false,
            tray_notified_close: false,
            last_tray_tip: String::new(),
            prevent_sleep_active: false,
        }
    }

    pub fn sync_settings(&mut self) {
        self.bridge_enabled
            .store(self.settings.general.browser_integration_enabled, Ordering::Relaxed);
        self.manager.set_global_speed_limit(
            self.settings.speed_limiter.enabled,
            self.settings.speed_limiter.max_kb_per_sec,
        );
        *self.settings_shared.lock().unwrap() = self.settings.clone();
        set_launch_on_startup(self.settings.general.launch_on_startup);
        save_settings(&self.settings);
    }

    pub fn spawn_probe(
        &self,
        url: String,
        referer: Option<String>,
        user_agent: Option<String>,
        cookies: Option<String>,
        auth_user: Option<String>,
        auth_pass: Option<String>,
    ) {
        let tx = self.probe_tx.clone();
        let settings_clone = self.settings.clone();
        let extra = ExtraRequestHeaders {
            referer,
            user_agent,
            cookies,
            auth_user,
            auth_pass,
        };
        self.runtime.spawn(async move {
            let res = probe_url(url.clone(), settings_clone, extra).await;
            let _ = tx.send((url, res));
        });
    }

    pub fn poll_update_events(&mut self) -> Vec<crate::updater::UpdateEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.update_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn spawn_update_check(&self, silent: bool) {
        let tx = self.update_tx.clone();
        let repo = self.settings.updater.repo.clone();
        let token = self.settings.updater.github_token.clone();
        let settings = self.settings.clone();
        self.runtime.spawn(async move {
            let result = crate::updater::check_github_update(repo, token, settings).await;
            let _ = tx.send(crate::updater::UpdateEvent::CheckDone { silent, result });
        });
    }

    pub fn spawn_update_download(&self, info: crate::updater::ReleaseCheckResult) {
        let tx = self.update_tx.clone();
        let token = self.settings.updater.github_token.clone();
        let settings = self.settings.clone();
        self.runtime.spawn(async move {
            let res = crate::updater::download_and_stage_update(info, token, settings, tx.clone()).await;
            let _ = tx.send(crate::updater::UpdateEvent::InstallReady(res));
        });
    }

    pub fn start_or_resume_id(&mut self, id: Uuid, open_prog: bool) {
        let clone_opt = if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
            if item.status == DownloadStatus::Complete {
                return;
            }
            item.last_try = Local::now();
            item.status = DownloadStatus::Connecting;
            Some(item.clone())
        } else {
            None
        };
        if let Some(clone) = clone_opt {
            self.manager.start_or_resume(clone.clone(), self.settings.clone());
            self.dirty = true;
            if open_prog {
                // Will be opened by caller outside borrow if needed
            }
        }
    }

    pub fn pump_queues(&mut self) {
        let max_conc = self.settings.scheduler.max_concurrent.max(1);
        let active_queues: Vec<String> = self.active_queues.iter().cloned().collect();
        for qname in active_queues {
            let active_in_q = self
                .downloads
                .iter()
                .filter(|d| d.queue_name.as_deref() == Some(qname.as_str()) && d.status.is_active())
                .count();
            if active_in_q < max_conc {
                let slots = max_conc - active_in_q;
                let to_start: Vec<Uuid> = self
                    .downloads
                    .iter()
                    .filter(|d| {
                        d.queue_name.as_deref() == Some(qname.as_str())
                            && matches!(d.status, DownloadStatus::Queued | DownloadStatus::Paused)
                    })
                    .take(slots)
                    .map(|d| d.id)
                    .collect();
                for id in to_start {
                    self.start_or_resume_id(id, false);
                }
            }
        }
    }

    pub fn poll_snapshots(&mut self) -> (Vec<CaptureRequest>, Vec<BatchCaptureRequest>, Vec<(String, Result<ProbeResult, String>)>, Vec<(Uuid, CompletionOptions, PathBuf)>, bool) {
        let mut captures = Vec::new();
        while let Ok(req) = self.capture_rx.try_recv() {
            captures.push(req);
        }

        let mut batch_reqs = Vec::new();
        while let Ok(req) = self.batch_rx.try_recv() {
            batch_reqs.push(req);
        }

        let mut probes = Vec::new();
        while let Ok(p) = self.probe_rx.try_recv() {
            probes.push(p);
        }

        let snapshots = self.manager.poll_snapshots();
        let mut completed_actions = Vec::new();
        let mut changed = !snapshots.is_empty();
        let now_ts = Local::now().timestamp();

        for (id, snap, _finished) in snapshots {
            if snap.quota_delta_bytes > 0 {
                self.settings.record_quota_bytes(now_ts, snap.quota_delta_bytes);
            }
            if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
                item.status = snap.status.clone();
                item.downloaded = snap.downloaded;
                item.total_size = snap.total_size;
                item.resume_capable = snap.resume_capable;
                item.transfer_rate_bps = snap.transfer_rate_bps;
                item.eta_secs = snap.eta_secs;
                if snap.reset_segments {
                    item.segments.clear();
                } else if !snap.segments.is_empty() {
                    item.segments = snap.segments;
                }
                if let Some(fp) = snap.final_path {
                    item.save_path = fp.clone();
                    if let Some(name) = fp.file_name() {
                        item.file_name = name.to_string_lossy().to_string();
                    }
                }
                if snap.completed_now {
                    self.dirty = true;
                    completed_actions.push((
                        item.id,
                        item.completion_opts.clone(),
                        item.save_path.clone(),
                    ));
                }
            }
        }

        if self.last_sched_check.elapsed() >= Duration::from_secs(1) {
            self.last_sched_check = Instant::now();
            let now_hm = Local::now().format("%H:%M").to_string();
            if self.settings.scheduler.start_enabled && now_hm == self.settings.scheduler.start_time {
                self.active_queues.insert("Main Download Queue".into());
            }
            if self.settings.scheduler.stop_enabled && now_hm == self.settings.scheduler.stop_time {
                if self.last_sched_stop_hm != now_hm {
                    self.last_sched_stop_hm = now_hm.clone();
                    self.active_queues.remove("Main Download Queue");
                    let to_pause: Vec<Uuid> = self
                        .downloads
                        .iter()
                        .filter(|d| {
                            d.queue_name.as_deref() == Some("Main Download Queue")
                                && d.status.is_active()
                        })
                        .map(|d| d.id)
                        .collect();
                    for id in to_pause {
                        self.manager.pause(id);
                    }
                }
            } else if now_hm != self.settings.scheduler.stop_time {
                self.last_sched_stop_hm.clear();
            }
            self.pump_queues();
        }

        if self.dirty || self.last_save.elapsed() >= Duration::from_secs(5) {
            save_downloads(&self.downloads);
            save_settings(&self.settings);
            self.last_save = Instant::now();
            self.dirty = false;
        }

        changed |= !completed_actions.is_empty();
        (captures, batch_reqs, probes, completed_actions, changed)
    }

    pub fn matches_filter(&self, item: &DownloadItem) -> bool {
        let side_ok = match &self.filter {
            SidebarFilter::All => true,
            SidebarFilter::Category(cat) => item.category.eq_ignore_ascii_case(cat),
            SidebarFilter::Unfinished => item.status.is_unfinished(),
            SidebarFilter::UnfinishedCategory(cat) => {
                item.status.is_unfinished() && item.category.eq_ignore_ascii_case(cat)
            }
            SidebarFilter::Finished => item.status == DownloadStatus::Complete,
            SidebarFilter::FinishedCategory(cat) => {
                item.status == DownloadStatus::Complete && item.category.eq_ignore_ascii_case(cat)
            }
            SidebarFilter::Grabber => false,
            SidebarFilter::Queue(q) => item.queue_name.as_deref() == Some(q.as_str()),
        };
        side_ok && item.matches_search(&self.search_query)
    }

    pub fn effective_selected_ids(&self) -> Vec<Uuid> {
        if !self.selected_ids.is_empty() {
            self.selected_ids.clone()
        } else {
            self.selected_id.into_iter().collect()
        }
    }

    pub fn apply_refreshed_address(
        &mut self,
        id: Uuid,
        new_url: String,
        referer: Option<String>,
        user_agent: Option<String>,
        cookies: Option<String>,
        start_now: bool,
    ) -> bool {
        if !start_now {
            self.manager.pause(id);
        }
        let restart_clone = if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
            item.url = new_url;
            item.final_url = None;
            if let Some(r) = referer.filter(|s| !s.trim().is_empty()) {
                item.referer = Some(r);
            }
            if let Some(ua) = user_agent.filter(|s| !s.trim().is_empty()) {
                item.user_agent = Some(ua);
            }
            if let Some(ck) = cookies.filter(|s| !s.trim().is_empty()) {
                item.cookies = Some(ck);
            }
            if item.total_size.is_some() && !item.segments.is_empty() && item.part_path().exists() {
                item.resume_capable = true;
            }
            item.status = if start_now {
                DownloadStatus::Connecting
            } else {
                DownloadStatus::Paused
            };
            item.last_try = Local::now();
            Some(item.clone())
        } else {
            None
        };
        if let Some(clone) = restart_clone {
            self.dirty = true;
            if start_now {
                self.manager.restart_or_resume(clone, self.settings.clone(), false);
            }
            self.save_all();
            true
        } else {
            false
        }
    }

    pub fn sorted_filtered_ids(&self) -> Vec<Uuid> {
        let mut filtered: Vec<&DownloadItem> = self
            .downloads
            .iter()
            .filter(|d| self.matches_filter(d))
            .collect();
        filtered.sort_by(|a, b| {
            let ord = match self.sort_col {
                SortColumn::FileName => a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()),
                SortColumn::Size => a.total_size.unwrap_or(0).cmp(&b.total_size.unwrap_or(0)),
                SortColumn::Status => a
                    .status
                    .display_text(a.downloaded, a.total_size)
                    .cmp(&b.status.display_text(b.downloaded, b.total_size)),
                SortColumn::TimeLeft => a.eta_secs.unwrap_or(u64::MAX).cmp(&b.eta_secs.unwrap_or(u64::MAX)),
                SortColumn::Rate => a
                    .transfer_rate_bps
                    .partial_cmp(&b.transfer_rate_bps)
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortColumn::LastTry => a.last_try.cmp(&b.last_try),
                SortColumn::Description => a.description.cmp(&b.description),
            };
            if self.sort_asc { ord } else { ord.reverse() }
        });
        filtered.into_iter().map(|d| d.id).collect()
    }

    pub fn selected_capabilities(&self) -> (bool, bool, bool, bool, bool) {
        let ids = self.effective_selected_ids();
        let mut can_resume = false;
        let mut can_stop = false;
        for id in &ids {
            if let Some(d) = self.downloads.iter().find(|x| x.id == *id) {
                if matches!(d.status, DownloadStatus::Paused | DownloadStatus::Queued | DownloadStatus::Error(_)) {
                    can_resume = true;
                }
                if d.status.is_active() {
                    can_stop = true;
                }
            }
        }
        let any_active = self.downloads.iter().any(|d| d.status.is_active());
        let can_delete = !ids.is_empty();
        let any_completed = self.downloads.iter().any(|d| d.status == DownloadStatus::Complete);
        (can_resume, can_stop, any_active, can_delete, any_completed)
    }

    pub fn save_all(&self) {
        save_downloads(&self.downloads);
        save_settings(&self.settings);
    }

    pub fn create_download_item(
        &mut self,
        url: String,
        final_url: Option<String>,
        file_name: String,
        save_path: PathBuf,
        category: String,
        description: String,
        total_size: Option<u64>,
        resume_capable: bool,
        referer: Option<String>,
        user_agent: Option<String>,
        cookies: Option<String>,
        auth_user: Option<String>,
        auth_pass: Option<String>,
        yt_watch_url: Option<String>,
        yt_height: Option<u32>,
        yt_audio_only: bool,
        yt_itag: Option<u32>,
        start_now: bool,
    ) -> DownloadItem {
        let id = Uuid::new_v4();
        let item = DownloadItem {
            id,
            url,
            final_url,
            file_name,
            save_path,
            category,
            description,
            total_size,
            downloaded: 0,
            status: if start_now {
                DownloadStatus::Connecting
            } else {
                DownloadStatus::Queued
            },
            resume_capable,
            transfer_rate_bps: 0.0,
            eta_secs: None,
            last_try: Local::now(),
            queue_name: if start_now {
                None
            } else {
                Some("Main Download Queue".to_string())
            },
            segments: Vec::new(),
            speed_limit: SpeedLimitConfig::default(),
            completion_opts: CompletionOptions {
                show_complete_dialog: self.settings.downloads.show_complete_dialog,
                ..Default::default()
            },
            referer,
            user_agent,
            cookies,
            auth_user,
            auth_pass,
            yt_watch_url,
            yt_height,
            yt_audio_only,
            yt_itag,
        };
        self.downloads.push(item.clone());
        self.selected_id = Some(id);
        self.dirty = true;
        if start_now {
            self.manager.start_or_resume(item.clone(), self.settings.clone());
        }
        item
    }
}
