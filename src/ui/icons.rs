use eframe::egui::{self, Align2, Color32, FontId, IconData, Pos2, Rect, Rounding, Stroke, Vec2};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarIcon {
    AddUrl,
    Resume,
    Stop,
    StopAll,
    Delete,
    DeleteCompleted,
    Options,
    Scheduler,
    StartQueue,
    StopQueue,
    TellAFriend,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileIconKind {
    Archive,
    Pdf,
    Video,
    Music,
    Program,
    Document,
}

pub fn file_icon_kind_for(filename: &str) -> FileIconKind {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "ace" | "arj" => FileIconKind::Archive,
        "pdf" => FileIconKind::Pdf,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" => {
            FileIconKind::Video
        }
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => FileIconKind::Music,
        "exe" | "msi" | "msix" | "appx" | "iso" | "img" | "apk" | "bat" | "cmd" => {
            FileIconKind::Program
        }
        _ => FileIconKind::Document,
    }
}

pub fn generate_app_icon_rgba() -> IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let set = |buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, a: u8| {
        if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
            return;
        }
        let idx = (y as usize * size + x as usize) * 4;
        if a == 255 {
            buf[idx] = r;
            buf[idx + 1] = g;
            buf[idx + 2] = b;
            buf[idx + 3] = a;
        } else if a > 0 {
            let af = a as f32 / 255.0;
            let inv = 1.0 - af;
            buf[idx] = (r as f32 * af + buf[idx] as f32 * inv) as u8;
            buf[idx + 1] = (g as f32 * af + buf[idx + 1] as f32 * inv) as u8;
            buf[idx + 2] = (b as f32 * af + buf[idx + 2] as f32 * inv) as u8;
            buf[idx + 3] = (a as f32 + buf[idx + 3] as f32 * inv).min(255.0) as u8;
        }
    };

    let cx = 15.0f32;
    let cy = 14.0f32;
    let rad = 11.2f32;
    for y in 0..32i32 {
        for x in 0..32i32 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= rad + 0.6 {
                let edge_a = ((rad + 0.6 - d).clamp(0.0, 1.0) * 255.0) as u8;
                let nx = dx / rad;
                let ny = dy / rad;
                let light = (1.0 - ((nx + 0.35).powi(2) + (ny + 0.35).powi(2)).sqrt() * 0.55)
                    .clamp(0.25, 1.0);
                let land = (nx * 3.1 + ny * 1.9).sin() + (ny * 4.0 - nx * 2.2).cos() * 0.6;
                let (mut r, mut g, mut b) = if land > 0.35 {
                    (58.0, 185.0, 82.0)
                } else {
                    (28.0, 118.0, 218.0)
                };
                r *= light;
                g *= light;
                b *= light;
                if d > rad - 1.0 {
                    r *= 0.45;
                    g *= 0.45;
                    b *= 0.55;
                }
                set(
                    &mut rgba,
                    x,
                    y,
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    edge_a,
                );
            }
        }
    }

    for y in 12..30i32 {
        for x in 3..30i32 {
            let in_shaft = (18..=24).contains(&y) && (4..=19).contains(&x);
            let head_dy = (y - 21).abs();
            let in_head = (17..=29).contains(&x) && head_dy <= (29 - x) * 9 / 12;
            if in_shaft || in_head {
                let border = (in_shaft && (y == 18 || y == 24 || x == 4))
                    || (in_head && (head_dy >= (28 - x) * 9 / 12 || (x == 17 && (y < 18 || y > 24))));
                if border {
                    set(&mut rgba, x, y, 8, 60, 16, 255);
                } else {
                    let t = (y - 14) as f32 / 14.0;
                    let g = (225.0 - t * 65.0).clamp(110.0, 235.0) as u8;
                    let r = (70.0 - t * 40.0).clamp(18.0, 90.0) as u8;
                    set(&mut rgba, x, y, r, g, 35, 255);
                }
            }
        }
    }

    IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

