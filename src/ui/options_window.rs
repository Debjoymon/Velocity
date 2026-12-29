use crate::model::{AppSettings, DuplicateAction, ServerException, SiteLogin};
use crate::ui::icons::{draw_globe_arrow_icon, generate_app_icon_rgba};
use crate::ui::theme::{
    win_button, win_check_group_box, win_group_box, win_tab_button, BORDER_MED, TEXT_MUTED,
    TEXT_NORMAL, WHITE, WIN_BG, WIN_SELECT_BG,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, ScrollArea, Sense, Stroke, Vec2, ViewportBuilder, ViewportId};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsTab {
    Proxy,
    SiteLogins,
    DialUp,
    Sounds,
    General,
    FileTypes,
    SaveTo,
    Downloads,
    Connection,
}

pub struct OptionsWindowState {
    pub open: bool,
    pub tab: OptionsTab,
    pub draft: AppSettings,
    pub selected_exception: Option<usize>,
    pub show_exception_editor: bool,
    pub ex_server: String,
    pub ex_conn: String,
    pub ex_editing_idx: Option<usize>,
    pub new_browser_name: String,
    pub show_add_browser: bool,
    pub selected_login: Option<usize>,
    pub login_site: String,
    pub login_user: String,
    pub login_pass: String,
    pub selected_save_cat: String,
    pub info_banner: Option<String>,
}

impl OptionsWindowState {
    pub fn open_with(settings: &AppSettings) -> Self {
        Self {
            open: true,
            tab: OptionsTab::General,
            draft: settings.clone(),
            selected_exception: None,
            show_exception_editor: false,
            ex_server: String::new(),
            ex_conn: "8".to_string(),
            ex_editing_idx: None,
            new_browser_name: String::new(),
            show_add_browser: false,
            selected_login: None,
            login_site: String::new(),
            login_user: String::new(),
            login_pass: String::new(),
            selected_save_cat: "Compressed".to_string(),
            info_banner: None,
        }
    }
}

pub enum OptionsAction {
    None,
    SaveAndClose(AppSettings),
    Close,
    RestartBridge,
}

