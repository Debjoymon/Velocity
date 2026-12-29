use crate::model::{format_size, DownloadItem, SchedulerSettings};
use crate::ui::icon_atlas::{draw_tex_centered, IconAtlas};
use crate::ui::icons::{file_icon_kind_for, generate_app_icon_rgba};
use crate::ui::theme::{draw_crisp_rect_stroke, win_button, win_group_box, WHITE, WIN_BG};
use eframe::egui::{self, Color32, Stroke, Vec2, ViewportBuilder, ViewportId};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AddUrlDialog {
    pub url: String,
    pub use_auth: bool,
    pub login: String,
    pub password: String,
}

pub enum AddUrlAction {
    None,
    Submit {
        url: String,
        auth_user: Option<String>,
        auth_pass: Option<String>,
    },
    Cancel,
}

pub fn render_add_url_viewport(ctx: &egui::Context, dlg: &mut AddUrlDialog) -> AddUrlAction {
    let mut action = AddUrlAction::None;
    let vp_id = ViewportId::from_hash_of("velocity_add_url");
    let icon = Arc::new(generate_app_icon_rgba());

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Enter new address to download")
            .with_inner_size([490.0, if dlg.use_auth { 188.0 } else { 118.0 }])
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_icon(icon),
        |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = AddUrlAction::Cancel;
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(WIN_BG).inner_margin(egui::Margin::same(12.0)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Address:");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut dlg.url)
                                .desired_width(300.0)
                                .hint_text("https://..."),
                        );
                        if resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && !dlg.url.trim().is_empty()
                        {
                            action = AddUrlAction::Submit {
                                url: dlg.url.trim().to_string(),
                                auth_user: dlg.use_auth.then(|| dlg.login.clone()),
                                auth_pass: dlg.use_auth.then(|| dlg.password.clone()),
                            };
                        }
                        if win_button(
                            ui,
                            "OK",
                            76.0,
                            24.0,
                            true,
                            dlg.url.trim().starts_with("http"),
                        )
                        .clicked()
                        {
                            action = AddUrlAction::Submit {
                                url: dlg.url.trim().to_string(),
                                auth_user: dlg.use_auth.then(|| dlg.login.clone()),
                                auth_pass: dlg.use_auth.then(|| dlg.password.clone()),
                            };
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut dlg.use_auth, "Use authorization");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if win_button(ui, "Cancel", 76.0, 24.0, false, true).clicked() {
                                action = AddUrlAction::Cancel;
                            }
                        });
                    });
                    if dlg.use_auth {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Login:");
                            ui.add(egui::TextEdit::singleline(&mut dlg.login).desired_width(140.0));
                            ui.label("Password:");
                            ui.add(
                                egui::TextEdit::singleline(&mut dlg.password)
                                    .password(true)
                                    .desired_width(140.0),
                            );
                        });
                    }
                });
        },
    );
    action
}

pub enum CompleteAction {
    None,
    OpenFile(Uuid),
    OpenFolder(Uuid),
    Close(Uuid),
}

pub fn render_complete_viewport(
    ctx: &egui::Context,
    item: &DownloadItem,
    icons: &IconAtlas,
) -> CompleteAction {
    let mut action = CompleteAction::None;
    let vp_id = ViewportId::from_hash_of(("velocity_complete", item.id));
    let icon = Arc::new(generate_app_icon_rgba());

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Download complete")
            .with_inner_size([440.0, 178.0])
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_icon(icon),
        |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = CompleteAction::Close(item.id);
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(WIN_BG).inner_margin(egui::Margin::same(14.0)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (irect, _) =
                            ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
                        draw_tex_centered(
                            ui.painter(),
                            irect.center(),
                            icons.file_48(file_icon_kind_for(&item.file_name)),
                        );
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Download complete!").strong());
                            ui.label(format!("Downloaded {}", format_size(item.downloaded)));
                            ui.label(
                                egui::RichText::new(item.save_path.to_string_lossy().to_string())
                                    .size(11.0),
                            );
                        });
                    });
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if win_button(ui, "Open", 98.0, 26.0, true, true).clicked() {
                            action = CompleteAction::OpenFile(item.id);
                        }
                        ui.add_space(8.0);
                        if win_button(ui, "Open Folder", 110.0, 26.0, false, true).clicked() {
                            action = CompleteAction::OpenFolder(item.id);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if win_button(ui, "Close", 92.0, 26.0, false, true).clicked() {
                                action = CompleteAction::Close(item.id);
                            }
                        });
                    });
                });
        },
    );
    action
}

