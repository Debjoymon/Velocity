use crate::model::{format_eta, format_rate, format_size, DownloadItem, DownloadStatus};
use crate::ui::icon_atlas::{draw_tex_centered, draw_tex_crisp, IconAtlas};
use crate::ui::icons::{file_icon_kind_for, ToolbarIcon};
use crate::ui::theme::{
    draw_crisp_hline, draw_crisp_rect_stroke, draw_crisp_text, draw_crisp_vline,
    draw_dotted_hline, draw_dotted_vline, BORDER_LIGHT, TEXT_MUTED, TEXT_NORMAL, TOOLBAR_BG,
    WHITE, WIN_BG, WIN_BLUE_BG, WIN_SELECT_BG,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Rounding, ScrollArea, Sense, Stroke, TextureHandle,
    Vec2,
};
use uuid::Uuid;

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

pub enum MainWindowAction {
    OpenAddUrl,
    ResumeSelected,
    StopSelected,
    StopAll,
    DeleteSelected { delete_file: bool },
    DeleteCompleted,
    OpenOptions,
    OpenScheduler,
    StartQueue(String),
    StopQueue(String),
    OpenTellAFriend,
    OpenAbout,
    OpenProgress(Uuid),
    OpenFile(Uuid),
    OpenFolder(Uuid),
    Redownload(Uuid),
    CopyUrl(Uuid),
    ToggleCategories(bool),
    ExitApp,
    ExportList,
}

pub struct MainWindowState {
    pub show_categories: bool,
    pub filter: SidebarFilter,
    pub all_expanded: bool,
    pub unfinished_expanded: bool,
    pub finished_expanded: bool,
    pub queues_expanded: bool,
    pub selected_id: Option<Uuid>,
    pub sort_col: SortColumn,
    pub sort_asc: bool,
}

impl Default for MainWindowState {
    fn default() -> Self {
        Self {
            show_categories: true,
            filter: SidebarFilter::All,
            all_expanded: true,
            unfinished_expanded: false,
            finished_expanded: false,
            queues_expanded: false,
            selected_id: None,
            sort_col: SortColumn::LastTry,
            sort_asc: false,
        }
    }
}

