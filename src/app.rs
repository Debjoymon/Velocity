use crate::bridge::{read_clipboard_url, spawn_capture_bridge, spawn_clipboard_watcher, CaptureRequest};
use crate::engine::{probe_url, DownloadManager, ExtraRequestHeaders, ProbeResult};
use crate::model::{
    AppSettings, CompletionOptions, DownloadItem, DownloadStatus, SchedulerSettings, ShutdownMode,
    SpeedLimitConfig,
};
use crate::storage::{
    load_downloads, load_settings, open_file, open_folder, run_completion_power_action,
    save_downloads, save_settings, set_launch_on_startup,
};
use crate::ui::dialogs::{
    render_add_url_viewport, render_complete_viewport, render_info_modal, render_scheduler_viewport,
    AddUrlAction, AddUrlDialog, CompleteAction, SchedulerAction,
};
use crate::ui::download_info::{
    render_download_info_viewport, DownloadInfoAction, DownloadInfoDialog,
};
use crate::ui::main_window::{render_main_window, MainWindowAction, MainWindowState};
use crate::ui::options_window::{
    render_options_viewport, OptionsAction, OptionsWindowState,
};
use crate::ui::progress_window::{
    render_progress_viewport, ProgressAction, ProgressWindowState,
};
use crate::ui::theme::configure_theme;
use chrono::Local;
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use uuid::Uuid;

pub struct VelocityApp {
    runtime: tokio::runtime::Handle,
    manager: DownloadManager,
    settings: AppSettings,
    settings_shared: Arc<Mutex<AppSettings>>,
    bridge_enabled: Arc<AtomicBool>,
    capture_rx: mpsc::UnboundedReceiver<CaptureRequest>,
    probe_tx: mpsc::UnboundedSender<(String, Result<ProbeResult, String>)>,
    probe_rx: mpsc::UnboundedReceiver<(String, Result<ProbeResult, String>)>,

    downloads: Vec<DownloadItem>,
    main_state: MainWindowState,
    open_progress_windows: HashMap<Uuid, ProgressWindowState>,
    open_complete_dialogs: Vec<Uuid>,

    add_url_dlg: Option<AddUrlDialog>,
    download_info_dlg: Option<DownloadInfoDialog>,
    options_state: Option<OptionsWindowState>,
    scheduler_open: Option<SchedulerSettings>,
    info_modal: Option<(String, String)>,

    active_queues: HashSet<String>,
    last_save: Instant,
    last_sched_check: Instant,
    dirty: bool,
}

impl VelocityApp {
    pub fn new(cc: &eframe::CreationContext<'_>, runtime: tokio::runtime::Handle) -> Self {
        configure_theme(&cc.egui_ctx);

        let settings = load_settings();
        let downloads = load_downloads();
        let settings_shared = Arc::new(Mutex::new(settings.clone()));
        let bridge_enabled = Arc::new(AtomicBool::new(settings.general.browser_integration_enabled));

        let (capture_tx, capture_rx) = mpsc::unbounded_channel();
        let (probe_tx, probe_rx) = mpsc::unbounded_channel();

        spawn_capture_bridge(
            runtime.clone(),
            settings.general.bridge_port,
            bridge_enabled.clone(),
            capture_tx.clone(),
        );
        spawn_clipboard_watcher(settings_shared.clone(), capture_tx);

        let manager = DownloadManager::new(runtime.clone());

        Self {
            runtime,
            manager,
            settings,
            settings_shared,
            bridge_enabled,
            capture_rx,
            probe_tx,
            probe_rx,
            downloads,
            main_state: MainWindowState::default(),
            open_progress_windows: HashMap::new(),
            open_complete_dialogs: Vec::new(),
            add_url_dlg: None,
            download_info_dlg: None,
            options_state: None,
            scheduler_open: None,
            info_modal: None,
            active_queues: HashSet::new(),
            last_save: Instant::now(),
            last_sched_check: Instant::now(),
            dirty: false,
        }
    }

    fn sync_settings(&mut self) {
        self.bridge_enabled.store(self.settings.general.browser_integration_enabled, Ordering::Relaxed);
        *self.settings_shared.lock().unwrap() = self.settings.clone();
        set_launch_on_startup(self.settings.general.launch_on_startup);
        save_settings(&self.settings);
    }