pub fn render_options_viewport(
    ctx: &egui::Context,
    state: &mut OptionsWindowState,
) -> OptionsAction {
    if !state.open {
        return OptionsAction::None;
    }

    let mut action = OptionsAction::None;
    let vp_id = ViewportId::from_hash_of("velocity_options_window");
    let icon = Arc::new(generate_app_icon_rgba());

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Velocity Configuration")
            .with_inner_size([485.0, 560.0])
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_icon(icon),
        |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = OptionsAction::Close;
                return;
            }

            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(WIN_BG).inner_margin(egui::Margin::symmetric(10.0, 10.0)))
                .show(ctx, |ui| {
                    // Exact 2-row IDM tab bar (Screenshots #2 & #3)
                    let row1_w = (ui.available_width() - 3.0) / 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        if win_tab_button(ui, "Proxy / Socks", state.tab == OptionsTab::Proxy, row1_w, 23.0).clicked() {
                            state.tab = OptionsTab::Proxy;
                        }
                        if win_tab_button(ui, "Sites Logins", state.tab == OptionsTab::SiteLogins, row1_w, 23.0).clicked() {
                            state.tab = OptionsTab::SiteLogins;
                        }
                        if win_tab_button(ui, "Dial Up / VPN", state.tab == OptionsTab::DialUp, row1_w, 23.0).clicked() {
                            state.tab = OptionsTab::DialUp;
                        }
                        if win_tab_button(ui, "Sounds", state.tab == OptionsTab::Sounds, row1_w, 23.0).clicked() {
                            state.tab = OptionsTab::Sounds;
                        }
                    });
                    ui.add_space(-1.0);
                    let row2_w = (ui.available_width() - 4.0) / 5.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        if win_tab_button(ui, "General", state.tab == OptionsTab::General, row2_w, 23.0).clicked() {
                            state.tab = OptionsTab::General;
                        }
                        if win_tab_button(ui, "File types", state.tab == OptionsTab::FileTypes, row2_w, 23.0).clicked() {
                            state.tab = OptionsTab::FileTypes;
                        }
                        if win_tab_button(ui, "Save to", state.tab == OptionsTab::SaveTo, row2_w, 23.0).clicked() {
                            state.tab = OptionsTab::SaveTo;
                        }
                        if win_tab_button(ui, "Downloads", state.tab == OptionsTab::Downloads, row2_w, 23.0).clicked() {
                            state.tab = OptionsTab::Downloads;
                        }
                        if win_tab_button(ui, "Connection", state.tab == OptionsTab::Connection, row2_w, 23.0).clicked() {
                            state.tab = OptionsTab::Connection;
                        }
                    });

                    // Main tab content area
                    let body_h = ui.available_height() - 42.0;
                    egui::Frame::none()
                        .fill(WIN_BG)
                        .stroke(Stroke::new(1.0, Color32::from_rgb(200, 200, 200)))
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_min_height((body_h - 24.0).max(200.0));
                            ui.set_width(ui.available_width());

                            match state.tab {
                                OptionsTab::General => {
                                    render_tab_header(ui, "Browser/System Integration");
                                    ui.add_space(10.0);

                                    // Advanced browser integration row (Screenshot #2)
                                    ui.horizontal(|ui| {
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if win_button(ui, "Restart", 82.0, 24.0, false, true).clicked() {
                                                action = OptionsAction::RestartBridge;
                                                state.info_banner = Some(format!(
                                                    "Browser bridge restarted on 127.0.0.1:{}",
                                                    state.draft.general.bridge_port
                                                ));
                                            }
                                            ui.add_space(10.0);
                                            let msg = if state.draft.general.browser_integration_enabled {
                                                "Advanced browser integration is enabled"
                                            } else {
                                                "Advanced browser integration is disabled"
                                            };
                                            ui.label(msg);
                                        });
                                    });

                                    ui.add_space(12.0);
                                    ui.checkbox(&mut state.draft.general.launch_on_startup, "Launch Velocity on startup");
                                    ui.add_space(4.0);
                                    ui.checkbox(
                                        &mut state.draft.general.auto_clipboard_download,
                                        "Automatically start downloading of URLs placed to clipboard",
                                    );
                                    ui.add_space(12.0);

                                    // Captured browsers checklist group box (Screenshot #2)
                                    win_group_box(ui, "Capture downloads from the following browsers:", |ui| {
                                        egui::Frame::none()
                                            .fill(WHITE)
                                            .stroke(Stroke::new(1.0, BORDER_MED))
                                            .inner_margin(egui::Margin::same(6.0))
                                            .show(ui, |ui| {
                                                ScrollArea::vertical()
                                                    .id_salt("browsers_list")
                                                    .max_height(132.0)
                                                    .auto_shrink([false, false])
                                                    .show(ui, |ui| {
                                                        for (name, checked) in &mut state.draft.general.captured_browsers {
                                                            ui.checkbox(checked, name.as_str());
                                                        }
                                                    });
                                            });
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if win_button(ui, "Add browser...", 112.0, 24.0, false, true).clicked() {
                                                    state.show_add_browser = !state.show_add_browser;
                                                }
                                            });
                                        });
                                        if state.show_add_browser {
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut state.new_browser_name)
                                                        .desired_width(190.0)
                                                        .hint_text("Browser name (e.g. Brave)"),
                                                );
                                                if win_button(ui, "Add", 56.0, 22.0, false, !state.new_browser_name.trim().is_empty()).clicked() {
                                                    state
                                                        .draft
                                                        .general
                                                        .captured_browsers
                                                        .push((state.new_browser_name.trim().to_string(), true));
                                                    state.new_browser_name.clear();
                                                    state.show_add_browser = false;
                                                }
                                            });
                                        }
                                        ui.add_space(4.0);
                                        ui.separator();
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Customize keys to prevent or force downloading with Velocity");
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if win_button(ui, "Keys...", 80.0, 24.0, false, true).clicked() {
                                                    state.info_banner = Some(format!(
                                                        "Prevent key: {}  |  Force key: {}",
                                                        state.draft.general.prevent_keys, state.draft.general.force_keys
                                                    ));
                                                }
                                            });
                                        });
                                    });

                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Customize Velocity menu items in context menu of browsers");
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if win_button(ui, "Edit...", 80.0, 24.0, false, true).clicked() {
                                                state.info_banner = Some(format!(
                                                    "Load browser-extension folder in Chrome/Edge (bridge port {}).",
                                                    state.draft.general.bridge_port
                                                ));
                                            }
                                        });
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Customize Velocity Download panels in browsers");
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if win_button(ui, "Edit...", 80.0, 24.0, false, true).clicked() {
                                                state.info_banner = Some("Extension auto-captures browser downloads to Download File Info.".into());
                                            }
                                        });
                                    });
                                }

                                OptionsTab::Connection => {
                                    // Screenshot #3: Connections and Limits!
                                    render_tab_header(ui, "Connections and Limits");
                                    ui.add_space(10.0);

                                    win_group_box(ui, "Max. connections number", |ui| {
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(86.0);
                                            ui.label("Default max. conn. number");
                                            egui::ComboBox::from_id_salt("default_max_conn_combo")
                                                .selected_text(state.draft.connection.default_max_conn.to_string())
                                                .width(106.0)
                                                .show_ui(ui, |ui| {
                                                    for n in [1u32, 2, 4, 8, 16, 24, 32] {
                                                        ui.selectable_value(
                                                            &mut state.draft.connection.default_max_conn,
                                                            n,
                                                            n.to_string(),
                                                        );
                                                    }
                                                });
                                        });
                                        ui.add_space(6.0);
                                        ui.separator();
                                        ui.add_space(4.0);
                                        ui.label("Exceptions:");
                                        ui.add_space(3.0);

                                        ui.horizontal(|ui| {
                                            // 2-column table: Server | Number (Screenshot #3)
                                            egui::Frame::none()
                                                .fill(WHITE)
                                                .stroke(Stroke::new(1.0, BORDER_MED))
                                                .show(ui, |ui| {
                                                    let tbl_w = 295.0;
                                                    let col_srv = 215.0;
                                                    let col_num = tbl_w - col_srv;
                                                    let (hr, _) = ui.allocate_exact_size(Vec2::new(tbl_w, 21.0), Sense::hover());
                                                    let p = ui.painter();
                                                    p.rect_filled(hr, Rounding::ZERO, Color32::from_rgb(252, 252, 252));
                                                    p.line_segment([hr.left_bottom(), hr.right_bottom()], Stroke::new(1.0, Color32::from_rgb(220, 220, 220)));
                                                    p.text(Pos2::new(hr.left() + 6.0, hr.center().y), Align2::LEFT_CENTER, "Server", FontId::proportional(11.8), TEXT_NORMAL);
                                                    p.line_segment([Pos2::new(hr.left() + col_srv, hr.top()), Pos2::new(hr.left() + col_srv, hr.bottom())], Stroke::new(1.0, Color32::from_rgb(220, 220, 220)));
                                                    p.text(Pos2::new(hr.left() + col_srv + 6.0, hr.center().y), Align2::LEFT_CENTER, "Number", FontId::proportional(11.8), TEXT_NORMAL);

                                                    ScrollArea::vertical()
                                                        .id_salt("conn_exceptions_tbl")
                                                        .max_height(130.0)
                                                        .min_scrolled_height(130.0)
                                                        .auto_shrink([false, false])
                                                        .show(ui, |ui| {
                                                            let count = state.draft.connection.exceptions.len().max(7);
                                                            for i in 0..count {
                                                                let (rr, rresp) = ui.allocate_exact_size(Vec2::new(tbl_w, 18.0), Sense::click());
                                                                let is_sel = state.selected_exception == Some(i) && i < state.draft.connection.exceptions.len();
                                                                if is_sel {
                                                                    ui.painter().rect_filled(rr, Rounding::ZERO, WIN_SELECT_BG);
                                                                }
                                                                ui.painter().line_segment([rr.left_bottom(), rr.right_bottom()], Stroke::new(0.5, Color32::from_rgb(236, 236, 236)));
                                                                ui.painter().line_segment([Pos2::new(rr.left() + col_srv, rr.top()), Pos2::new(rr.left() + col_srv, rr.bottom())], Stroke::new(0.5, Color32::from_rgb(236, 236, 236)));
                                                                if let Some(ex) = state.draft.connection.exceptions.get(i) {
                                                                    ui.painter().text(Pos2::new(rr.left() + 6.0, rr.center().y), Align2::LEFT_CENTER, &ex.server, FontId::proportional(11.6), TEXT_NORMAL);
                                                                    ui.painter().text(Pos2::new(rr.left() + col_srv + 6.0, rr.center().y), Align2::LEFT_CENTER, ex.max_connections.to_string(), FontId::proportional(11.6), TEXT_NORMAL);
                                                                    if rresp.clicked() {
                                                                        state.selected_exception = Some(i);
                                                                    }
                                                                }
                                                            }
                                                        });
                                                });

                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                let has_sel = state
                                                    .selected_exception
                                                    .map(|i| i < state.draft.connection.exceptions.len())
                                                    .unwrap_or(false);
                                                if win_button(ui, "New", 82.0, 26.0, true, true).clicked() {
                                                    state.show_exception_editor = true;
                                                    state.ex_editing_idx = None;
                                                    state.ex_server.clear();
                                                    state.ex_conn = "8".to_string();
                                                }
                                                ui.add_space(6.0);
                                                if win_button(ui, "Delete", 82.0, 26.0, false, has_sel).clicked() {
                                                    if let Some(idx) = state.selected_exception {
                                                        if idx < state.draft.connection.exceptions.len() {
                                                            state.draft.connection.exceptions.remove(idx);
                                                            state.selected_exception = None;
                                                        }
                                                    }
                                                }
                                                ui.add_space(6.0);
                                                if win_button(ui, "Edit", 82.0, 26.0, false, has_sel).clicked() {
                                                    if let Some(idx) = state.selected_exception {
                                                        if let Some(ex) = state.draft.connection.exceptions.get(idx) {
                                                            state.ex_server = ex.server.clone();
                                                            state.ex_conn = ex.max_connections.to_string();
                                                            state.ex_editing_idx = Some(idx);
                                                            state.show_exception_editor = true;
                                                        }
                                                    }
                                                }
                                            });
                                        });

                                        if state.show_exception_editor {
                                            ui.add_space(6.0);
                                            ui.horizontal(|ui| {
                                                ui.label("Server:");
                                                ui.add(egui::TextEdit::singleline(&mut state.ex_server).desired_width(140.0).hint_text("example.com"));
                                                ui.label("Max:");
                                                ui.add(egui::TextEdit::singleline(&mut state.ex_conn).desired_width(36.0));
                                                if win_button(ui, "Save", 48.0, 22.0, true, !state.ex_server.trim().is_empty()).clicked() {
                                                    let n = state.ex_conn.trim().parse::<u32>().unwrap_or(8).clamp(1, 32);
                                                    let item = ServerException {
                                                        server: state.ex_server.trim().to_string(),
                                                        max_connections: n,
                                                    };
                                                    if let Some(idx) = state.ex_editing_idx {
                                                        if let Some(slot) = state.draft.connection.exceptions.get_mut(idx) {
                                                            *slot = item;
                                                        }
                                                    } else {
                                                        state.draft.connection.exceptions.push(item);
                                                    }
                                                    state.show_exception_editor = false;
                                                }
                                                if win_button(ui, "Cancel", 50.0, 22.0, false, true).clicked() {
                                                    state.show_exception_editor = false;
                                                }
                                            });
                                        }
                                    });

                                    ui.add_space(16.0);

                                    // Download limits checkbox group box (Screenshot #3)
                                    let mut lim_enabled = state.draft.connection.download_limits_enabled;
                                    let mut mb_str = state.draft.connection.limit_mb.to_string();
                                    let mut hr_str = state.draft.connection.limit_hours.to_string();
                                    win_check_group_box(ui, &mut lim_enabled, "Download limits", |ui, enabled| {
                                        let tc = if enabled { TEXT_NORMAL } else { TEXT_MUTED };
                                        ui.horizontal(|ui| {
                                            ui.add_space(28.0);
                                            ui.label(egui::RichText::new("Download no more than").color(tc));
                                            if ui.add_enabled(enabled, egui::TextEdit::singleline(&mut mb_str).desired_width(40.0)).changed() {
                                                if let Ok(v) = mb_str.trim().parse::<u64>() {
                                                    state.draft.connection.limit_mb = v.max(1);
                                                }
                                            }
                                            ui.label(egui::RichText::new("MBytes").color(tc));
                                        });
                                        ui.add_space(3.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(126.0);
                                            ui.label(egui::RichText::new("every").color(tc));
                                            if ui.add_enabled(enabled, egui::TextEdit::singleline(&mut hr_str).desired_width(40.0)).changed() {
                                                if let Ok(v) = hr_str.trim().parse::<u32>() {
                                                    state.draft.connection.limit_hours = v.max(1);
                                                }
                                            }
                                            ui.label(egui::RichText::new("hours").color(tc));
                                        });
                                        ui.add_space(4.0);
                                        ui.add_enabled(
                                            enabled,
                                            egui::Checkbox::new(
                                                &mut state.draft.connection.show_limit_warning,
                                                "Show warning before stopping downloads",
                                            ),
                                        );
                                    });
                                    state.draft.connection.download_limits_enabled = lim_enabled;
                                }

                                OptionsTab::FileTypes => {
                                    render_tab_header(ui, "File Types");
                                    ui.add_space(10.0);
                                    ui.label("Automatically start downloading the following file types:");
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::TextEdit::multiline(&mut state.draft.file_types.capture_extensions)
                                            .desired_width(ui.available_width())
                                            .desired_rows(7),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new("Separate extensions with spaces (e.g. ZIP RAR PDF MP4 EXE).").size(11.0).color(TEXT_MUTED));
                                }

                                OptionsTab::SaveTo => {
                                    render_tab_header(ui, "Save To Folders");
                                    ui.add_space(10.0);
                                    let cats = state.draft.all_categories();
                                    ui.horizontal(|ui| {
                                        ui.label("Category:");
                                        egui::ComboBox::from_id_salt("opt_saveto_cat")
                                            .selected_text(&state.selected_save_cat)
                                            .show_ui(ui, |ui| {
                                                for c in &cats {
                                                    ui.selectable_value(&mut state.selected_save_cat, c.clone(), c);
                                                }
                                            });
                                    });
                                    ui.add_space(6.0);
                                    let current = state
                                        .draft
                                        .dir_for_category(&state.selected_save_cat)
                                        .to_string_lossy()
                                        .to_string();
                                    let mut edited = current;
                                    ui.horizontal(|ui| {
                                        ui.add(egui::TextEdit::singleline(&mut edited).desired_width(310.0));
                                        if win_button(ui, "Browse...", 82.0, 24.0, false, true).clicked() {
                                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                                edited = folder.to_string_lossy().to_string();
                                            }
                                        }
                                    });
                                    state.draft.save_to.category_dirs.insert(
                                        state.selected_save_cat.clone(),
                                        PathBuf::from(edited),
                                    );
                                    ui.add_space(14.0);
                                    ui.label("Temporary directory for segmented parts:");
                                    let mut tmp_str = state.draft.save_to.temp_dir.to_string_lossy().to_string();
                                    ui.horizontal(|ui| {
                                        ui.add(egui::TextEdit::singleline(&mut tmp_str).desired_width(310.0));
                                        if win_button(ui, "Browse...", 82.0, 24.0, false, true).clicked() {
                                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                                tmp_str = folder.to_string_lossy().to_string();
                                            }
                                        }
                                    });
                                    state.draft.save_to.temp_dir = PathBuf::from(tmp_str);
                                }

                                OptionsTab::Downloads => {
                                    render_tab_header(ui, "Downloads Behavior");
                                    ui.add_space(10.0);
                                    ui.checkbox(&mut state.draft.downloads.show_start_dialog, "Show start download dialog (Download File Info)");
                                    ui.checkbox(&mut state.draft.downloads.show_complete_dialog, "Show Download Complete dialog");
                                    ui.add_space(12.0);
                                    win_group_box(ui, "Duplicate download links / filenames", |ui| {
                                        ui.radio_value(&mut state.draft.downloads.duplicate_action, DuplicateAction::AutoRename, "Automatically rename file (file (1).zip)");
                                        ui.radio_value(&mut state.draft.downloads.duplicate_action, DuplicateAction::Overwrite, "Overwrite existing file");
                                        ui.radio_value(&mut state.draft.downloads.duplicate_action, DuplicateAction::Ask, "Use safe rename");
                                    });
                                }

                                OptionsTab::Proxy => {
                                    render_tab_header(ui, "Proxy / Socks");
                                    ui.add_space(10.0);
                                    ui.checkbox(&mut state.draft.proxy.enabled, "Use Proxy / SOCKS server");
                                    ui.add_space(8.0);
                                    let en = state.draft.proxy.enabled;
                                    ui.horizontal(|ui| {
                                        ui.label("Proxy URL:");
                                        ui.add_enabled(
                                            en,
                                            egui::TextEdit::singleline(&mut state.draft.proxy.proxy_url)
                                                .desired_width(280.0)
                                                .hint_text("http://127.0.0.1:8080 or socks5://..."),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Username:");
                                        ui.add_enabled(en, egui::TextEdit::singleline(&mut state.draft.proxy.username).desired_width(180.0));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Password:");
                                        ui.add_enabled(en, egui::TextEdit::singleline(&mut state.draft.proxy.password).password(true).desired_width(180.0));
                                    });
                                }

                                OptionsTab::SiteLogins => {
                                    render_tab_header(ui, "Sites Logins");
                                    ui.add_space(10.0);
                                    egui::Frame::none()
                                        .fill(WHITE)
                                        .stroke(Stroke::new(1.0, BORDER_MED))
                                        .inner_margin(egui::Margin::same(6.0))
                                        .show(ui, |ui| {
                                            ScrollArea::vertical().max_height(150.0).min_scrolled_height(150.0).show(ui, |ui| {
                                                for (i, login) in state.draft.site_logins.iter().enumerate() {
                                                    let sel = state.selected_login == Some(i);
                                                    if ui.selectable_label(sel, format!("{}  ({})", login.site, login.username)).clicked() {
                                                        state.selected_login = Some(i);
                                                    }
                                                }
                                            });
                                        });
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        ui.add(egui::TextEdit::singleline(&mut state.login_site).desired_width(130.0).hint_text("Site"));
                                        ui.add(egui::TextEdit::singleline(&mut state.login_user).desired_width(100.0).hint_text("User"));
                                        ui.add(egui::TextEdit::singleline(&mut state.login_pass).password(true).desired_width(100.0).hint_text("Pass"));
                                        if win_button(ui, "Add", 50.0, 22.0, true, !state.login_site.trim().is_empty()).clicked() {
                                            state.draft.site_logins.push(SiteLogin {
                                                site: state.login_site.trim().to_string(),
                                                username: state.login_user.trim().to_string(),
                                                password: state.login_pass.clone(),
                                            });
                                            state.login_site.clear();
                                            state.login_user.clear();
                                            state.login_pass.clear();
                                        }
                                    });
                                    if let Some(idx) = state.selected_login {
                                        if win_button(ui, "Delete Selected", 110.0, 22.0, false, true).clicked() {
                                            if idx < state.draft.site_logins.len() {
                                                state.draft.site_logins.remove(idx);
                                            }
                                            state.selected_login = None;
                                        }
                                    }
                                }

                                OptionsTab::DialUp => {
                                    render_tab_header(ui, "Dial Up / VPN");
                                    ui.add_space(12.0);
                                    ui.label("Velocity automatically uses your active Windows Ethernet, Wi-Fi, or VPN connection for all parallel download threads.");
                                }

                                OptionsTab::Sounds => {
                                    render_tab_header(ui, "Sounds");
                                    ui.add_space(10.0);
                                    ui.checkbox(&mut state.draft.sounds.enabled, "Enable sound notifications");
                                    ui.add_enabled(state.draft.sounds.enabled, egui::Checkbox::new(&mut state.draft.sounds.play_on_complete, "Download complete"));
                                    ui.add_enabled(state.draft.sounds.enabled, egui::Checkbox::new(&mut state.draft.sounds.play_on_error, "Download failed"));
                                }
                            }

                            if let Some(msg) = &state.info_banner {
                                ui.add_space(8.0);
                                ui.label(egui::RichText::new(msg).size(11.2).color(Color32::from_rgb(0, 92, 168)));
                            }
                        });

                    ui.add_space(10.0);
                    // Bottom OK / Help buttons (Screenshots #2 & #3)
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if win_button(ui, "Help", 82.0, 26.0, false, true).clicked() {
                                state.info_banner = Some("Velocity uses 16-connection HTTP Range acceleration & dynamic chunk splitting.".into());
                            }
                            ui.add_space(8.0);
                            if win_button(ui, "OK", 82.0, 26.0, true, true).clicked() {
                                action = OptionsAction::SaveAndClose(state.draft.clone());
                            }
                        });
                    });
                });
        },
    );

    action
}

fn render_tab_header(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        let (irect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        draw_globe_arrow_icon(ui.painter(), irect.center(), 34.0);
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.label(egui::RichText::new(title).size(14.0).strong().color(TEXT_NORMAL));
            });
            let (lrect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
            ui.painter().line_segment(
                [Pos2::new(lrect.left(), lrect.center().y), Pos2::new(lrect.right(), lrect.center().y)],
                Stroke::new(1.0, Color32::from_rgb(132, 132, 132)),
            );
        });
    });
}
