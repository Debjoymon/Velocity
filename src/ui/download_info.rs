use crate::model::{detect_category, format_size, AppSettings};
use crate::ui::icon_atlas::{draw_tex_centered, IconAtlas};
use crate::ui::icons::{file_icon_kind_for, generate_app_icon_rgba};
use crate::ui::theme::{draw_crisp_rect_stroke, win_button, win_check_group_box, WHITE, WIN_BG};
use eframe::egui::{self, Color32, Vec2, ViewportBuilder, ViewportId};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct DownloadInfoDialog {
    pub url: String,
    pub final_url: Option<String>,
    pub file_name: String,
    pub category: String,
    pub save_as: String,
    pub remember_path: bool,
    pub category_dir: String,
    pub description: String,
    pub content_length: Option<u64>,
    pub resume_capable: bool,
    pub headers_preview: Vec<(String, String)>,
    pub probing: bool,
    pub probe_error: Option<String>,
    pub show_preview: bool,
    pub show_add_cat: bool,
    pub new_cat_name: String,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub auth_user: Option<String>,
    pub auth_pass: Option<String>,
}

impl DownloadInfoDialog {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        url: String,
        suggested_name: Option<String>,
        settings: &AppSettings,
        referer: Option<String>,
        user_agent: Option<String>,
        cookies: Option<String>,
        auth_user: Option<String>,
        auth_pass: Option<String>,
    ) -> Self {
        let file_name = suggested_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| crate::engine::extract_filename(None, &url));
        let category = detect_category(&file_name, settings);
        let dir = settings.dir_for_category(&category);
        let save_as = dir.join(&file_name).to_string_lossy().to_string();
        let remember_path = *settings
            .save_to
            .remember_category_paths
            .get(&category)
            .unwrap_or(&true);

        Self {
            url,
            final_url: None,
            file_name,
            category,
            save_as,
            remember_path,
            category_dir: dir.to_string_lossy().to_string(),
            description: String::new(),
            content_length: None,
            resume_capable: false,
            headers_preview: Vec::new(),
            probing: true,
            probe_error: None,
            show_preview: false,
            show_add_cat: false,
            new_cat_name: String::new(),
            referer,
            user_agent,
            cookies,
            auth_user,
            auth_pass,
        }
    }

    pub fn apply_probe_result(
        &mut self,
        res: Result<crate::engine::ProbeResult, String>,
        settings: &AppSettings,
    ) {
        self.probing = false;
        match res {
            Ok(probe) => {
                self.probe_error = None;
                self.final_url = Some(probe.final_url);
                self.content_length = probe.content_length;
                self.resume_capable = probe.resume_capable;
                self.headers_preview = probe.headers_preview;
                if !probe.file_name.is_empty() {
                    self.file_name = probe.file_name.clone();
                    let new_cat = detect_category(&self.file_name, settings);
                    self.category = new_cat.clone();
                    let dir = settings.dir_for_category(&new_cat);
                    self.category_dir = dir.to_string_lossy().to_string();
                    self.save_as = dir.join(&self.file_name).to_string_lossy().to_string();
                }
            }
            Err(err) => {
                self.probe_error = Some(err);
            }
        }
    }
}

pub enum DownloadInfoAction {
    None,
    StartNow,
    DownloadLater,
    Cancel,
    AddCustomCategory(String),
}

