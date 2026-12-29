use crate::model::SegmentProgress;
use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Mesh, Pos2, Rect,
    Response, Rounding, Sense, Stroke, Ui, Vec2,
};

pub const WIN_BG: Color32 = Color32::from_rgb(240, 240, 240);
pub const TOOLBAR_BG: Color32 = Color32::from_rgb(246, 246, 246);
pub const WHITE: Color32 = Color32::WHITE;
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(212, 212, 212);
pub const BORDER_MED: Color32 = Color32::from_rgb(173, 173, 173);
pub const BORDER_DARK: Color32 = Color32::from_rgb(122, 122, 122);
pub const WIN_BLUE: Color32 = Color32::from_rgb(0, 120, 215);
pub const WIN_BLUE_BG: Color32 = Color32::from_rgb(229, 241, 251);
pub const WIN_SELECT_BG: Color32 = Color32::from_rgb(204, 232, 255);
pub const TEXT_NORMAL: Color32 = Color32::from_rgb(20, 20, 20);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(125, 125, 125);
pub const STATUS_BLUE: Color32 = Color32::from_rgb(0, 0, 235);
pub const IDM_GREEN: Color32 = Color32::from_rgb(16, 124, 16);
pub const IDM_TABLE_SHADE: Color32 = Color32::from_rgb(198, 192, 204);

pub fn configure_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load Windows Segoe UI + Nirmala UI (for crisp Bengali filename rendering!)
    #[cfg(windows)]
    {
        if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
            fonts
                .font_data
                .insert("segoe_ui".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "segoe_ui".to_owned());
        }
        for bn_path in [
            "C:\\Windows\\Fonts\\Nirmala.ttf",
            "C:\\Windows\\Fonts\\NirmalaB.ttf",
            "C:\\Windows\\Fonts\\vrinda.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(bn_path) {
                fonts
                    .font_data
                    .insert("nirmala_bn".to_owned(), FontData::from_owned(bytes));
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .push("nirmala_bn".to_owned());
                break;
            }
        }
    }

    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::light();
    visuals.window_fill = WIN_BG;
    visuals.panel_fill = WIN_BG;
    visuals.extreme_bg_color = WHITE;
    visuals.faint_bg_color = Color32::from_rgb(245, 245, 245);
    visuals.code_bg_color = WHITE;
    visuals.window_rounding = Rounding::ZERO;
    visuals.menu_rounding = Rounding::ZERO;
    visuals.override_text_color = Some(TEXT_NORMAL);

    visuals.selection.bg_fill = WIN_SELECT_BG;
    visuals.selection.stroke = Stroke::new(1.0, WIN_BLUE);

    visuals.widgets.noninteractive.bg_fill = WIN_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_LIGHT);
    visuals.widgets.noninteractive.rounding = Rounding::ZERO;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_NORMAL);

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(225, 225, 225);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(225, 225, 225);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_MED);
    visuals.widgets.inactive.rounding = Rounding::same(2.0);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_NORMAL);

    visuals.widgets.hovered.bg_fill = WIN_BLUE_BG;
    visuals.widgets.hovered.weak_bg_fill = WIN_BLUE_BG;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, WIN_BLUE);
    visuals.widgets.hovered.rounding = Rounding::same(2.0);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_NORMAL);

    visuals.widgets.active.bg_fill = Color32::from_rgb(204, 228, 247);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(204, 228, 247);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0, 84, 153));
    visuals.widgets.active.rounding = Rounding::same(2.0);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT_NORMAL);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 3.0);
    style.spacing.interact_size = Vec2::new(36.0, 22.0);
    ctx.set_style(style);
}

pub fn win_button(
    ui: &mut Ui,
    label: &str,
    width: f32,
    height: f32,
    primary: bool,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);

    let (bg, border, text_col) = if !enabled {
        (
            Color32::from_rgb(244, 244, 244),
            Color32::from_rgb(204, 204, 204),
            Color32::from_rgb(160, 160, 160),
        )
    } else if resp.is_pointer_button_down_on() {
        (
            Color32::from_rgb(204, 228, 247),
            Color32::from_rgb(0, 84, 153),
            TEXT_NORMAL,
        )
    } else if resp.hovered() {
        (WIN_BLUE_BG, WIN_BLUE, TEXT_NORMAL)
    } else if primary {
        (Color32::from_rgb(252, 252, 252), WIN_BLUE, TEXT_NORMAL)
    } else {
        (
            Color32::from_rgb(252, 252, 252),
            Color32::from_rgb(190, 190, 190),
            TEXT_NORMAL,
        )
    };

    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(3.0), bg);
    let stroke_w = if primary && enabled { 1.5 } else { 1.0 };
    p.rect_stroke(rect, Rounding::same(3.0), Stroke::new(stroke_w, border));
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.2, FontFamily::Proportional),
        text_col,
    );
    resp
}