pub enum SchedulerAction {
    None,
    Save(SchedulerSettings),
    StartQueue(String),
    StopQueue(String),
    Close,
}

pub fn render_scheduler_viewport(
    ctx: &egui::Context,
    draft: &mut SchedulerSettings,
) -> SchedulerAction {
    let mut action = SchedulerAction::None;
    let vp_id = ViewportId::from_hash_of("velocity_scheduler");
    let icon = Arc::new(generate_app_icon_rgba());

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Scheduler")
            .with_inner_size([430.0, 270.0])
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_icon(icon),
        |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = SchedulerAction::Close;
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(WIN_BG).inner_margin(egui::Margin::same(14.0)))
                .show(ctx, |ui| {
                    win_group_box(ui, "Main Download Queue", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Download at the same time:");
                            egui::ComboBox::from_id_salt("sched_conc")
                                .selected_text(draft.max_concurrent.to_string())
                                .width(64.0)
                                .show_ui(ui, |ui| {
                                    for n in [1usize, 2, 3, 4, 6, 8] {
                                        ui.selectable_value(&mut draft.max_concurrent, n, n.to_string());
                                    }
                                });
                            ui.label("files");
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut draft.start_enabled, "Start queue at (HH:MM):");
                            ui.add_enabled(
                                draft.start_enabled,
                                egui::TextEdit::singleline(&mut draft.start_time).desired_width(60.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut draft.stop_enabled, "Stop queue at (HH:MM):");
                            ui.add_enabled(
                                draft.stop_enabled,
                                egui::TextEdit::singleline(&mut draft.stop_time).desired_width(60.0),
                            );
                        });
                    });

                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if win_button(ui, "Start now", 92.0, 26.0, false, true).clicked() {
                            action = SchedulerAction::StartQueue("Main Download Queue".into());
                        }
                        ui.add_space(6.0);
                        if win_button(ui, "Stop", 74.0, 26.0, false, true).clicked() {
                            action = SchedulerAction::StopQueue("Main Download Queue".into());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if win_button(ui, "Close", 78.0, 26.0, false, true).clicked() {
                                action = SchedulerAction::Close;
                            }
                            ui.add_space(6.0);
                            if win_button(ui, "Apply", 78.0, 26.0, true, true).clicked() {
                                action = SchedulerAction::Save(draft.clone());
                            }
                        });
                    });
                });
        },
    );
    action
}

pub fn render_info_modal(
    ctx: &egui::Context,
    title: &str,
    body: &str,
    icons: &IconAtlas,
) -> bool {
    let mut close = false;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(WIN_BG)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(160, 160, 160))),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (irect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                draw_tex_centered(ui.painter(), irect.center(), &icons.options_header);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Velocity 1.0").size(14.0).strong());
                    ui.label(
                        egui::RichText::new("High-Speed Multi-Connection Download Manager")
                            .size(12.0),
                    );
                });
            });
            ui.add_space(10.0);
            let card = egui::Frame::none()
                .fill(WHITE)
                .inner_margin(egui::Margin::same(10.0))
                .show(ui, |ui| {
                    ui.set_min_width(300.0);
                    ui.label(body);
                });
            draw_crisp_rect_stroke(
                ui.painter(),
                card.response.rect,
                Color32::from_rgb(200, 200, 200),
            );
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if win_button(ui, "OK", 76.0, 24.0, true, true).clicked() {
                    close = true;
                }
            });
        });
    close
}