pub fn draw_toolbar_icon(painter: &egui::Painter, center: Pos2, icon: ToolbarIcon, enabled: bool) {
    let disabled = Color32::from_rgb(178, 178, 178);
    let col = |c: Color32| if enabled { c } else { disabled };
    let sw = 1.6;

    match icon {
        ToolbarIcon::AddUrl => {
            // Teal hollow outlined plus sign (Screenshot #1)
            let c = col(Color32::from_rgb(66, 160, 146));
            let s = Stroke::new(sw, c);
            let pts = [
                Pos2::new(center.x - 4.0, center.y - 14.0),
                Pos2::new(center.x + 4.0, center.y - 14.0),
                Pos2::new(center.x + 4.0, center.y - 4.0),
                Pos2::new(center.x + 14.0, center.y - 4.0),
                Pos2::new(center.x + 14.0, center.y + 4.0),
                Pos2::new(center.x + 4.0, center.y + 4.0),
                Pos2::new(center.x + 4.0, center.y + 14.0),
                Pos2::new(center.x - 4.0, center.y + 14.0),
                Pos2::new(center.x - 4.0, center.y + 4.0),
                Pos2::new(center.x - 14.0, center.y + 4.0),
                Pos2::new(center.x - 14.0, center.y - 4.0),
                Pos2::new(center.x - 4.0, center.y - 4.0),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
        }
        ToolbarIcon::Resume => {
            let c = col(Color32::from_rgb(70, 155, 115));
            let s = Stroke::new(sw, c);
            painter.circle_stroke(center, 14.0, s);
            painter.line_segment(
                [Pos2::new(center.x, center.y - 8.0), Pos2::new(center.x, center.y + 7.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x - 6.0, center.y + 2.0), Pos2::new(center.x, center.y + 8.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x + 6.0, center.y + 2.0), Pos2::new(center.x, center.y + 8.0)],
                s,
            );
        }
        ToolbarIcon::Stop => {
            let c = col(Color32::from_rgb(205, 92, 92));
            let s = Stroke::new(sw, c);
            painter.circle_stroke(center, 14.0, s);
            let sq = Rect::from_center_size(center, Vec2::splat(10.0));
            painter.rect_stroke(sq, Rounding::same(1.5), s);
        }
        ToolbarIcon::StopAll => {
            // Hand outline (Screenshot #1)
            let c = col(Color32::from_rgb(190, 90, 100));
            let s = Stroke::new(1.5, c);
            // Palm base
            let base = Rect::from_center_size(center + Vec2::new(1.0, 5.5), Vec2::new(17.0, 14.0));
            painter.rect_stroke(base, Rounding::same(5.0), s);
            // Fingers
            let fingers = [
                (-6.5, -10.5, 0.0),
                (-2.0, -13.5, 0.0),
                (2.5, -13.0, 0.0),
                (7.0, -10.0, 0.0),
            ];
            for (dx, top, _) in fingers {
                let r = Rect::from_min_max(
                    Pos2::new(center.x + dx - 1.8, center.y + top),
                    Pos2::new(center.x + dx + 1.8, center.y + 2.0),
                );
                painter.rect_stroke(r, Rounding::same(1.8), s);
            }
            // Thumb
            painter.line_segment(
                [Pos2::new(center.x - 7.5, center.y + 7.0), Pos2::new(center.x - 13.0, center.y + 1.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x - 13.0, center.y + 1.0), Pos2::new(center.x - 10.5, center.y - 1.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x - 10.5, center.y - 1.5), Pos2::new(center.x - 7.5, center.y + 2.0)],
                s,
            );
        }
        ToolbarIcon::Delete => {
            let c = col(Color32::from_rgb(185, 85, 110));
            draw_trash(painter, center, c, false);
        }
        ToolbarIcon::DeleteCompleted => {
            let c = col(Color32::from_rgb(198, 68, 128));
            draw_trash(painter, center, c, true);
        }
        ToolbarIcon::Options => {
            // Purple-blue outline gear (Screenshot #1)
            let c = col(Color32::from_rgb(112, 98, 196));
            let s = Stroke::new(1.5, c);
            let n = 8;
            let outer = 14.0f32;
            let inner = 10.6f32;
            let mut pts = Vec::with_capacity(n * 4);
            for i in 0..n {
                let a0 = (i as f32 / n as f32) * std::f32::consts::TAU;
                let step = std::f32::consts::TAU / n as f32;
                let angles = [a0, a0 + step * 0.22, a0 + step * 0.5, a0 + step * 0.72];
                let radii = [inner, outer, outer, inner];
                for (a, r) in angles.iter().zip(radii.iter()) {
                    pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
                }
            }
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
            painter.circle_stroke(center, 5.2, s);
        }
        ToolbarIcon::Scheduler => {
            // Lavender alarm clock with orange/pink tick & hands (Screenshot #1)
            let c = col(Color32::from_rgb(156, 112, 168));
            let s = Stroke::new(1.6, c);
            painter.circle_stroke(center + Vec2::new(0.0, 1.0), 12.5, s);
            // Bells
            painter.line_segment(
                [center + Vec2::new(-11.0, -7.0), center + Vec2::new(-6.0, -12.0)],
                s,
            );
            painter.line_segment(
                [center + Vec2::new(6.0, -12.0), center + Vec2::new(11.0, -7.0)],
                s,
            );
            // Hands
            let h = col(Color32::from_rgb(198, 128, 108));
            painter.line_segment([center + Vec2::new(0.0, 1.0), center + Vec2::new(0.0, -6.0)], Stroke::new(1.6, h));
            painter.line_segment([center + Vec2::new(0.0, 1.0), center + Vec2::new(5.0, 4.0)], Stroke::new(1.6, h));
        }
        ToolbarIcon::StartQueue => {
            // Layered teal squares with downward arrow (Screenshot #1)
            let c = col(Color32::from_rgb(88, 158, 174));
            let s = Stroke::new(1.5, c);
            let r1 = Rect::from_min_size(center + Vec2::new(-12.0, -12.0), Vec2::splat(17.0));
            painter.rect_stroke(r1, Rounding::same(2.0), s);
            let r2 = Rect::from_min_size(center + Vec2::new(-7.0, -7.0), Vec2::splat(17.0));
            painter.rect_filled(r2, Rounding::same(2.0), Color32::from_rgb(246, 246, 246));
            painter.rect_stroke(r2, Rounding::same(2.0), s);
            // Down arrow at bottom-right
            let ax = center.x + 8.0;
            let ay = center.y + 4.0;
            painter.line_segment([Pos2::new(ax, ay - 6.0), Pos2::new(ax, ay + 10.0)], s);
            painter.line_segment([Pos2::new(ax - 5.0, ay + 5.0), Pos2::new(ax, ay + 10.0)], s);
            painter.line_segment([Pos2::new(ax + 5.0, ay + 5.0), Pos2::new(ax, ay + 10.0)], s);
        }
        ToolbarIcon::StopQueue => {
            // Layered purple squares with solid square badge (Screenshot #1)
            let c = col(Color32::from_rgb(154, 108, 158));
            let s = Stroke::new(1.5, c);
            let r1 = Rect::from_min_size(center + Vec2::new(-12.0, -12.0), Vec2::splat(17.0));
            painter.rect_stroke(r1, Rounding::same(2.0), s);
            let r2 = Rect::from_min_size(center + Vec2::new(-7.0, -7.0), Vec2::splat(17.0));
            painter.rect_filled(r2, Rounding::same(2.0), Color32::from_rgb(246, 246, 246));
            painter.rect_stroke(r2, Rounding::same(2.0), s);
            let sq = Rect::from_min_size(center + Vec2::new(3.0, 3.0), Vec2::splat(10.0));
            painter.rect_filled(sq, Rounding::same(1.0), Color32::from_rgb(246, 246, 246));
            painter.rect_stroke(sq, Rounding::same(1.0), Stroke::new(1.8, c));
        }
        ToolbarIcon::TellAFriend => {
            // Blue-indigo thumbs up outline (Screenshot #1)
            let c = col(Color32::from_rgb(104, 122, 200));
            let s = Stroke::new(1.5, c);
            let cuff = Rect::from_min_size(center + Vec2::new(-12.0, -2.0), Vec2::new(6.0, 14.0));
            painter.rect_stroke(cuff, Rounding::same(1.0), s);
            let pts = [
                center + Vec2::new(-6.0, 0.0),
                center + Vec2::new(0.0, -12.0),
                center + Vec2::new(3.0, -11.0),
                center + Vec2::new(2.0, -3.0),
                center + Vec2::new(12.0, -3.0),
                center + Vec2::new(11.0, 11.0),
                center + Vec2::new(-6.0, 11.0),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
        }
    }
}

fn draw_trash(painter: &egui::Painter, center: Pos2, color: Color32, with_check: bool) {
    let s = Stroke::new(1.5, color);
    // Lid
    painter.line_segment(
        [center + Vec2::new(-11.0, -8.0), center + Vec2::new(11.0, -8.0)],
        s,
    );
    painter.rect_stroke(
        Rect::from_center_size(center + Vec2::new(0.0, -10.5), Vec2::new(7.0, 4.0)),
        Rounding::same(1.0),
        s,
    );
    // Bin trapezoid
    let pts = [
        center + Vec2::new(-9.0, -8.0),
        center + Vec2::new(-7.0, 13.0),
        center + Vec2::new(7.0, 13.0),
        center + Vec2::new(9.0, -8.0),
    ];
    for i in 0..pts.len() - 1 {
        painter.line_segment([pts[i], pts[i + 1]], s);
    }
    if with_check {
        painter.line_segment(
            [center + Vec2::new(-4.0, 2.5), center + Vec2::new(-0.5, 6.0)],
            Stroke::new(1.8, color),
        );
        painter.line_segment(
            [center + Vec2::new(-0.5, 6.0), center + Vec2::new(5.0, -1.5)],
            Stroke::new(1.8, color),
        );
    } else {
        painter.line_segment([center + Vec2::new(-3.0, -4.0), center + Vec2::new(-2.2, 9.0)], Stroke::new(1.2, color));
        painter.line_segment([center + Vec2::new(0.0, -4.0), center + Vec2::new(0.0, 9.0)], Stroke::new(1.2, color));
        painter.line_segment([center + Vec2::new(3.0, -4.0), center + Vec2::new(2.2, 9.0)], Stroke::new(1.2, color));
    }
}

pub fn draw_file_icon(painter: &egui::Painter, rect: Rect, kind: FileIconKind) {
    let small = rect.width() <= 20.0;
    match kind {
        FileIconKind::Archive => {
            // Iconic WinRAR stacked books (red / blue / green) with gold belt & buckle!
            let h = rect.height();
            let w = rect.width();
            let pad_x = w * 0.14;
            let book_h = h * 0.27;
            let left = rect.left() + pad_x;
            let bw = w - pad_x * 2.0;

            let r_top = Rect::from_min_size(Pos2::new(left, rect.top() + h * 0.08), Vec2::new(bw, book_h));
            let r_mid = Rect::from_min_size(Pos2::new(left, rect.top() + h * 0.36), Vec2::new(bw, book_h));
            let r_bot = Rect::from_min_size(Pos2::new(left, rect.top() + h * 0.64), Vec2::new(bw, book_h));

            painter.rect_filled(r_top, Rounding::same(2.0), Color32::from_rgb(168, 42, 138));
            painter.rect_stroke(r_top, Rounding::same(2.0), Stroke::new(1.0, Color32::from_rgb(80, 18, 65)));

            painter.rect_filled(r_mid, Rounding::same(2.0), Color32::from_rgb(42, 82, 192));
            painter.rect_stroke(r_mid, Rounding::same(2.0), Stroke::new(1.0, Color32::from_rgb(20, 38, 100)));

            painter.rect_filled(r_bot, Rounding::same(2.0), Color32::from_rgb(56, 152, 58));
            painter.rect_stroke(r_bot, Rounding::same(2.0), Stroke::new(1.0, Color32::from_rgb(26, 78, 28)));

            // Book page stripes
            let page_col = Color32::from_rgb(245, 238, 210);
            for r in [r_top, r_mid, r_bot] {
                let pr = Rect::from_min_size(
                    Pos2::new(r.left() + bw * 0.08, r.top() + r.height() * 0.32),
                    Vec2::new(bw * 0.84, r.height() * 0.25),
                );
                painter.rect_filled(pr, Rounding::ZERO, page_col);
            }

            // Vertical gold belt
            let belt_w = (w * 0.18).max(3.0);
            let belt = Rect::from_center_size(rect.center(), Vec2::new(belt_w, h * 0.86));
            painter.rect_filled(belt, Rounding::same(1.0), Color32::from_rgb(218, 156, 36));
            painter.rect_stroke(belt, Rounding::same(1.0), Stroke::new(1.0, Color32::from_rgb(120, 78, 12)));

            // Buckle in center
            let buckle = Rect::from_center_size(rect.center(), Vec2::new(belt_w + 3.0, h * 0.22));
            painter.rect_filled(buckle, Rounding::same(1.0), Color32::from_rgb(242, 206, 86));
            painter.rect_stroke(buckle, Rounding::same(1.0), Stroke::new(1.0, Color32::from_rgb(110, 72, 10)));
        }
        FileIconKind::Pdf => {
            // White sheet with folded corner & bright orange-red PDF ribbon (Screenshot #1)
            let sheet = Rect::from_center_size(rect.center(), Vec2::new(rect.width() * 0.82, rect.height() * 0.92));
            painter.rect_filled(sheet, Rounding::same(1.0), Color32::WHITE);
            painter.rect_stroke(sheet, Rounding::same(1.0), Stroke::new(1.0, Color32::from_rgb(210, 88, 32)));
            let red = Color32::from_rgb(232, 86, 22);
            let band = Rect::from_min_max(
                Pos2::new(sheet.left(), sheet.top() + sheet.height() * 0.56),
                Pos2::new(sheet.right(), sheet.bottom()),
            );
            painter.rect_filled(band, Rounding::ZERO, red);
            // Stylized ribbon loop
            painter.circle_stroke(
                Pos2::new(sheet.center().x, sheet.top() + sheet.height() * 0.34),
                sheet.width() * 0.2,
                Stroke::new(if small { 1.3 } else { 2.6 }, red),
            );
            painter.text(
                band.center(),
                Align2::CENTER_CENTER,
                "PDF",
                FontId::proportional(if small { 5.5 } else { 11.0 }),
                Color32::WHITE,
            );
        }
        FileIconKind::Video => {
            let r = rect.shrink(1.0);
            painter.rect_filled(r, Rounding::same(2.0), Color32::from_rgb(236, 240, 245));
            painter.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.0, Color32::from_rgb(90, 105, 125)));
            let c = r.center();
            let s = r.width() * 0.26;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(c.x - s * 0.6, c.y - s),
                    Pos2::new(c.x - s * 0.6, c.y + s),
                    Pos2::new(c.x + s, c.y),
                ],
                Color32::from_rgb(48, 120, 200),
                Stroke::NONE,
            ));
        }
        FileIconKind::Music => {
            let c = rect.center();
            let blue = Color32::from_rgb(38, 108, 202);
            let sw = if small { 1.6 } else { 3.2 };
            painter.line_segment([c + Vec2::new(-3.0, -4.0), c + Vec2::new(-3.0, 4.0)], Stroke::new(sw, blue));
            painter.line_segment([c + Vec2::new(4.0, -5.0), c + Vec2::new(4.0, 3.0)], Stroke::new(sw, blue));
            painter.line_segment([c + Vec2::new(-3.0, -4.0), c + Vec2::new(4.0, -5.0)], Stroke::new(sw, blue));
            painter.circle_filled(c + Vec2::new(-4.5, 4.5), if small { 2.3 } else { 4.8 }, blue);
            painter.circle_filled(c + Vec2::new(2.5, 3.5), if small { 2.3 } else { 4.8 }, blue);
        }
        FileIconKind::Program => {
            let r = rect.shrink(1.0);
            painter.rect_filled(r, Rounding::same(2.0), Color32::WHITE);
            painter.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.0, Color32::from_rgb(90, 90, 140)));
            let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), r.height() * 0.28));
            painter.rect_filled(bar, Rounding::ZERO, Color32::from_rgb(76, 96, 178));
            painter.circle_filled(r.center() + Vec2::new(0.0, r.height() * 0.14), r.width() * 0.18, Color32::from_rgb(218, 112, 72));
        }
        FileIconKind::Document => {
            let sheet = Rect::from_center_size(rect.center(), Vec2::new(rect.width() * 0.78, rect.height() * 0.9));
            painter.rect_filled(sheet, Rounding::same(1.0), Color32::WHITE);
            painter.rect_stroke(sheet, Rounding::same(1.0), Stroke::new(1.0, Color32::from_rgb(130, 140, 155)));
            for i in 0..3 {
                let y = sheet.top() + sheet.height() * (0.28 + i as f32 * 0.22);
                painter.line_segment(
                    [Pos2::new(sheet.left() + 3.0, y), Pos2::new(sheet.right() - 3.0, y)],
                    Stroke::new(1.0, Color32::from_rgb(120, 148, 185)),
                );
            }
        }
    }
}