pub fn win_group_box<R>(
    ui: &mut Ui,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let available_w = ui.available_width();
    let frame_top_pad = 10.0;
    let mut inner_rect = Rect::NOTHING;

    let resp = ui.allocate_ui(Vec2::new(available_w, 0.0), |ui| {
        ui.vertical(|ui| {
            ui.add_space(frame_top_pad);
            let inner = ui.scope(|ui| {
                ui.set_min_width((available_w - 20.0).max(10.0));
                let mut child_ui = ui.child_ui(
                    Rect::from_min_size(
                        ui.cursor().min + Vec2::new(10.0, 2.0),
                        Vec2::new((available_w - 20.0).max(10.0), 1000.0),
                    ),
                    egui::Layout::top_down(egui::Align::Min),
                    None,
                );
                let out = add_contents(&mut child_ui);
                let used = child_ui.min_rect();
                ui.allocate_space(Vec2::new(used.width() + 20.0, used.height() + 10.0));
                inner_rect = Rect::from_min_max(
                    Pos2::new(used.left() - 10.0, used.top() - 8.0),
                    Pos2::new(used.left() - 10.0 + available_w, used.bottom() + 8.0),
                );
                out
            });
            inner.inner
        })
        .inner
    });

    if inner_rect.is_positive() {
        let p = ui.painter();
        p.rect_stroke(
            inner_rect,
            Rounding::same(2.0),
            Stroke::new(1.0, Color32::from_rgb(206, 206, 206)),
        );
        if !title.is_empty() {
            let galley = p.layout_no_wrap(
                title.to_string(),
                FontId::new(11.8, FontFamily::Proportional),
                TEXT_NORMAL,
            );
            let label_pos = Pos2::new(inner_rect.left() + 8.0, inner_rect.top() - 8.0);
            let bg_rect = Rect::from_min_size(
                label_pos - Vec2::new(3.0, 0.0),
                galley.size() + Vec2::new(6.0, 1.0),
            );
            p.rect_filled(bg_rect, Rounding::ZERO, WIN_BG);
            p.galley(label_pos, galley, TEXT_NORMAL);
        }
    }

    resp.inner
}

pub fn win_check_group_box<R>(
    ui: &mut Ui,
    checked: &mut bool,
    title: &str,
    add_contents: impl FnOnce(&mut Ui, bool) -> R,
) -> R {
    let available_w = ui.available_width();
    let mut inner_rect = Rect::NOTHING;

    let resp = ui.allocate_ui(Vec2::new(available_w, 0.0), |ui| {
        ui.vertical(|ui| {
            ui.add_space(12.0);
            let start_pos = ui.cursor().min;
            let mut child_ui = ui.child_ui(
                Rect::from_min_size(
                    start_pos + Vec2::new(10.0, 4.0),
                    Vec2::new((available_w - 20.0).max(10.0), 1000.0),
                ),
                egui::Layout::top_down(egui::Align::Min),
                None,
            );
            let out = add_contents(&mut child_ui, *checked);
            let used = child_ui.min_rect();
            ui.allocate_space(Vec2::new(available_w, used.height() + 14.0));
            inner_rect = Rect::from_min_max(
                Pos2::new(start_pos.x, start_pos.y - 6.0),
                Pos2::new(start_pos.x + available_w, used.bottom() + 9.0),
            );
            out
        })
        .inner
    });

    if inner_rect.is_positive() {
        let p = ui.painter();
        p.rect_stroke(
            inner_rect,
            Rounding::same(2.0),
            Stroke::new(1.0, Color32::from_rgb(206, 206, 206)),
        );
        let galley = p.layout_no_wrap(
            title.to_string(),
            FontId::new(12.0, FontFamily::Proportional),
            TEXT_NORMAL,
        );
        let cb_rect = Rect::from_min_size(
            Pos2::new(inner_rect.left() + 8.0, inner_rect.top() - 9.0),
            Vec2::new(galley.size().x + 26.0, 18.0),
        );
        p.rect_filled(cb_rect, Rounding::ZERO, WIN_BG);
        let mut cb_ui = ui.child_ui(cb_rect, egui::Layout::left_to_right(egui::Align::Center), None);
        cb_ui.checkbox(checked, title);
    }

    resp.inner
}