    fn open_download_info(
        &mut self,
        url: String,
        suggested_name: Option<String>,
        referer: Option<String>,
        user_agent: Option<String>,
        cookies: Option<String>,
        auth_user: Option<String>,
        auth_pass: Option<String>,
    ) {
        let dlg = DownloadInfoDialog::new(
            url.clone(),
            suggested_name,
            &self.settings,
            referer.clone(),
            user_agent.clone(),
            cookies.clone(),
            auth_user.clone(),
            auth_pass.clone(),
        );
        self.download_info_dlg = Some(dlg);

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

    fn create_download_from_dialog(&mut self, dlg: DownloadInfoDialog, start_now: bool) {
        if dlg.remember_path && !dlg.category_dir.trim().is_empty() {
            self.settings
                .save_to
                .category_dirs
                .insert(dlg.category.clone(), PathBuf::from(dlg.category_dir.trim()));
            self.settings
                .save_to
                .remember_category_paths
                .insert(dlg.category.clone(), true);
            save_settings(&self.settings);
        }

        let save_path = PathBuf::from(dlg.save_as.trim());
        let file_name = save_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(dlg.file_name);

        let id = Uuid::new_v4();
        let item = DownloadItem {
            id,
            url: dlg.url,
            final_url: dlg.final_url,
            file_name,
            save_path,
            category: dlg.category,
            description: dlg.description,
            total_size: dlg.content_length,
            downloaded: 0,
            status: if start_now {
                DownloadStatus::Connecting
            } else {
                DownloadStatus::Queued
            },
            resume_capable: dlg.resume_capable,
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
            referer: dlg.referer,
            user_agent: dlg.user_agent,
            cookies: dlg.cookies,
            auth_user: dlg.auth_user,
            auth_pass: dlg.auth_pass,
        };

        self.downloads.push(item.clone());
        self.main_state.selected_id = Some(id);
        self.dirty = true;

        if start_now {
            self.open_progress_windows
                .insert(id, ProgressWindowState::default());
            self.manager.start_or_resume(item, self.settings.clone());
        }
    }

    fn start_or_resume_id(&mut self, id: Uuid, open_window: bool) {
        if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
            if item.status == DownloadStatus::Complete {
                return;
            }
            item.last_try = Local::now();
            item.status = DownloadStatus::Connecting;
            let clone = item.clone();
            if open_window {
                self.open_progress_windows
                    .entry(id)
                    .or_insert_with(|| ProgressWindowState {
                        speed_limit_input: clone.speed_limit.max_kb_per_sec.to_string(),
                        ..Default::default()
                    });
            }
            self.manager.start_or_resume(clone, self.settings.clone());
            self.dirty = true;
        }
    }