pub fn render_main_window(
    ctx: &egui::Context,
    state: &mut MainWindowState,
    downloads: &[DownloadItem],
    icons: &IconAtlas,
    actions: &mut Vec<MainWindowAction>,
) {
    let selected_item = state
        .selected_id
        .and_then(|id| downloads.iter().find(|d| d.id == id));
    let can_resume = selected_item
        .map(|d| {
            matches!(
                d.status,
                DownloadStatus::Paused | DownloadStatus::Queued | DownloadStatus::Error(_)
            )
        })
        .unwrap_or(false);
    let can_stop = selected_item.map(|d| d.status.is_active()).unwrap_or(false);
    let any_active = downloads.iter().any(|d| d.status.is_active());
    let can_delete = selected_item.is_some();
    let any_completed = downloads.iter().any(|d| d.status == DownloadStatus::Complete);

    // 1. Classic clean white Windows Menu Bar
    egui::TopBottomPanel::top("menu_bar")
        .exact_height(22.0)
        .frame(
            egui::Frame::none()
                .fill(WHITE)
                .inner_margin(egui::Margin::symmetric(4.0, 1.0)),
        )
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            egui::menu::bar(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);

                ui.menu_button("Tasks", |ui| {
                    if ui.button("Add new download...").clicked() {
                        actions.push(MainWindowAction::OpenAddUrl);
                        ui.close_menu();
                    }
                    if ui.button("Export download list...").clicked() {
                        actions.push(MainWindowAction::ExportList);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        actions.push(MainWindowAction::ExitApp);
                        ui.close_menu();
                    }
                });
                ui.menu_button("File", |ui| {
                    if ui.add_enabled(can_resume, egui::Button::new("Resume")).clicked() {
                        actions.push(MainWindowAction::ResumeSelected);
                        ui.close_menu();
                    }
                    if ui.add_enabled(can_stop, egui::Button::new("Stop")).clicked() {
                        actions.push(MainWindowAction::StopSelected);
                        ui.close_menu();
                    }
                    if ui.add_enabled(can_delete, egui::Button::new("Remove")).clicked() {
                        actions.push(MainWindowAction::DeleteSelected { delete_file: false });
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(can_delete, egui::Button::new("Remove with file"))
                        .clicked()
                    {
                        actions.push(MainWindowAction::DeleteSelected { delete_file: true });
                        ui.close_menu();
                    }
                    if let Some(item) = selected_item {
                        ui.separator();
                        if ui.button("Open file").clicked() {
                            actions.push(MainWindowAction::OpenFile(item.id));
                            ui.close_menu();
                        }
                        if ui.button("Open folder").clicked() {
                            actions.push(MainWindowAction::OpenFolder(item.id));
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Downloads", |ui| {
                    if ui.add_enabled(any_active, egui::Button::new("Stop All")).clicked() {
                        actions.push(MainWindowAction::StopAll);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(any_completed, egui::Button::new("Delete All Completed"))
                        .clicked()
                    {
                        actions.push(MainWindowAction::DeleteCompleted);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Scheduler...").clicked() {
                        actions.push(MainWindowAction::OpenScheduler);
                        ui.close_menu();
                    }
                    if ui.button("Start Main Queue").clicked() {
                        actions.push(MainWindowAction::StartQueue("Main Download Queue".into()));
                        ui.close_menu();
                    }
                    if ui.button("Stop Main Queue").clicked() {
                        actions.push(MainWindowAction::StopQueue("Main Download Queue".into()));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Options...").clicked() {
                        actions.push(MainWindowAction::OpenOptions);
                        ui.close_menu();
                    }
                });
                ui.menu_button("View", |ui| {
                    let mut show_cat = state.show_categories;
                    if ui.checkbox(&mut show_cat, "Hide categories").changed() {
                        actions.push(MainWindowAction::ToggleCategories(!show_cat));
                        ui.close_menu();
                    }
                    if ui.button("Show Categories panel").clicked() {
                        actions.push(MainWindowAction::ToggleCategories(true));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Arrange by File Name").clicked() {
                        state.sort_col = SortColumn::FileName;
                        ui.close_menu();
                    }
                    if ui.button("Arrange by Size").clicked() {
                        state.sort_col = SortColumn::Size;
                        ui.close_menu();
                    }
                    if ui.button("Arrange by Status").clicked() {
                        state.sort_col = SortColumn::Status;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("About Velocity...").clicked() {
                        actions.push(MainWindowAction::OpenAbout);
                        ui.close_menu();
                    }
                    if ui.button("Tell a Friend...").clicked() {
                        actions.push(MainWindowAction::OpenTellAFriend);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Registration", |ui| {
                    ui.label("Velocity Personal Edition (Licensed)");
                    ui.label("Free & open for personal use.");
                });
            });
            draw_crisp_hline(
                ui.painter(),
                rect.left() - 4.0,
                rect.right() + 4.0,
                rect.bottom(),
                BORDER_LIGHT,
            );
        });

    // 2. Classic Crisp IDM Toolbar (4x supersampled icons blitted 1:1)
    egui::TopBottomPanel::top("toolbar")
        .exact_height(72.0)
        .frame(
            egui::Frame::none()
                .fill(TOOLBAR_BG)
                .inner_margin(egui::Margin::symmetric(6.0, 4.0)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;

                if toolbar_button(ui, "Add URL", icons.toolbar(ToolbarIcon::AddUrl, true), true, 62.0, false).clicked() {
                    actions.push(MainWindowAction::OpenAddUrl);
                }
                if toolbar_button(ui, "Resume", icons.toolbar(ToolbarIcon::Resume, can_resume), can_resume, 60.0, false).clicked() {
                    actions.push(MainWindowAction::ResumeSelected);
                }
                if toolbar_button(ui, "Stop", icons.toolbar(ToolbarIcon::Stop, can_stop), can_stop, 54.0, false).clicked() {
                    actions.push(MainWindowAction::StopSelected);
                }
                if toolbar_button(ui, "Stop All", icons.toolbar(ToolbarIcon::StopAll, any_active), any_active, 60.0, false).clicked() {
                    actions.push(MainWindowAction::StopAll);
                }
                if toolbar_button(ui, "Delete", icons.toolbar(ToolbarIcon::Delete, can_delete), can_delete, 56.0, false).clicked() {
                    actions.push(MainWindowAction::DeleteSelected { delete_file: false });
                }
                if toolbar_button(
                    ui,
                    "Delete Co...",
                    icons.toolbar(ToolbarIcon::DeleteCompleted, any_completed),
                    any_completed,
                    72.0,
                    false,
                )
                .clicked()
                {
                    actions.push(MainWindowAction::DeleteCompleted);
                }
                if toolbar_button(ui, "Options", icons.toolbar(ToolbarIcon::Options, true), true, 60.0, false).clicked() {
                    actions.push(MainWindowAction::OpenOptions);
                }
                if toolbar_button(ui, "Scheduler", icons.toolbar(ToolbarIcon::Scheduler, true), true, 66.0, false).clicked() {
                    actions.push(MainWindowAction::OpenScheduler);
                }

                let start_q_resp = toolbar_button(
                    ui,
                    "Start Qu...",
                    icons.toolbar(ToolbarIcon::StartQueue, true),
                    true,
                    72.0,
                    true,
                );
                if start_q_resp.clicked() {
                    actions.push(MainWindowAction::StartQueue("Main Download Queue".into()));
                }
                start_q_resp.context_menu(|ui| {
                    if ui.button("Main Download Queue").clicked() {
                        actions.push(MainWindowAction::StartQueue("Main Download Queue".into()));
                        ui.close_menu();
                    }
                    if ui.button("Synchronization Queue").clicked() {
                        actions.push(MainWindowAction::StartQueue("Synchronization Queue".into()));
                        ui.close_menu();
                    }
                });

                let stop_q_resp = toolbar_button(
                    ui,
                    "Stop Qu...",
                    icons.toolbar(ToolbarIcon::StopQueue, true),
                    true,
                    72.0,
                    true,
                );
                if stop_q_resp.clicked() {
                    actions.push(MainWindowAction::StopQueue("Main Download Queue".into()));
                }
                stop_q_resp.context_menu(|ui| {
                    if ui.button("Main Download Queue").clicked() {
                        actions.push(MainWindowAction::StopQueue("Main Download Queue".into()));
                        ui.close_menu();
                    }
                    if ui.button("Synchronization Queue").clicked() {
                        actions.push(MainWindowAction::StopQueue("Synchronization Queue".into()));
                        ui.close_menu();
                    }
                });

                if toolbar_button(
                    ui,
                    "Tell a Friend",
                    icons.toolbar(ToolbarIcon::TellAFriend, true),
                    true,
                    78.0,
                    false,
                )
                .clicked()
                {
                    actions.push(MainWindowAction::OpenTellAFriend);
                }
            });
            draw_crisp_hline(
                ui.painter(),
                panel_rect.left() - 6.0,
                panel_rect.right() + 6.0,
                panel_rect.bottom() + 3.0,
                Color32::from_rgb(206, 206, 206),
            );
        });

    // 3. Left Categories Tree Panel with classic dotted connector lines
    if state.show_categories {
        egui::SidePanel::left("categories_panel")
            .default_width(142.0)
            .min_width(124.0)
            .max_width(220.0)
            .resizable(true)
            .frame(egui::Frame::none().fill(WIN_BG).inner_margin(egui::Margin::same(6.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (lrect, _) = ui.allocate_exact_size(Vec2::new(80.0, 18.0), Sense::hover());
                    draw_crisp_text(
                        ui.painter(),
                        Pos2::new(lrect.left(), lrect.center().y),
                        Align2::LEFT_CENTER,
                        "Categories",
                        FontId::proportional(12.0),
                        TEXT_NORMAL,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (xrect, xresp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                        let col = if xresp.hovered() {
                            Color32::from_rgb(190, 40, 40)
                        } else {
                            Color32::from_rgb(35, 35, 35)
                        };
                        let cx = xrect.center().x.round();
                        let cy = xrect.center().y.round();
                        let p = ui.painter();
                        p.line_segment(
                            [Pos2::new(cx - 4.0, cy - 4.0), Pos2::new(cx + 4.0, cy + 4.0)],
                            Stroke::new(1.5_f32, col),
                        );
                        p.line_segment(
                            [Pos2::new(cx + 4.0, cy - 4.0), Pos2::new(cx - 4.0, cy + 4.0)],
                            Stroke::new(1.5_f32, col),
                        );
                        if xresp.clicked() {
                            state.show_categories = false;
                        }
                    });
                });

                let outer = egui::Frame::none()
                    .fill(WHITE)
                    .inner_margin(egui::Margin::same(4.0))
                    .show(ui, |ui| {
                        ui.set_min_height(ui.available_height());
                        ScrollArea::vertical().id_salt("cat_tree").show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;

                            let dot_col = Color32::from_rgb(156, 156, 156);

                            // All Downloads
                            if tree_row(
                                ui,
                                0,
                                Some(&mut state.all_expanded),
                                "All Downloads",
                                state.filter == SidebarFilter::All,
                                &icons.folder,
                                dot_col,
                            ) {
                                state.filter = SidebarFilter::All;
                            }
                            if state.all_expanded {
                                let entries = [
                                    ("Compressed", &icons.tree_compressed),
                                    ("Documents", &icons.tree_documents),
                                    ("Music", &icons.tree_music),
                                    ("Programs", &icons.tree_programs),
                                    ("Video", &icons.tree_video),
                                ];
                                for (cat, tex) in entries {
                                    let f = SidebarFilter::Category(cat.to_string());
                                    if tree_row(ui, 1, None, cat, state.filter == f, tex, dot_col) {
                                        state.filter = f;
                                    }
                                }
                            }

                            // Unfinished
                            if tree_row(
                                ui,
                                0,
                                Some(&mut state.unfinished_expanded),
                                "Unfinished",
                                state.filter == SidebarFilter::Unfinished,
                                &icons.folder_unfinished,
                                dot_col,
                            ) {
                                state.filter = SidebarFilter::Unfinished;
                            }
                            if state.unfinished_expanded {
                                for cat in ["Compressed", "Documents", "Music", "Programs", "Video"] {
                                    let f = SidebarFilter::UnfinishedCategory(cat.to_string());
                                    if tree_row(
                                        ui,
                                        1,
                                        None,
                                        cat,
                                        state.filter == f,
                                        &icons.folder,
                                        dot_col,
                                    ) {
                                        state.filter = f;
                                    }
                                }
                            }

                            // Finished
                            if tree_row(
                                ui,
                                0,
                                Some(&mut state.finished_expanded),
                                "Finished",
                                state.filter == SidebarFilter::Finished,
                                &icons.folder_finished,
                                dot_col,
                            ) {
                                state.filter = SidebarFilter::Finished;
                            }
                            if state.finished_expanded {
                                for cat in ["Compressed", "Documents", "Music", "Programs", "Video"] {
                                    let f = SidebarFilter::FinishedCategory(cat.to_string());
                                    if tree_row(
                                        ui,
                                        1,
                                        None,
                                        cat,
                                        state.filter == f,
                                        &icons.folder,
                                        dot_col,
                                    ) {
                                        state.filter = f;
                                    }
                                }
                            }

                            // Grabber projects
                            if tree_row(
                                ui,
                                0,
                                None,
                                "Grabber projects",
                                state.filter == SidebarFilter::Grabber,
                                &icons.tree_grabber,
                                dot_col,
                            ) {
                                state.filter = SidebarFilter::Grabber;
                            }

                            // Queues
                            if tree_row(
                                ui,
                                0,
                                Some(&mut state.queues_expanded),
                                "Queues",
                                matches!(state.filter, SidebarFilter::Queue(_)),
                                &icons.tree_queues,
                                dot_col,
                            ) {
                                state.filter = SidebarFilter::Queue("Main Download Queue".into());
                            }
                            if state.queues_expanded {
                                for q in ["Main Download Queue", "Synchronization Queue"] {
                                    let f = SidebarFilter::Queue(q.to_string());
                                    if tree_row(
                                        ui,
                                        1,
                                        None,
                                        q,
                                        state.filter == f,
                                        &icons.folder,
                                        dot_col,
                                    ) {
                                        state.filter = f;
                                    }
                                }
                            }
                        });
                    });
                draw_crisp_rect_stroke(ui.painter(), outer.response.rect, Color32::from_rgb(172, 172, 172));
            });
    }

    // 4. Right Main Download Table
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(WIN_BG).inner_margin(egui::Margin {
            left: 0.0,
            right: 6.0,
            top: 6.0,
            bottom: 6.0,
        }))
        .show(ctx, |ui| {
            let outer = egui::Frame::none().fill(WHITE).show(ui, |ui| {
                let mut filtered: Vec<&DownloadItem> = downloads
                    .iter()
                    .filter(|d| matches_filter(d, &state.filter))
                    .collect();

                filtered.sort_by(|a, b| {
                    let ord = match state.sort_col {
                        SortColumn::FileName => {
                            a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase())
                        }
                        SortColumn::Size => a.total_size.unwrap_or(0).cmp(&b.total_size.unwrap_or(0)),
                        SortColumn::Status => a
                            .status
                            .display_text(a.downloaded, a.total_size)
                            .cmp(&b.status.display_text(b.downloaded, b.total_size)),
                        SortColumn::TimeLeft => a
                            .eta_secs
                            .unwrap_or(u64::MAX)
                            .cmp(&b.eta_secs.unwrap_or(u64::MAX)),
                        SortColumn::Rate => a
                            .transfer_rate_bps
                            .partial_cmp(&b.transfer_rate_bps)
                            .unwrap_or(std::cmp::Ordering::Equal),
                        SortColumn::LastTry => a.last_try.cmp(&b.last_try),
                        SortColumn::Description => a.description.cmp(&b.description),
                    };
                    if state.sort_asc {
                        ord
                    } else {
                        ord.reverse()
                    }
                });

                let total_w = ui.available_width().floor();
                let col_q = 26.0;
                let col_size = 76.0;
                let col_status = 74.0;
                let col_eta = 82.0;
                let col_rate = 92.0;
                let col_last = 82.0;
                let fixed = col_q + col_size + col_status + col_eta + col_rate + col_last;
                let col_name = ((total_w - fixed) * 0.56).floor().max(160.0);
                let col_desc = (total_w - fixed - col_name).max(100.0);

                // Crisp table header row
                let hdr_h = 22.0;
                let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, hdr_h), Sense::hover());
                let p = ui.painter();
                p.rect_filled(hdr_rect, Rounding::ZERO, Color32::from_rgb(252, 252, 252));
                draw_crisp_hline(
                    p,
                    hdr_rect.left(),
                    hdr_rect.right(),
                    hdr_rect.bottom() - 1.0,
                    Color32::from_rgb(216, 216, 216),
                );

                let cols: [(&str, f32, Option<SortColumn>); 8] = [
                    ("File Name", col_name, Some(SortColumn::FileName)),
                    ("Q", col_q, None),
                    ("Size", col_size, Some(SortColumn::Size)),
                    ("Status", col_status, Some(SortColumn::Status)),
                    ("Time left", col_eta, Some(SortColumn::TimeLeft)),
                    ("Transfer rate", col_rate, Some(SortColumn::Rate)),
                    ("Last Try...", col_last, Some(SortColumn::LastTry)),
                    ("Description", col_desc, Some(SortColumn::Description)),
                ];

                let mut x = hdr_rect.left().floor();
                for (title, w, sort_opt) in cols {
                    let crect = Rect::from_min_size(Pos2::new(x, hdr_rect.top()), Vec2::new(w, hdr_h));
                    let resp = ui.interact(crect, ui.id().with(("hdr", title)), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(crect, Rounding::ZERO, WIN_BLUE_BG);
                    }
                    draw_crisp_text(
                        ui.painter(),
                        Pos2::new(crect.left() + 6.0, crect.center().y),
                        Align2::LEFT_CENTER,
                        title,
                        FontId::proportional(12.0),
                        Color32::from_rgb(48, 48, 48),
                    );
                    draw_crisp_vline(
                        ui.painter(),
                        crect.right() - 1.0,
                        crect.top() + 2.0,
                        crect.bottom() - 2.0,
                        Color32::from_rgb(226, 226, 226),
                    );
                    if resp.clicked() {
                        if let Some(sc) = sort_opt {
                            if state.sort_col == sc {
                                state.sort_asc = !state.sort_asc;
                            } else {
                                state.sort_col = sc;
                                state.sort_asc = true;
                            }
                        }
                    }
                    x += w;
                }

                // Body rows
                ScrollArea::vertical()
                    .id_salt("downloads_table_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(
                                        "No downloads in this category yet. Click 'Add URL' to start a fast parallel download.",
                                    )
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                                );
                            });
                            return;
                        }

                        let row_h = 20.0;
                        let font = FontId::proportional(12.0);
                        for item in filtered {
                            let (row_rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width().max(total_w), row_h),
                                Sense::click(),
                            );
                            let is_sel = state.selected_id == Some(item.id);
                            if is_sel {
                                ui.painter().rect_filled(row_rect, Rounding::ZERO, WIN_SELECT_BG);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    Rounding::ZERO,
                                    Color32::from_rgb(242, 248, 255),
                                );
                            }
                            draw_crisp_hline(
                                ui.painter(),
                                row_rect.left(),
                                row_rect.right(),
                                row_rect.bottom() - 1.0,
                                Color32::from_rgb(238, 238, 238),
                            );

                            let mut cx = row_rect.left().floor();

                            // 1. File Name + crisp 16x16 icon
                            let ftex = icons.file_16(file_icon_kind_for(&item.file_name));
                            draw_tex_crisp(
                                ui.painter(),
                                Pos2::new(cx + 4.0, row_rect.top() + 2.0),
                                ftex,
                            );
                            let name_clip = Rect::from_min_size(
                                Pos2::new(cx + 24.0, row_rect.top()),
                                Vec2::new((col_name - 28.0).max(10.0), row_h),
                            );
                            draw_crisp_text(
                                &ui.painter().with_clip_rect(name_clip),
                                Pos2::new(name_clip.left(), row_rect.center().y),
                                Align2::LEFT_CENTER,
                                &item.file_name,
                                font.clone(),
                                TEXT_NORMAL,
                            );
                            cx += col_name;

                            // 2. Q (queue icon if assigned)
                            if item.queue_name.is_some() {
                                draw_tex_centered(
                                    ui.painter(),
                                    Pos2::new(cx + col_q * 0.5, row_rect.center().y),
                                    &icons.folder,
                                );
                            }
                            cx += col_q;

                            // 3. Size
                            let size_txt = item.total_size.map(format_size).unwrap_or_default();
                            draw_cell(ui.painter(), cx, row_rect, col_size, &size_txt, &font);
                            cx += col_size;

                            // 4. Status
                            let status_txt = item.status.display_text(item.downloaded, item.total_size);
                            draw_cell(ui.painter(), cx, row_rect, col_status, &status_txt, &font);
                            cx += col_status;

                            // 5. Time left
                            let eta_txt = if item.status.is_active() {
                                item.eta_secs.map(format_eta).unwrap_or_default()
                            } else {
                                String::new()
                            };
                            draw_cell(ui.painter(), cx, row_rect, col_eta, &eta_txt, &font);
                            cx += col_eta;

                            // 6. Transfer rate
                            let rate_txt = if item.status.is_active() {
                                format_rate(item.transfer_rate_bps)
                            } else {
                                String::new()
                            };
                            draw_cell(ui.painter(), cx, row_rect, col_rate, &rate_txt, &font);
                            cx += col_rate;

                            // 7. Last Try Date
                            draw_cell(ui.painter(), cx, row_rect, col_last, &item.last_try_short(), &font);
                            cx += col_last;

                            // 8. Description
                            draw_cell(ui.painter(), cx, row_rect, col_desc, &item.description, &font);

                            if resp.clicked() || resp.secondary_clicked() {
                                state.selected_id = Some(item.id);
                            }
                            if resp.double_clicked() {
                                if item.status == DownloadStatus::Complete {
                                    actions.push(MainWindowAction::OpenFile(item.id));
                                } else {
                                    actions.push(MainWindowAction::OpenProgress(item.id));
                                }
                            }

                            resp.context_menu(|ui| {
                                if item.status == DownloadStatus::Complete {
                                    if ui.button("Open").clicked() {
                                        actions.push(MainWindowAction::OpenFile(item.id));
                                        ui.close_menu();
                                    }
                                    if ui.button("Open Folder").clicked() {
                                        actions.push(MainWindowAction::OpenFolder(item.id));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                } else {
                                    if ui.button("Show Progress Window").clicked() {
                                        actions.push(MainWindowAction::OpenProgress(item.id));
                                        ui.close_menu();
                                    }
                                    if item.status.is_active() {
                                        if ui.button("Stop Download").clicked() {
                                            actions.push(MainWindowAction::StopSelected);
                                            ui.close_menu();
                                        }
                                    } else if ui.button("Resume Download").clicked() {
                                        actions.push(MainWindowAction::ResumeSelected);
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                }
                                if ui.button("Redownload").clicked() {
                                    actions.push(MainWindowAction::Redownload(item.id));
                                    ui.close_menu();
                                }
                                if ui.button("Copy URL").clicked() {
                                    actions.push(MainWindowAction::CopyUrl(item.id));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Remove from List").clicked() {
                                    actions.push(MainWindowAction::DeleteSelected { delete_file: false });
                                    ui.close_menu();
                                }
                                if ui.button("Remove and Delete File").clicked() {
                                    actions.push(MainWindowAction::DeleteSelected { delete_file: true });
                                    ui.close_menu();
                                }
                            });
                        }
                    });
            });
            draw_crisp_rect_stroke(ui.painter(), outer.response.rect, Color32::from_rgb(172, 172, 172));
        });
}