pub fn render_download_info_viewport(
    ctx: &egui::Context,
    dlg: &mut DownloadInfoDialog,
    settings: &AppSettings,
    icons: &IconAtlas,
) -> DownloadInfoAction {
    let mut action = DownloadInfoAction::None;
    let vp_id = ViewportId::from_hash_of("velocity_download_file_info");
    let icon = Arc::new(generate_app_icon_rgba());

    ctx.show_viewport_immediate(
        vp_id,
        ViewportBuilder::default()
            .with_title("Download File Info")
            .with_inner_size([560.0, if dlg.show_preview { 390.0 } else { 255.0 }])
            .with_resizable(false)
            .with_minimize_button(true)
            .with_maximize_button(false)
            .with_icon(icon),
        |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested()) {
                action = DownloadInfoAction::Cancel;
                return;
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(WIN_BG)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0)),
                )
                .show(ctx, |ui| {
                    let categories = settings.all_categories();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let form_w = 420.0;
                            ui.set_width(form_w);
                            let label_w = 72.0;

                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(label_w, 22.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label("URL"),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut dlg.url)
                                        .desired_width(form_w - label_w - 8.0)
                                        .frame(true),
                                );
                            });

                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(label_w, 22.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label("Category"),
                                );
                                let prev_cat = dlg.category.clone();
                                egui::ComboBox::from_id_salt("dfi_category")
                                    .selected_text(&dlg.category)
                                    .width(196.0)
                                    .show_ui(ui, |ui| {
                                        for c in &categories {
                                            ui.selectable_value(&mut dlg.category, c.clone(), c);
                                        }
                                    });
                                if dlg.category != prev_cat {
                                    let dir = settings.dir_for_category(&dlg.category);
                                    dlg.category_dir = dir.to_string_lossy().to_string();
                                    let fname = PathBuf::from(&dlg.save_as)
                                        .file_name()
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_else(|| dlg.file_name.clone());
                                    dlg.save_as = dir.join(fname).to_string_lossy().to_string();
                                    dlg.remember_path = *settings
                                        .save_to
                                        .remember_category_paths
                                        .get(&dlg.category)
                                        .unwrap_or(&true);
                                }
                                if win_button(ui, "+", 24.0, 22.0, false, true).clicked() {
                                    dlg.show_add_cat = !dlg.show_add_cat;
                                }
                                if dlg.show_add_cat {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut dlg.new_cat_name)
                                            .desired_width(82.0)
                                            .hint_text("Name"),
                                    );
                                    if win_button(
                                        ui,
                                        "Add",
                                        38.0,
                                        22.0,
                                        false,
                                        !dlg.new_cat_name.trim().is_empty(),
                                    )
                                    .clicked()
                                    {
                                        let name = dlg.new_cat_name.trim().to_string();
                                        dlg.category = name.clone();
                                        dlg.new_cat_name.clear();
                                        dlg.show_add_cat = false;
                                        action = DownloadInfoAction::AddCustomCategory(name);
                                    }
                                }
                            });

                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(label_w, 22.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label("Save As"),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut dlg.save_as)
                                        .desired_width(form_w - label_w - 40.0),
                                );
                                if win_button(ui, "...", 28.0, 22.0, false, true).clicked() {
                                    let current = PathBuf::from(&dlg.save_as);
                                    let mut picker = rfd::FileDialog::new();
                                    if let Some(parent) = current.parent() {
                                        picker = picker.set_directory(parent);
                                    }
                                    picker = picker.set_file_name(&dlg.file_name);
                                    if let Some(path) = picker.save_file() {
                                        dlg.save_as = path.to_string_lossy().to_string();
                                        if let Some(parent) = path.parent() {
                                            dlg.category_dir = parent.to_string_lossy().to_string();
                                        }
                                        if let Some(name) = path.file_name() {
                                            dlg.file_name = name.to_string_lossy().to_string();
                                        }
                                    }
                                }
                            });

                            ui.add_space(4.0);

                            let cb_title =
                                format!("Remember this path for \"{}\" category", dlg.category);
                            ui.horizontal(|ui| {
                                ui.add_space(label_w + 4.0);
                                ui.allocate_ui(Vec2::new(form_w - label_w - 8.0, 56.0), |ui| {
                                    win_check_group_box(
                                        ui,
                                        &mut dlg.remember_path,
                                        &cb_title,
                                        |ui, enabled| {
                                            ui.add_enabled(
                                                enabled,
                                                egui::TextEdit::singleline(&mut dlg.category_dir)
                                                    .desired_width(ui.available_width() - 4.0),
                                            );
                                        },
                                    );
                                });
                            });

                            ui.add_space(6.0);

                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(label_w, 22.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| ui.label("Description"),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut dlg.description)
                                        .desired_width(form_w - label_w - 8.0),
                                );
                            });
                        });

                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.add_space(20.0);
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
                            draw_tex_centered(
                                ui.painter(),
                                icon_rect.center(),
                                icons.file_48(file_icon_kind_for(&dlg.file_name)),
                            );
                            ui.add_space(6.0);
                            let size_label = if dlg.probing {
                                "Fetching...".to_string()
                            } else if let Some(sz) = dlg.content_length {
                                format_size(sz)
                            } else {
                                "Unknown".to_string()
                            };
                            ui.label(egui::RichText::new(size_label).size(12.0));
                            ui.add_space(10.0);
                            if win_button(ui, "Preview", 86.0, 24.0, false, true).clicked() {
                                dlg.show_preview = !dlg.show_preview;
                            }
                        });
                    });

                    if let Some(err) = &dlg.probe_error {
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!("Note: {err}"))
                                .size(11.0)
                                .color(Color32::from_rgb(175, 45, 45)),
                        );
                    }

                    if dlg.show_preview {
                        ui.add_space(6.0);
                        let outer = egui::Frame::none()
                            .fill(WHITE)
                            .inner_margin(egui::Margin::same(6.0))
                            .show(ui, |ui| {
                                ui.label(format!(
                                    "Resume capability: {}",
                                    if dlg.resume_capable {
                                        "Yes"
                                    } else {
                                        "Unknown / No"
                                    }
                                ));
                                egui::ScrollArea::vertical().max_height(88.0).show(ui, |ui| {
                                    for (k, v) in &dlg.headers_preview {
                                        ui.label(
                                            egui::RichText::new(format!("{k}: {v}")).size(11.0),
                                        );
                                    }
                                });
                            });
                        draw_crisp_rect_stroke(
                            ui.painter(),
                            outer.response.rect,
                            Color32::from_rgb(190, 190, 190),
                        );
                    }

                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.add_space(76.0);
                        if win_button(ui, "Download Later", 118.0, 26.0, false, true).clicked() {
                            action = DownloadInfoAction::DownloadLater;
                        }
                        ui.add_space(8.0);
                        if win_button(ui, "Start Download", 118.0, 26.0, true, true).clicked() {
                            action = DownloadInfoAction::StartNow;
                        }
                        ui.add_space(8.0);
                        if win_button(ui, "Cancel", 104.0, 26.0, false, true).clicked() {
                            action = DownloadInfoAction::Cancel;
                        }
                    });
                });
        },
    );

    action
}