    fn poll_background_events(&mut self, ctx: &egui::Context) {
        // 1. Browser / clipboard captures
        while let Ok(req) = self.capture_rx.try_recv() {
            if self.settings.downloads.show_start_dialog {
                self.open_download_info(
                    req.url,
                    req.filename,
                    req.referer,
                    req.user_agent,
                    req.cookies,
                    None,
                    None,
                );
            } else {
                let dlg = DownloadInfoDialog::new(
                    req.url,
                    req.filename,
                    &self.settings,
                    req.referer,
                    req.user_agent,
                    req.cookies,
                    None,
                    None,
                );
                self.create_download_from_dialog(dlg, true);
            }
            ctx.request_repaint();
        }

        // 2. URL probe results
        while let Ok((url, res)) = self.probe_rx.try_recv() {
            if let Some(dlg) = self.download_info_dlg.as_mut() {
                if dlg.url == url {
                    dlg.apply_probe_result(res, &self.settings);
                    ctx.request_repaint();
                }
            }
        }

        // 3. Engine live snapshots
        let snapshots = self.manager.poll_snapshots();
        let mut completed_actions: Vec<(Uuid, CompletionOptions, PathBuf)> = Vec::new();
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
                if !snap.segments.is_empty() {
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

        // Trigger completion actions
        for (id, opts, path) in completed_actions {
            self.open_progress_windows.remove(&id);
            if opts.open_file {
                open_file(&path);
            }
            if opts.open_folder {
                open_folder(&path);
            }
            if opts.show_complete_dialog && self.settings.downloads.show_complete_dialog {
                if !self.open_complete_dialogs.contains(&id) {
                    self.open_complete_dialogs.push(id);
                }
            }
            if opts.shutdown_mode != ShutdownMode::None {
                run_completion_power_action(opts.shutdown_mode);
            }
            if opts.exit_app {
                save_downloads(&self.downloads);
                save_settings(&self.settings);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // 4. Queue concurrency & scheduler check
        if self.last_sched_check.elapsed() >= Duration::from_secs(1) {
            self.last_sched_check = Instant::now();
            let now_hm = Local::now().format("%H:%M").to_string();
            if self.settings.scheduler.start_enabled && now_hm == self.settings.scheduler.start_time {
                self.active_queues.insert("Main Download Queue".into());
            }
            if self.settings.scheduler.stop_enabled && now_hm == self.settings.scheduler.stop_time {
                self.active_queues.remove("Main Download Queue");
            }
            self.pump_queues();
        }

        // 5. Periodic persistence
        if self.dirty || self.last_save.elapsed() >= Duration::from_secs(5) {
            save_downloads(&self.downloads);
            save_settings(&self.settings);
            self.last_save = Instant::now();
            self.dirty = false;
        }
    }

    fn pump_queues(&mut self) {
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

    fn handle_main_actions(&mut self, ctx: &egui::Context, actions: Vec<MainWindowAction>) {
        for act in actions {
            match act {
                MainWindowAction::OpenAddUrl => {
                    let prefill = read_clipboard_url().unwrap_or_default();
                    self.add_url_dlg = Some(AddUrlDialog {
                        url: prefill,
                        use_auth: false,
                        login: String::new(),
                        password: String::new(),
                    });
                }
                MainWindowAction::ResumeSelected => {
                    if let Some(id) = self.main_state.selected_id {
                        self.start_or_resume_id(id, true);
                    }
                }
                MainWindowAction::StopSelected => {
                    if let Some(id) = self.main_state.selected_id {
                        self.manager.pause(id);
                    }
                }
                MainWindowAction::StopAll => {
                    let ids: Vec<Uuid> = self
                        .downloads
                        .iter()
                        .filter(|d| d.status.is_active())
                        .map(|d| d.id)
                        .collect();
                    for id in ids {
                        self.manager.pause(id);
                    }
                    self.active_queues.clear();
                }
                MainWindowAction::DeleteSelected { delete_file } => {
                    if let Some(id) = self.main_state.selected_id.take() {
                        self.manager.cancel(id);
                        self.open_progress_windows.remove(&id);
                        if let Some(pos) = self.downloads.iter().position(|d| d.id == id) {
                            let item = self.downloads.remove(pos);
                            let _ = std::fs::remove_file(item.part_path());
                            if delete_file {
                                let _ = std::fs::remove_file(&item.save_path);
                            }
                        }
                        self.dirty = true;
                    }
                }
                MainWindowAction::DeleteCompleted => {
                    self.downloads.retain(|d| d.status != DownloadStatus::Complete);
                    self.dirty = true;
                }
                MainWindowAction::OpenOptions => {
                    self.options_state = Some(OptionsWindowState::open_with(&self.settings));
                }
                MainWindowAction::OpenScheduler => {
                    self.scheduler_open = Some(self.settings.scheduler.clone());
                }
                MainWindowAction::StartQueue(q) => {
                    self.active_queues.insert(q);
                    self.pump_queues();
                }
                MainWindowAction::StopQueue(q) => {
                    self.active_queues.remove(&q);
                    let ids: Vec<Uuid> = self
                        .downloads
                        .iter()
                        .filter(|d| d.queue_name.as_deref() == Some(q.as_str()) && d.status.is_active())
                        .map(|d| d.id)
                        .collect();
                    for id in ids {
                        self.manager.pause(id);
                    }
                }
                MainWindowAction::OpenTellAFriend => {
                    self.info_modal = Some((
                        "Tell a Friend".into(),
                        "Share Velocity Download Manager with friends for fast 16-thread parallel downloads, pause/resume support, and a clean classic Windows interface!".into(),
                    ));
                }
                MainWindowAction::OpenAbout => {
                    self.info_modal = Some((
                        "About Velocity".into(),
                        "Velocity 1.0 (Built in pure Rust)\n• Multi-connection HTTP Range engine (up to 32 threads)\n• Dynamic midpoint chunk splitting\n• Live Speed Limiter & Queue Scheduler\n• Browser capture bridge (127.0.0.1:17420)\n• Full Unicode / Bengali filename support".into(),
                    ));
                }
                MainWindowAction::OpenProgress(id) => {
                    let init_kb = self
                        .downloads
                        .iter()
                        .find(|d| d.id == id)
                        .map(|d| d.speed_limit.max_kb_per_sec)
                        .unwrap_or(512);
                    self.open_progress_windows
                        .entry(id)
                        .or_insert_with(|| ProgressWindowState {
                            speed_limit_input: init_kb.to_string(),
                            ..Default::default()
                        });
                }
                MainWindowAction::OpenFile(id) => {
                    if let Some(d) = self.downloads.iter().find(|d| d.id == id) {
                        open_file(&d.save_path);
                    }
                }
                MainWindowAction::OpenFolder(id) => {
                    if let Some(d) = self.downloads.iter().find(|d| d.id == id) {
                        open_folder(&d.save_path);
                    }
                }
                MainWindowAction::Redownload(id) => {
                    if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
                        let _ = std::fs::remove_file(item.part_path());
                        item.downloaded = 0;
                        item.segments.clear();
                        item.status = DownloadStatus::Connecting;
                        item.last_try = Local::now();
                        let clone = item.clone();
                        self.open_progress_windows
                            .entry(id)
                            .or_insert_with(ProgressWindowState::default);
                        self.manager.start_or_resume(clone, self.settings.clone());
                        self.dirty = true;
                    }
                }
                MainWindowAction::CopyUrl(id) => {
                    if let Some(item) = self.downloads.iter().find(|d| d.id == id) {
                        ctx.copy_text(item.url.clone());
                    }
                }
                MainWindowAction::ToggleCategories(show) => {
                    self.main_state.show_categories = show;
                }
                MainWindowAction::ExitApp => {
                    save_downloads(&self.downloads);
                    save_settings(&self.settings);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                MainWindowAction::ExportList => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("velocity_urls.txt")
                        .save_file()
                    {
                        let txt = self
                            .downloads
                            .iter()
                            .map(|d| d.url.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        let _ = std::fs::write(path, txt);
                    }
                }
                MainWindowAction::OpenDownloadInfoFromCapture => {}
            }
        }
    }
}

impl eframe::App for VelocityApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background_events(ctx);

        // Main window (Screenshot #1)
        let mut main_actions = Vec::new();
        render_main_window(ctx, &mut self.main_state, &self.downloads, &mut main_actions);
        self.handle_main_actions(ctx, main_actions);

        // Secondary native viewport: Add URL
        if let Some(mut dlg) = self.add_url_dlg.take() {
            match render_add_url_viewport(ctx, &mut dlg) {
                AddUrlAction::None => self.add_url_dlg = Some(dlg),
                AddUrlAction::Cancel => {}
                AddUrlAction::Submit {
                    url,
                    auth_user,
                    auth_pass,
                } => {
                    self.open_download_info(url, None, None, None, None, auth_user, auth_pass);
                }
            }
        }

        // Secondary native viewport: Download File Info (Screenshot #4)
        if let Some(mut dlg) = self.download_info_dlg.take() {
            match render_download_info_viewport(ctx, &mut dlg, &self.settings) {
                DownloadInfoAction::None => self.download_info_dlg = Some(dlg),
                DownloadInfoAction::Cancel => {}
                DownloadInfoAction::StartNow => {
                    self.create_download_from_dialog(dlg, true);
                }
                DownloadInfoAction::DownloadLater => {
                    self.create_download_from_dialog(dlg, false);
                }
                DownloadInfoAction::AddCustomCategory(name) => {
                    if !self
                        .settings
                        .custom_categories
                        .iter()
                        .any(|c| c.eq_ignore_ascii_case(&name))
                    {
                        self.settings.custom_categories.push(name);
                        save_settings(&self.settings);
                    }
                    self.download_info_dlg = Some(dlg);
                }
            }
        }

        // Secondary native viewport: Options / Velocity Configuration (Screenshots #2 & #3)
        if let Some(mut opt_state) = self.options_state.take() {
            match render_options_viewport(ctx, &mut opt_state) {
                OptionsAction::None => self.options_state = Some(opt_state),
                OptionsAction::Close => {}
                OptionsAction::RestartBridge => {
                    self.bridge_enabled.store(true, Ordering::Relaxed);
                    self.options_state = Some(opt_state);
                }
                OptionsAction::SaveAndClose(new_settings) => {
                    self.settings = new_settings;
                    self.sync_settings();
                }
            }
        }

        // Secondary native viewport: Scheduler
        if let Some(mut sched_draft) = self.scheduler_open.take() {
            match render_scheduler_viewport(ctx, &mut sched_draft) {
                SchedulerAction::None => self.scheduler_open = Some(sched_draft),
                SchedulerAction::Close => {}
                SchedulerAction::Save(s) => {
                    self.settings.scheduler = s;
                    save_settings(&self.settings);
                }
                SchedulerAction::StartQueue(q) => {
                    self.active_queues.insert(q);
                    self.pump_queues();
                    self.scheduler_open = Some(sched_draft);
                }
                SchedulerAction::StopQueue(q) => {
                    self.active_queues.remove(&q);
                    self.scheduler_open = Some(sched_draft);
                }
            }
        }

        // Secondary native viewports: Download Progress Windows (Screenshot #5)
        let prog_ids: Vec<Uuid> = self.open_progress_windows.keys().copied().collect();
        let mut prog_actions = Vec::new();
        for id in prog_ids {
            if let Some(item) = self.downloads.iter().find(|d| d.id == id).cloned() {
                if let Some(wstate) = self.open_progress_windows.get_mut(&id) {
                    render_progress_viewport(ctx, &item, wstate, &mut prog_actions);
                }
            } else {
                self.open_progress_windows.remove(&id);
            }
        }
        for act in prog_actions {
            match act {
                ProgressAction::Pause(id) => self.manager.pause(id),
                ProgressAction::Resume(id) => self.start_or_resume_id(id, true),
                ProgressAction::Cancel(id) => {
                    self.manager.cancel(id);
                    self.open_progress_windows.remove(&id);
                }
                ProgressAction::CloseWindow(id) => {
                    self.open_progress_windows.remove(&id);
                }
                ProgressAction::UpdateSpeedLimit {
                    id,
                    enabled,
                    max_kb_per_sec,
                    remember,
                } => {
                    if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
                        item.speed_limit.enabled = enabled;
                        item.speed_limit.max_kb_per_sec = max_kb_per_sec;
                        item.speed_limit.remember_for_file = remember;
                    }
                    self.manager.set_speed_limit(id, enabled, max_kb_per_sec);
                    self.dirty = true;
                }
                ProgressAction::UpdateCompletionOpts {
                    id,
                    open_file,
                    open_folder,
                    show_dialog,
                    exit_app,
                    shutdown_mode,
                } => {
                    if let Some(item) = self.downloads.iter_mut().find(|d| d.id == id) {
                        item.completion_opts = CompletionOptions {
                            show_complete_dialog: show_dialog,
                            open_file,
                            open_folder,
                            exit_app,
                            shutdown_mode,
                        };
                    }
                    self.dirty = true;
                }
            }
        }

        // Secondary native viewports: Download Complete dialogs
        let comp_ids = self.open_complete_dialogs.clone();
        for id in comp_ids {
            if let Some(item) = self.downloads.iter().find(|d| d.id == id).cloned() {
                match render_complete_viewport(ctx, &item) {
                    CompleteAction::None => {}
                    CompleteAction::OpenFile(id) => {
                        open_file(&item.save_path);
                        self.open_complete_dialogs.retain(|x| *x != id);
                    }
                    CompleteAction::OpenFolder(id) => {
                        open_folder(&item.save_path);
                        self.open_complete_dialogs.retain(|x| *x != id);
                    }
                    CompleteAction::Close(id) => {
                        self.open_complete_dialogs.retain(|x| *x != id);
                    }
                }
            } else {
                self.open_complete_dialogs.retain(|x| *x != id);
            }
        }

        // In-window info modal (About / Tell a Friend)
        if let Some((title, body)) = self.info_modal.clone() {
            if render_info_modal(ctx, &title, &body) {
                self.info_modal = None;
            }
        }

        // Keep UI smooth when downloads or URL probes are active
        let any_active = self.downloads.iter().any(|d| d.status.is_active())
            || self
                .download_info_dlg
                .as_ref()
                .map(|d| d.probing)
                .unwrap_or(false);
        if any_active {
            ctx.request_repaint_after(Duration::from_millis(80));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        save_downloads(&self.downloads);
        save_settings(&self.settings);
    }
}