fn draw_cell(
    painter: &egui::Painter,
    x: f32,
    row_rect: Rect,
    width: f32,
    text: &str,
    font: &FontId,
) {
    let clip = Rect::from_min_size(
        Pos2::new(x + 4.0, row_rect.top()),
        Vec2::new((width - 8.0).max(4.0), row_rect.height()),
    );
    draw_crisp_text(
        &painter.with_clip_rect(clip),
        Pos2::new(clip.left(), row_rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font.clone(),
        TEXT_NORMAL,
    );
    draw_crisp_vline(
        painter,
        x + width - 1.0,
        row_rect.top(),
        row_rect.bottom(),
        Color32::from_rgb(240, 240, 240),
    );
}

fn toolbar_button(
    ui: &mut egui::Ui,
    label: &str,
    tex: &TextureHandle,
    enabled: bool,
    width: f32,
    has_dropdown: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.round(), 64.0), sense);
    let rect = Rect::from_min_size(
        Pos2::new(rect.left().round(), rect.top().round()),
        Vec2::new(rect.width().round(), rect.height().round()),
    );
    let p = ui.painter();

    if enabled && resp.hovered() {
        p.rect_filled(rect, Rounding::same(2.0_f32), WIN_BLUE_BG);
        draw_crisp_rect_stroke(p, rect, Color32::from_rgb(154, 198, 240));
    }

    let shift_x = if has_dropdown { -4.0 } else { 0.0 };
    let icon_center = Pos2::new((rect.center().x + shift_x).round(), rect.top() + 24.0);
    draw_tex_centered(p, icon_center, tex);

    let text_col = if enabled { TEXT_NORMAL } else { TEXT_MUTED };
    draw_crisp_text(
        p,
        Pos2::new((rect.center().x + shift_x).round(), rect.bottom() - 10.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        text_col,
    );

    if has_dropdown {
        let tx = (rect.right() - 8.0).round();
        let ty = rect.center().y.round();
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(tx - 3.5, ty - 2.0),
                Pos2::new(tx + 3.5, ty - 2.0),
                Pos2::new(tx, ty + 2.5),
            ],
            if enabled {
                Color32::from_rgb(40, 40, 40)
            } else {
                TEXT_MUTED
            },
            Stroke::NONE,
        ));
    }

    resp
}

