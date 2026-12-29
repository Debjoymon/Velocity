use crate::model::{
    format_eta, format_rate, format_size_3dec, DownloadItem, DownloadStatus, ShutdownMode,
};
use crate::ui::icons::generate_app_icon_rgba;
use crate::ui::theme::{
    draw_crisp_hline, draw_crisp_rect_stroke, draw_crisp_text, draw_crisp_vline, idm_segment_bar,
    win_button, win_green_progress_bar, win_tab_button, IDM_TABLE_SHADE, STATUS_BLUE,
    TEXT_NORMAL, WHITE, WIN_BG,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rounding, ScrollArea, Vec2, ViewportBuilder, ViewportId,
};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressTab {
    Status,
    SpeedLimiter,
    Completion,
}

#[derive(Debug, Clone)]
pub struct ProgressWindowState {
    pub tab: ProgressTab,
    pub show_details: bool,
    pub speed_limit_input: String,
}

impl Default for ProgressWindowState {
    fn default() -> Self {
        Self {
            tab: ProgressTab::Status,
            show_details: true,
            speed_limit_input: "512".to_string(),
        }
    }
}

pub enum ProgressAction {
    Pause(Uuid),
    Resume(Uuid),
    Cancel(Uuid),
    CloseWindow(Uuid),
    UpdateSpeedLimit {
        id: Uuid,
        enabled: bool,
        max_kb_per_sec: u64,
        remember: bool,
    },
    UpdateCompletionOpts {
        id: Uuid,
        open_file: bool,
        open_folder: bool,
        show_dialog: bool,
        exit_app: bool,
        shutdown_mode: ShutdownMode,
    },
}