pub fn win_tab_button(ui: &mut Ui, label: &str, selected: bool, width: f32, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let p = ui.painter();

    let (bg, border, top_shift) = if selected {
        (WHITE, Color32::from_rgb(190, 190, 190), -2.0)
    } else if resp.hovered() {
        (WIN_BLUE_BG, WIN_BLUE, 0.0)
    } else {
        (
            Color32::from_rgb(240, 240, 240),
            Color32::from_rgb(205, 205, 205),
            0.0,
        )
    };

    let tab_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.top() + top_shift),
        Pos2::new(rect.right(), rect.bottom()),
    );
    p.rect_filled(tab_rect, Rounding::ZERO, bg);
    // Left, Top, Right border
    p.line_segment([tab_rect.left_bottom(), tab_rect.left_top()], Stroke::new(1.0, border));
    p.line_segment([tab_rect.left_top(), tab_rect.right_top()], Stroke::new(1.0, border));
    p.line_segment([tab_rect.right_top(), tab_rect.right_bottom()], Stroke::new(1.0, border));
    if !selected {
        p.line_segment(
            [tab_rect.left_bottom(), tab_rect.right_bottom()],
            Stroke::new(1.0, Color32::from_rgb(190, 190, 190)),
        );
    }
    p.text(
        tab_rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(11.9, FontFamily::Proportional),
        TEXT_NORMAL,
    );
    resp
}

/// Classic IDM deep-green progress bar (Screenshot #5)
pub fn win_green_progress_bar(ui: &mut Ui, fraction: f32, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(230, 230, 230));
    let inner_w = (rect.width() - 2.0).max(0.0);
    let fill_w = inner_w * fraction.clamp(0.0, 1.0);
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_size(
            rect.min + Vec2::new(1.0, 1.0),
            Vec2::new(fill_w, (rect.height() - 2.0).max(0.0)),
        );
        p.rect_filled(fill_rect, Rounding::ZERO, IDM_GREEN);
    }
    p.rect_stroke(
        rect,
        Rounding::ZERO,
        Stroke::new(1.0, Color32::from_rgb(184, 184, 184)),
    );
}

/// Iconic IDM multi-connection segment progress bar with glossy blue fills & red start markers
pub fn idm_segment_bar(ui: &mut Ui, total_size: Option<u64>, segments: &[SegmentProgress]) {
    let width = ui.available_width();
    let height = 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let p = ui.painter();

    // Recessed glossy silver/white track
    draw_vertical_gradient(
        p,
        rect,
        Color32::from_rgb(220, 224, 232),
        Color32::from_rgb(252, 253, 255),
        Color32::from_rgb(212, 218, 228),
    );

    if let Some(total) = total_size {
        if total > 0 && !segments.is_empty() {
            let inner_w = (rect.width() - 2.0).max(1.0);
            for seg in segments {
                let x0 = rect.left() + 1.0 + (seg.start as f64 / total as f64) as f32 * inner_w;
                let fill_bytes = seg.downloaded.min(seg.len());
                let fill_w = (fill_bytes as f64 / total as f64) as f32 * inner_w;

                if fill_w > 0.5 {
                    let fill_rect = Rect::from_min_size(
                        Pos2::new(x0, rect.top() + 1.0),
                        Vec2::new(fill_w.max(1.5).min(rect.right() - 1.0 - x0), height - 2.0),
                    );
                    draw_vertical_gradient(
                        p,
                        fill_rect,
                        Color32::from_rgb(22, 108, 210),
                        Color32::from_rgb(80, 175, 255),
                        Color32::from_rgb(0, 62, 148),
                    );
                }

                // Bright red vertical start marker
                p.line_segment(
                    [
                        Pos2::new(x0, rect.top() + 1.0),
                        Pos2::new(x0, rect.bottom() - 1.0),
                    ],
                    Stroke::new(1.5, Color32::from_rgb(215, 25, 25)),
                );
            }
        }
    }

    p.rect_stroke(
        rect,
        Rounding::ZERO,
        Stroke::new(1.0, Color32::from_rgb(130, 140, 160)),
    );
}

fn draw_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    mid: Color32,
    bottom: Color32,
) {
    let mid_y = rect.top() + rect.height() * 0.42;
    let mut mesh = Mesh::default();
    let i0 = mesh.vertices.len() as u32;
    mesh.colored_vertex(Pos2::new(rect.left(), rect.top()), top);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.top()), top);
    mesh.colored_vertex(Pos2::new(rect.right(), mid_y), mid);
    mesh.colored_vertex(Pos2::new(rect.left(), mid_y), mid);
    mesh.colored_vertex(Pos2::new(rect.right(), rect.bottom()), bottom);
    mesh.colored_vertex(Pos2::new(rect.left(), rect.bottom()), bottom);

    mesh.add_triangle(i0, i0 + 1, i0 + 2);
    mesh.add_triangle(i0, i0 + 2, i0 + 3);
    mesh.add_triangle(i0 + 3, i0 + 2, i0 + 4);
    mesh.add_triangle(i0 + 3, i0 + 4, i0 + 5);
    painter.add(mesh);
}