pub fn draw_folder_icon(painter: &egui::Painter, rect: Rect, color: Color32, badge: Option<Color32>) {
    let tab = Rect::from_min_size(
        rect.min + Vec2::new(1.0, 2.0),
        Vec2::new(rect.width() * 0.45, rect.height() * 0.28),
    );
    painter.rect_filled(tab, Rounding::same(1.0), color);
    let body = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0, rect.top() + rect.height() * 0.28),
        Pos2::new(rect.right() - 1.0, rect.bottom() - 2.0),
    );
    painter.rect_filled(body, Rounding::same(1.0), color);
    painter.rect_stroke(body, Rounding::same(1.0), Stroke::new(0.8, Color32::from_rgb(130, 110, 48)));
    if let Some(bc) = badge {
        painter.circle_filled(rect.right_bottom() - Vec2::new(3.5, 4.0), 3.2, bc);
    }
}

pub fn draw_globe_arrow_icon(painter: &egui::Painter, center: Pos2, size: f32) {
    let r = size * 0.36;
    let gc = center + Vec2::new(-size * 0.08, -size * 0.08);
    // Blue globe
    painter.circle_filled(gc, r, Color32::from_rgb(36, 134, 218));
    painter.circle_filled(gc + Vec2::new(r * 0.2, -r * 0.15), r * 0.48, Color32::from_rgb(76, 192, 92));
    painter.circle_stroke(gc, r, Stroke::new(1.0, Color32::from_rgb(20, 72, 130)));
    // Small monitor left
    let mon = Rect::from_min_size(
        center + Vec2::new(-size * 0.46, -size * 0.05),
        Vec2::new(size * 0.38, size * 0.3),
    );
    painter.rect_filled(mon, Rounding::same(1.0), Color32::from_rgb(232, 238, 245));
    painter.rect_stroke(mon, Rounding::same(1.0), Stroke::new(1.0, Color32::from_rgb(90, 100, 120)));
    painter.rect_filled(mon.shrink(2.0), Rounding::ZERO, Color32::from_rgb(80, 152, 224));
    // Green arrow right
    let ay = center.y + size * 0.24;
    let tip = Pos2::new(center.x + size * 0.36, ay);
    painter.line_segment(
        [Pos2::new(center.x - size * 0.1, ay), tip],
        Stroke::new(3.5, Color32::from_rgb(24, 156, 42)),
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tip.x - size * 0.22, ay - size * 0.22),
            Pos2::new(tip.x - size * 0.22, ay + size * 0.22),
            Pos2::new(tip.x + size * 0.08, ay),
        ],
        Color32::from_rgb(28, 178, 48),
        Stroke::new(0.8, Color32::from_rgb(12, 82, 18)),
    ));
}