pub fn render_progress_viewport(
    ctx: &egui::Context,
    item: &DownloadItem,
    wstate: &mut ProgressWindowState,
    actions: &mut Vec<ProgressAction>,
) {
    let vp_id = ViewportId::from_hash_of(("velocity_progress", item.id));
    let height = if wstate.show_details && wstate.tab == ProgressTab::Status {
        445.0
    } else {
        245.0
    };
    let icon = Arc::new(generate_app_icon_rgba());
    let title = item.window_title();
    let id = item.id;

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([565.0, height])
            .with_resizable(false)
            .with_minimize_button(true)
            .with_maximize_button(false)
            .with_icon(icon),
        |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                actions.push(ProgressAction::CloseWindow(id));
                return;
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(WIN_BG)
                        .inner_margin(egui::Margin::symmetric(10.0, 8.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        if win_tab_button(
                            ui,
                            "Download status",
                            wstate.tab == ProgressTab::Status,
                            108.0,
                            22.0,
                        )
                        .clicked()
                        {
                            wstate.tab = ProgressTab::Status;
                        }
                        if win_tab_button(
                            ui,
                            "Speed Limiter",
                            wstate.tab == ProgressTab::SpeedLimiter,
                            86.0,
                            22.0,
                        )
                        .clicked()
                        {
                            wstate.tab = ProgressTab::SpeedLimiter;
                        }
                        if win_tab_button(
                            ui,
                            "Options on completion",
                            wstate.tab == ProgressTab::Completion,
                            134.0,
                            22.0,
                        )
                        .clicked()
                        {
                            wstate.tab = ProgressTab::Completion;
                        }
                    });

                    match wstate.tab {
                        ProgressTab::Status => {
                            let card = egui::Frame::none()
                                .fill(WHITE)
                                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        egui::RichText::new(&item.url)
                                            .size(12.0)
                                            .color(TEXT_NORMAL),
                                    );
                                    ui.add_space(3.0);

                                    let status_str = match &item.status {
                                        DownloadStatus::Connecting => "Connecting...",
                                        DownloadStatus::Downloading => "Receiving data...",
                                        DownloadStatus::Paused => "Paused",
                                        DownloadStatus::Queued => "Queued",
                                        DownloadStatus::Complete => "Download complete",
                                        DownloadStatus::Error(e) => e.as_str(),
                                    };
                                    let status_col = match &item.status {
                                        DownloadStatus::Error(_) => Color32::from_rgb(190, 25, 25),
                                        DownloadStatus::Complete => Color32::from_rgb(16, 124, 16),
                                        _ => STATUS_BLUE,
                                    };

                                    info_row(ui, "Status", status_str, status_col);
                                    ui.add_space(4.0);

                                    let file_sz_txt = item
                                        .total_size
                                        .map(format_size_3dec)
                                        .unwrap_or_else(|| "Unknown".to_string());
                                    info_row(ui, "File size", &file_sz_txt, TEXT_NORMAL);

                                    let dl_txt = match item.total_size {
                                        Some(total) if total > 0 => {
                                            let pct = (item.downloaded as f64 / total as f64 * 100.0)
                                                .min(100.0);
                                            format!(
                                                "{} ( {:.2} % )",
                                                format_size_3dec(item.downloaded),
                                                pct
                                            )
                                        }
                                        _ => format_size_3dec(item.downloaded),
                                    };
                                    info_row(ui, "Downloaded", &dl_txt, TEXT_NORMAL);

                                    let rate_txt = if item.status.is_active() {
                                        format_rate(item.transfer_rate_bps)
                                    } else {
                                        String::new()
                                    };
                                    info_row(ui, "Transfer rate", &rate_txt, TEXT_NORMAL);

                                    let eta_txt = if item.status.is_active() {
                                        item.eta_secs.map(format_eta).unwrap_or_default()
                                    } else {
                                        String::new()
                                    };
                                    info_row(ui, "Time left", &eta_txt, TEXT_NORMAL);

                                    let resume_txt = if item.resume_capable { "Yes" } else { "No" };
                                    ui.horizontal(|ui| {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(190.0, 17.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| ui.label(egui::RichText::new("Resume capability").size(12.0)),
                                        );
                                        ui.label(egui::RichText::new(resume_txt).size(12.0));
                                    });
                                });
                            draw_crisp_rect_stroke(
                                ui.painter(),
                                card.response.rect,
                                Color32::from_rgb(204, 204, 204),
                            );

                            ui.add_space(10.0);
                            win_green_progress_bar(ui, item.percent(), 18.0);
                            ui.add_space(10.0);

                            ui.horizontal(|ui| {
                                let det_label = if wstate.show_details {
                                    "<< Hide details"
                                } else {
                                    "Show details >>"
                                };
                                if win_button(ui, det_label, 146.0, 26.0, false, true).clicked() {
                                    wstate.show_details = !wstate.show_details;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if win_button(ui, "Cancel", 104.0, 26.0, false, true).clicked() {
                                        actions.push(ProgressAction::Cancel(id));
                                    }
                                    ui.add_space(14.0);
                                    if item.status.is_active() {
                                        if win_button(ui, "Pause", 104.0, 26.0, false, true).clicked() {
                                            actions.push(ProgressAction::Pause(id));
                                        }
                                    } else if item.status == DownloadStatus::Complete {
                                        if win_button(ui, "Close", 104.0, 26.0, false, true).clicked() {
                                            actions.push(ProgressAction::CloseWindow(id));
                                        }
                                    } else if win_button(ui, "Resume", 104.0, 26.0, true, true).clicked() {
                                        actions.push(ProgressAction::Resume(id));
                                    }
                                });
                            });

                            if wstate.show_details {
                                ui.add_space(8.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "Start positions and download progress by connections",
                                        )
                                        .size(12.0),
                                    );
                                });
                                ui.add_space(3.0);
                                idm_segment_bar(ui, item.total_size, &item.segments);
                                ui.add_space(6.0);

                                let tbl = egui::Frame::none().fill(IDM_TABLE_SHADE).show(ui, |ui| {
                                    let tw = ui.available_width().floor();
                                    let col_n = 36.0;
                                    let col_dl = 98.0;
                                    let col_info = (tw - col_n - col_dl).max(120.0);

                                    let (hrect, _) = ui.allocate_exact_size(Vec2::new(tw, 21.0), egui::Sense::hover());
                                    ui.painter().rect_filled(hrect, Rounding::ZERO, Color32::from_rgb(245, 245, 245));
                                    draw_crisp_hline(
                                        ui.painter(),
                                        hrect.left(),
                                        hrect.right(),
                                        hrect.bottom() - 1.0,
                                        Color32::from_rgb(180, 180, 180),
                                    );

                                    for (label, x, w) in [
                                        ("N.", hrect.left(), col_n),
                                        ("Downloaded", hrect.left() + col_n, col_dl),
                                        ("Info", hrect.left() + col_n + col_dl, col_info),
                                    ] {
                                        draw_crisp_text(
                                            ui.painter(),
                                            Pos2::new(x + 6.0, hrect.center().y),
                                            Align2::LEFT_CENTER,
                                            label,
                                            FontId::proportional(12.0),
                                            TEXT_NORMAL,
                                        );
                                        draw_crisp_vline(
                                            ui.painter(),
                                            x + w - 1.0,
                                            hrect.top(),
                                            hrect.bottom(),
                                            Color32::from_rgb(198, 198, 198),
                                        );
                                    }

                                    ScrollArea::vertical()
                                        .id_salt(("seg_tbl", id))
                                        .max_height(132.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            let font = FontId::proportional(12.0);
                                            for seg in &item.segments {
                                                let (rrect, _) = ui.allocate_exact_size(
                                                    Vec2::new(tw, 18.0),
                                                    egui::Sense::hover(),
                                                );
                                                let p = ui.painter();
                                                draw_crisp_text(
                                                    p,
                                                    Pos2::new(rrect.left() + 8.0, rrect.center().y),
                                                    Align2::LEFT_CENTER,
                                                    seg.id.to_string(),
                                                    font.clone(),
                                                    TEXT_NORMAL,
                                                );
                                                draw_crisp_text(
                                                    p,
                                                    Pos2::new(rrect.left() + col_n + 6.0, rrect.center().y),
                                                    Align2::LEFT_CENTER,
                                                    format_size_3dec(seg.downloaded),
                                                    font.clone(),
                                                    TEXT_NORMAL,
                                                );
                                                draw_crisp_text(
                                                    p,
                                                    Pos2::new(rrect.left() + col_n + col_dl + 6.0, rrect.center().y),
                                                    Align2::LEFT_CENTER,
                                                    &seg.info,
                                                    font.clone(),
                                                    TEXT_NORMAL,
                                                );
                                            }
                                        });
                                });
                                draw_crisp_rect_stroke(
                                    ui.painter(),
                                    tbl.response.rect,
                                    Color32::from_rgb(142, 142, 142),
                                );
                            }
                        }

                        ProgressTab::SpeedLimiter => {
                            let card = egui::Frame::none()
                                .fill(WHITE)
                                .inner_margin(egui::Margin::same(16.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(145.0);
                                    let mut enabled = item.speed_limit.enabled;
                                    let mut remember = item.speed_limit.remember_for_file;
                                    let mut changed = false;

                                    if ui.checkbox(&mut enabled, "Turn on Speed Limiter").changed() {
                                        changed = true;
                                    }
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Maximum download speed:");
                                        let resp = ui.add_enabled(
                                            enabled,
                                            egui::TextEdit::singleline(&mut wstate.speed_limit_input)
                                                .desired_width(80.0),
                                        );
                                        if resp.changed() {
                                            changed = true;
                                        }
                                        ui.label("KBytes/sec");
                                    });
                                    ui.add_space(8.0);
                                    if ui
                                        .add_enabled(
                                            enabled,
                                            egui::Checkbox::new(
                                                &mut remember,
                                                "Remember settings for this file",
                                            ),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    if changed {
                                        let kb = wstate
                                            .speed_limit_input
                                            .trim()
                                            .parse::<u64>()
                                            .unwrap_or(512)
                                            .max(1);
                                        actions.push(ProgressAction::UpdateSpeedLimit {
                                            id,
                                            enabled,
                                            max_kb_per_sec: kb,
                                            remember,
                                        });
                                    }
                                });
                            draw_crisp_rect_stroke(
                                ui.painter(),
                                card.response.rect,
                                Color32::from_rgb(204, 204, 204),
                            );
                        }

                        ProgressTab::Completion => {
                            let card = egui::Frame::none()
                                .fill(WHITE)
                                .inner_margin(egui::Margin::same(16.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(145.0);
                                    let mut opts = item.completion_opts.clone();
                                    let mut changed = false;

                                    changed |= ui
                                        .checkbox(
                                            &mut opts.show_complete_dialog,
                                            "Show Download Complete dialog",
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(&mut opts.open_file, "Open file when download completes")
                                        .changed();
                                    changed |= ui
                                        .checkbox(
                                            &mut opts.open_folder,
                                            "Open folder when download completes",
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(&mut opts.exit_app, "Exit Velocity when done")
                                        .changed();
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Turn off computer when done:");
                                        egui::ComboBox::from_id_salt(("shutdown", id))
                                            .selected_text(match opts.shutdown_mode {
                                                ShutdownMode::None => "Do nothing",
                                                ShutdownMode::Sleep => "Sleep",
                                                ShutdownMode::Hibernate => "Hibernate",
                                                ShutdownMode::Shutdown => "Shut down",
                                            })
                                            .show_ui(ui, |ui| {
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut opts.shutdown_mode,
                                                        ShutdownMode::None,
                                                        "Do nothing",
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut opts.shutdown_mode,
                                                        ShutdownMode::Sleep,
                                                        "Sleep",
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut opts.shutdown_mode,
                                                        ShutdownMode::Hibernate,
                                                        "Hibernate",
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut opts.shutdown_mode,
                                                        ShutdownMode::Shutdown,
                                                        "Shut down",
                                                    )
                                                    .changed();
                                            });
                                    });

                                    if changed {
                                        actions.push(ProgressAction::UpdateCompletionOpts {
                                            id,
                                            open_file: opts.open_file,
                                            open_folder: opts.open_folder,
                                            show_dialog: opts.show_complete_dialog,
                                            exit_app: opts.exit_app,
                                            shutdown_mode: opts.shutdown_mode,
                                        });
                                    }
                                });
                            draw_crisp_rect_stroke(
                                ui.painter(),
                                card.response.rect,
                                Color32::from_rgb(204, 204, 204),
                            );
                        }
                    }
                });
        },
    );
}

fn info_row(ui: &mut egui::Ui, label: &str, value: &str, value_color: Color32) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(108.0, 17.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new(label).size(12.0).color(TEXT_NORMAL));
            },
        );
        ui.label(egui::RichText::new(value).size(12.0).color(value_color));
    });
}