fn tree_row(
    ui: &mut egui::Ui,
    indent: usize,
    expandable: Option<&mut bool>,
    label: &str,
    selected: bool,
    icon_tex: &TextureHandle,
    dot_col: Color32,
) -> bool {
    let row_h = 18.0;
    let total_w = ui.available_width().floor();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::click());
    let p = ui.painter();
    let x_root = rect.left().floor() + 9.0;
    let mid_y = rect.top().floor() + 9.0;

    // Classic IDM dotted tree connector lines
    draw_dotted_vline(p, x_root, rect.top(), rect.bottom(), dot_col);
    if indent > 0 {
        let x_child = x_root + 16.0;
        draw_dotted_vline(p, x_child, rect.top(), rect.bottom(), dot_col);
        draw_dotted_hline(p, x_child, x_child + 10.0, mid_y, dot_col);
    } else {
        draw_dotted_hline(p, x_root, x_root + 10.0, mid_y, dot_col);
    }

    let x_base = rect.left().floor() + 4.0 + indent as f32 * 16.0;
    let mut toggled = false;
    if let Some(exp) = expandable {
        let box_rect = Rect::from_min_size(Pos2::new(x_root - 4.0, mid_y - 4.0), Vec2::splat(9.0));
        let box_resp = ui.interact(box_rect.expand(3.0), ui.id().with(("exp", label)), Sense::click());
        p.rect_filled(box_rect, Rounding::ZERO, WHITE);
        draw_crisp_rect_stroke(p, box_rect, Color32::from_rgb(128, 128, 128));
        draw_crisp_hline(p, box_rect.left() + 2.0, box_rect.right() - 2.0, mid_y, Color32::BLACK);
        if !*exp {
            draw_crisp_vline(p, x_root, box_rect.top() + 2.0, box_rect.bottom() - 2.0, Color32::BLACK);
        }
        if box_resp.clicked() {
            *exp = !*exp;
            toggled = true;
        }
    }

    let icon_pos = Pos2::new(x_base + 14.0, rect.top().floor() + 1.0);
    draw_tex_crisp(p, icon_pos, icon_tex);

    let text_x = icon_pos.x + 19.0;
    if selected {
        let galley = p.layout_no_wrap(label.to_string(), FontId::proportional(12.0), TEXT_NORMAL);
        let sel_rect = Rect::from_min_size(
            Pos2::new(text_x - 2.0, rect.top().floor() + 1.0),
            Vec2::new(galley.size().x + 4.0, row_h - 2.0),
        );
        p.rect_filled(sel_rect, Rounding::ZERO, WIN_SELECT_BG);
    }
    draw_crisp_text(
        p,
        Pos2::new(text_x, mid_y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT_NORMAL,
    );

    resp.clicked() && !toggled
}

fn matches_filter(item: &DownloadItem, filter: &SidebarFilter) -> bool {
    match filter {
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
    }
}
