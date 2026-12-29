use crate::ui::icons::{FileIconKind, ToolbarIcon};
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

/// A 4x supersampled RGBA raster canvas downsampled with 4x4 box filtering
/// into crisp, silky anti-aliased icons blitted 1:1 on exact integer pixels.
struct Canvas {
    w: usize,
    h: usize,
    ss: usize,
    buf: Vec<[f32; 4]>, // premultiplied RGBA
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        let ss = 4;
        Self {
            w,
            h,
            ss,
            buf: vec![[0.0; 4]; (w * ss) * (h * ss)],
        }
    }

    fn blend(&mut self, x: i32, y: i32, col: Color32, coverage: f32) {
        let sw = (self.w * self.ss) as i32;
        let sh = (self.h * self.ss) as i32;
        if x < 0 || y < 0 || x >= sw || y >= sh || coverage <= 0.0 {
            return;
        }
        let a = (col.a() as f32 / 255.0) * coverage.clamp(0.0, 1.0);
        if a <= 0.0001 {
            return;
        }
        let sr = (col.r() as f32 / 255.0) * a;
        let sg = (col.g() as f32 / 255.0) * a;
        let sb = (col.b() as f32 / 255.0) * a;
        let idx = (y as usize) * (sw as usize) + (x as usize);
        let dst = self.buf[idx];
        let inv = 1.0 - a;
        self.buf[idx] = [
            sr + dst[0] * inv,
            sg + dst[1] * inv,
            sb + dst[2] * inv,
            a + dst[3] * inv,
        ];
    }

    fn fill_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, col: Color32) {
        let s = self.ss as f32;
        let ix0 = (x0 * s).floor() as i32;
        let iy0 = (y0 * s).floor() as i32;
        let ix1 = (x1 * s).ceil() as i32;
        let iy1 = (y1 * s).ceil() as i32;
        for y in iy0..iy1 {
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                if px >= x0 * s && px <= x1 * s && py >= y0 * s && py <= y1 * s {
                    self.blend(x, y, col, 1.0);
                }
            }
        }
    }

    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color32) {
        let s = self.ss as f32;
        let cx = (x + w * 0.5) * s;
        let cy = (y + h * 0.5) * s;
        let hx = (w * 0.5) * s;
        let hy = (h * 0.5) * s;
        let rad = (r * s).min(hx).min(hy);
        let ix0 = (cx - hx - 1.0).floor() as i32;
        let iy0 = (cy - hy - 1.0).floor() as i32;
        let ix1 = (cx + hx + 1.0).ceil() as i32;
        let iy1 = (cy + hy + 1.0).ceil() as i32;

        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let dx = (px as f32 + 0.5 - cx).abs() - (hx - rad);
                let dy = (py as f32 + 0.5 - cy).abs() - (hy - rad);
                let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                    + dx.max(dy).min(0.0)
                    - rad;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, col, cov);
                }
            }
        }
    }

    fn stroke_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        thickness: f32,
        col: Color32,
    ) {
        let s = self.ss as f32;
        let cx = (x + w * 0.5) * s;
        let cy = (y + h * 0.5) * s;
        let hx = (w * 0.5) * s;
        let hy = (h * 0.5) * s;
        let rad = (r * s).min(hx).min(hy);
        let ht = thickness * 0.5 * s;
        let ix0 = (cx - hx - ht - 1.0).floor() as i32;
        let iy0 = (cy - hy - ht - 1.0).floor() as i32;
        let ix1 = (cx + hx + ht + 1.0).ceil() as i32;
        let iy1 = (cy + hy + ht + 1.0).ceil() as i32;

        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let dx = (px as f32 + 0.5 - cx).abs() - (hx - rad);
                let dy = (py as f32 + 0.5 - cy).abs() - (hy - rad);
                let sdf = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                    + dx.max(dy).min(0.0)
                    - rad;
                let cov = (ht + 0.5 - sdf.abs()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, col, cov);
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, col: Color32) {
        let s = self.ss as f32;
        let scx = cx * s;
        let scy = cy * s;
        let sr = r * s;
        let ix0 = (scx - sr - 1.0).floor() as i32;
        let iy0 = (scy - sr - 1.0).floor() as i32;
        let ix1 = (scx + sr + 1.0).ceil() as i32;
        let iy1 = (scy + sr + 1.0).ceil() as i32;
        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let d = ((px as f32 + 0.5 - scx).powi(2) + (py as f32 + 0.5 - scy).powi(2)).sqrt();
                let cov = (sr + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, col, cov);
                }
            }
        }
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, thickness: f32, col: Color32) {
        let s = self.ss as f32;
        let scx = cx * s;
        let scy = cy * s;
        let sr = r * s;
        let ht = thickness * 0.5 * s;
        let ix0 = (scx - sr - ht - 1.0).floor() as i32;
        let iy0 = (scy - sr - ht - 1.0).floor() as i32;
        let ix1 = (scx + sr + ht + 1.0).ceil() as i32;
        let iy1 = (scy + sr + ht + 1.0).ceil() as i32;
        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let d = ((px as f32 + 0.5 - scx).powi(2) + (py as f32 + 0.5 - scy).powi(2)).sqrt();
                let cov = (ht + 0.5 - (d - sr).abs()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, col, cov);
                }
            }
        }
    }

    fn stroke_arc(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        a0_deg: f32,
        a1_deg: f32,
        thickness: f32,
        col: Color32,
    ) {
        let steps = ((a1_deg - a0_deg).abs() / 6.0).ceil().max(4.0) as usize;
        let mut prev = None;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let ang = (a0_deg + (a1_deg - a0_deg) * t).to_radians();
            let pt = (cx + ang.cos() * r, cy + ang.sin() * r);
            if let Some((px, py)) = prev {
                self.stroke_capsule(px, py, pt.0, pt.1, thickness, col);
            }
            prev = Some(pt);
        }
    }

    fn stroke_capsule(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, col: Color32) {
        let s = self.ss as f32;
        let ax = x0 * s;
        let ay = y0 * s;
        let bx = x1 * s;
        let by = y1 * s;
        let hr = thickness * 0.5 * s;
        let ix0 = (ax.min(bx) - hr - 1.5).floor() as i32;
        let iy0 = (ay.min(by) - hr - 1.5).floor() as i32;
        let ix1 = (ax.max(bx) + hr + 1.5).ceil() as i32;
        let iy1 = (ay.max(by) + hr + 1.5).ceil() as i32;

        let abx = bx - ax;
        let aby = by - ay;
        let ab2 = abx * abx + aby * aby;

        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let pxf = px as f32 + 0.5;
                let pyf = py as f32 + 0.5;
                let t = if ab2 > 1e-6 {
                    (((pxf - ax) * abx + (pyf - ay) * aby) / ab2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = pxf - (ax + abx * t);
                let dy = pyf - (ay + aby * t);
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (hr + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, col, cov);
                }
            }
        }
    }

    fn fill_triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), col: Color32) {
        let s = self.ss as f32;
        let (x0, y0) = (p0.0 * s, p0.1 * s);
        let (x1, y1) = (p1.0 * s, p1.1 * s);
        let (x2, y2) = (p2.0 * s, p2.1 * s);
        let ix0 = x0.min(x1).min(x2).floor() as i32;
        let iy0 = y0.min(y1).min(y2).floor() as i32;
        let ix1 = x0.max(x1).max(x2).ceil() as i32;
        let iy1 = y0.max(y1).max(y2).ceil() as i32;
        let edge = |ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32| {
            (px - ax) * (by - ay) - (py - ay) * (bx - ax)
        };
        for py in iy0..iy1 {
            for px in ix0..ix1 {
                let pxf = px as f32 + 0.5;
                let pyf = py as f32 + 0.5;
                let e0 = edge(x0, y0, x1, y1, pxf, pyf);
                let e1 = edge(x1, y1, x2, y2, pxf, pyf);
                let e2 = edge(x2, y2, x0, y0, pxf, pyf);
                let pos = e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0;
                let neg = e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0;
                if pos || neg {
                    self.blend(px, py, col, 1.0);
                }
            }
        }
    }

    fn stroke_polyline(&mut self, pts: &[(f32, f32)], closed: bool, thickness: f32, col: Color32) {
        if pts.len() < 2 {
            return;
        }
        for i in 0..pts.len() - 1 {
            self.stroke_capsule(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, thickness, col);
        }
        if closed {
            let last = pts[pts.len() - 1];
            let first = pts[0];
            self.stroke_capsule(last.0, last.1, first.0, first.1, thickness, col);
        }
    }

    fn to_color_image(&self) -> ColorImage {
        let mut pixels = Vec::with_capacity(self.w * self.h);
        let sw = self.w * self.ss;
        let samples = (self.ss * self.ss) as f32;

        for y in 0..self.h {
            for x in 0..self.w {
                let mut pr = 0.0f32;
                let mut pg = 0.0f32;
                let mut pb = 0.0f32;
                let mut pa = 0.0f32;
                for sy in 0..self.ss {
                    for sx in 0..self.ss {
                        let px = self.buf[(y * self.ss + sy) * sw + (x * self.ss + sx)];
                        pr += px[0];
                        pg += px[1];
                        pb += px[2];
                        pa += px[3];
                    }
                }
                pr /= samples;
                pg /= samples;
                pb /= samples;
                pa /= samples;
                if pa > 0.0001 {
                    let r = ((pr / pa).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let g = ((pg / pa).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let b = ((pb / pa).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let a = (pa.clamp(0.0, 1.0) * 255.0).round() as u8;
                    pixels.push(Color32::from_rgba_unmultiplied(r, g, b, a));
                } else {
                    pixels.push(Color32::TRANSPARENT);
                }
            }
        }

        ColorImage {
            size: [self.w, self.h],
            pixels,
        }
    }

    fn upload(self, ctx: &egui::Context, name: &str) -> TextureHandle {
        ctx.load_texture(name, self.to_color_image(), TextureOptions::NEAREST)
    }
}

pub struct IconAtlas {
    toolbar_active: [TextureHandle; 11],
    toolbar_disabled: [TextureHandle; 11],

    pub folder: TextureHandle,
    pub folder_unfinished: TextureHandle,
    pub folder_finished: TextureHandle,
    pub tree_compressed: TextureHandle,
    pub tree_documents: TextureHandle,
    pub tree_music: TextureHandle,
    pub tree_programs: TextureHandle,
    pub tree_video: TextureHandle,
    pub tree_grabber: TextureHandle,
    pub tree_queues: TextureHandle,

    pub archive_16: TextureHandle,
    pub pdf_16: TextureHandle,
    pub video_16: TextureHandle,
    pub music_16: TextureHandle,
    pub program_16: TextureHandle,
    pub document_16: TextureHandle,

    pub archive_48: TextureHandle,
    pub pdf_48: TextureHandle,
    pub video_48: TextureHandle,
    pub music_48: TextureHandle,
    pub program_48: TextureHandle,
    pub document_48: TextureHandle,

    pub options_header: TextureHandle,
}

impl IconAtlas {
    pub fn new(ctx: &egui::Context) -> Self {
        let icons = [
            ToolbarIcon::AddUrl,
            ToolbarIcon::Resume,
            ToolbarIcon::Stop,
            ToolbarIcon::StopAll,
            ToolbarIcon::Delete,
            ToolbarIcon::DeleteCompleted,
            ToolbarIcon::Options,
            ToolbarIcon::Scheduler,
            ToolbarIcon::StartQueue,
            ToolbarIcon::StopQueue,
            ToolbarIcon::TellAFriend,
        ];

        let toolbar_active = icons.map(|ic| build_toolbar_icon(ctx, ic, true));
        let toolbar_disabled = icons.map(|ic| build_toolbar_icon(ctx, ic, false));

        Self {
            toolbar_active,
            toolbar_disabled,
            folder: build_folder_tex(ctx, "tree_folder", Color32::from_rgb(245, 208, 92), FolderBadge::None),
            folder_unfinished: build_folder_tex(ctx, "tree_unfinished", Color32::from_rgb(245, 208, 92), FolderBadge::DownGreen),
            folder_finished: build_folder_tex(ctx, "tree_finished", Color32::from_rgb(245, 208, 92), FolderBadge::CheckGreen),
            tree_compressed: build_tree_compressed(ctx),
            tree_documents: build_file_tex(ctx, FileIconKind::Document, 16, "tree_doc"),
            tree_music: build_file_tex(ctx, FileIconKind::Music, 16, "tree_music"),
            tree_programs: build_file_tex(ctx, FileIconKind::Program, 16, "tree_prog"),
            tree_video: build_tree_video(ctx),
            tree_grabber: build_tree_grabber(ctx),
            tree_queues: build_folder_tex(ctx, "tree_queues", Color32::from_rgb(245, 208, 92), FolderBadge::QueueClock),
            archive_16: build_file_tex(ctx, FileIconKind::Archive, 16, "file_arch_16"),
            pdf_16: build_file_tex(ctx, FileIconKind::Pdf, 16, "file_pdf_16"),
            video_16: build_file_tex(ctx, FileIconKind::Video, 16, "file_vid_16"),
            music_16: build_file_tex(ctx, FileIconKind::Music, 16, "file_mus_16"),
            program_16: build_file_tex(ctx, FileIconKind::Program, 16, "file_prg_16"),
            document_16: build_file_tex(ctx, FileIconKind::Document, 16, "file_doc_16"),
            archive_48: build_file_tex(ctx, FileIconKind::Archive, 48, "file_arch_48"),
            pdf_48: build_file_tex(ctx, FileIconKind::Pdf, 48, "file_pdf_48"),
            video_48: build_file_tex(ctx, FileIconKind::Video, 48, "file_vid_48"),
            music_48: build_file_tex(ctx, FileIconKind::Music, 48, "file_mus_48"),
            program_48: build_file_tex(ctx, FileIconKind::Program, 48, "file_prg_48"),
            document_48: build_file_tex(ctx, FileIconKind::Document, 48, "file_doc_48"),
            options_header: build_options_header(ctx),
        }
    }

    pub fn toolbar(&self, icon: ToolbarIcon, enabled: bool) -> &TextureHandle {
        let idx = match icon {
            ToolbarIcon::AddUrl => 0,
            ToolbarIcon::Resume => 1,
            ToolbarIcon::Stop => 2,
            ToolbarIcon::StopAll => 3,
            ToolbarIcon::Delete => 4,
            ToolbarIcon::DeleteCompleted => 5,
            ToolbarIcon::Options => 6,
            ToolbarIcon::Scheduler => 7,
            ToolbarIcon::StartQueue => 8,
            ToolbarIcon::StopQueue => 9,
            ToolbarIcon::TellAFriend => 10,
        };
        if enabled {
            &self.toolbar_active[idx]
        } else {
            &self.toolbar_disabled[idx]
        }
    }

    pub fn file_16(&self, kind: FileIconKind) -> &TextureHandle {
        match kind {
            FileIconKind::Archive => &self.archive_16,
            FileIconKind::Pdf => &self.pdf_16,
            FileIconKind::Video => &self.video_16,
            FileIconKind::Music => &self.music_16,
            FileIconKind::Program => &self.program_16,
            FileIconKind::Document => &self.document_16,
        }
    }

    pub fn file_48(&self, kind: FileIconKind) -> &TextureHandle {
        match kind {
            FileIconKind::Archive => &self.archive_48,
            FileIconKind::Pdf => &self.pdf_48,
            FileIconKind::Video => &self.video_48,
            FileIconKind::Music => &self.music_48,
            FileIconKind::Program => &self.program_48,
            FileIconKind::Document => &self.document_48,
        }
    }
}

/// Paints a texture strictly snapped to integer pixel coordinates for zero blur.
pub fn draw_tex_crisp(painter: &egui::Painter, top_left: Pos2, tex: &TextureHandle) {
    let snapped = Pos2::new(top_left.x.round(), top_left.y.round());
    let rect = Rect::from_min_size(snapped, tex.size_vec2());
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

pub fn draw_tex_centered(painter: &egui::Painter, center: Pos2, tex: &TextureHandle) {
    let sz: Vec2 = tex.size_vec2();
    let tl = Pos2::new(center.x - sz.x * 0.5, center.y - sz.y * 0.5);
    draw_tex_crisp(painter, tl, tex);
}

fn build_toolbar_icon(ctx: &egui::Context, icon: ToolbarIcon, enabled: bool) -> TextureHandle {
    let mut c = Canvas::new(32, 32);
    let dis = Color32::from_rgb(176, 176, 176);
    let pick = |col: Color32| if enabled { col } else { dis };
    let sw = 1.65_f32;

    match icon {
        ToolbarIcon::AddUrl => {
            let col = pick(Color32::from_rgb(66, 166, 152));
            let pts = [
                (12.0, 2.5),
                (20.0, 2.5),
                (20.0, 12.0),
                (29.5, 12.0),
                (29.5, 20.0),
                (20.0, 20.0),
                (20.0, 29.5),
                (12.0, 29.5),
                (12.0, 20.0),
                (2.5, 20.0),
                (2.5, 12.0),
                (12.0, 12.0),
            ];
            c.stroke_polyline(&pts, true, sw, col);
        }
        ToolbarIcon::Resume => {
            let col = pick(Color32::from_rgb(68, 154, 174));
            let fill = pick(Color32::from_rgba_unmultiplied(88, 182, 202, 28));
            c.fill_circle(16.0, 16.0, 13.5, fill);
            c.stroke_circle(16.0, 16.0, 13.5, sw, col);
            c.stroke_capsule(16.0, 8.5, 16.0, 22.0, sw, col);
            c.stroke_polyline(&[(10.5, 17.0), (16.0, 22.5), (21.5, 17.0)], false, sw, col);
        }
        ToolbarIcon::Stop => {
            let col = pick(Color32::from_rgb(206, 96, 96));
            c.stroke_circle(16.0, 16.0, 13.5, sw, col);
            c.stroke_rounded_rect(10.8, 10.8, 10.4, 10.4, 1.8, sw, col);
        }
        ToolbarIcon::StopAll => {
            let col = pick(Color32::from_rgb(198, 94, 100));
            // Clean raised hand outline
            c.stroke_arc(16.5, 20.5, 8.5, 10.0, 175.0, sw, col);
            // 4 fingers
            c.stroke_rounded_rect(9.0, 6.0, 3.6, 12.0, 1.8, 1.45, col);
            c.stroke_rounded_rect(12.9, 3.0, 3.6, 14.5, 1.8, 1.45, col);
            c.stroke_rounded_rect(16.8, 3.8, 3.6, 13.8, 1.8, 1.45, col);
            c.stroke_rounded_rect(20.7, 7.2, 3.5, 11.2, 1.75, 1.45, col);
            // Thumb
            c.stroke_polyline(&[(8.8, 22.0), (4.0, 15.6), (6.5, 13.2), (9.6, 17.6)], false, 1.45, col);
        }
        ToolbarIcon::Delete => {
            let col = pick(Color32::from_rgb(218, 98, 86));
            // Handle & lid
            c.stroke_rounded_rect(12.5, 3.0, 7.0, 3.4, 1.2, 1.45, col);
            c.stroke_capsule(5.5, 7.0, 26.5, 7.0, sw, col);
            // Tapered body
            c.stroke_polyline(&[(8.0, 7.5), (9.8, 27.5), (22.2, 27.5), (24.0, 7.5)], false, sw, col);
            // Clean inner ribs
            c.stroke_capsule(13.0, 12.0, 13.5, 23.0, 1.35, col);
            c.stroke_capsule(16.0, 12.0, 16.0, 23.0, 1.35, col);
            c.stroke_capsule(19.0, 12.0, 18.5, 23.0, 1.35, col);
        }
        ToolbarIcon::DeleteCompleted => {
            let col = pick(Color32::from_rgb(202, 62, 126));
            c.stroke_rounded_rect(12.5, 3.0, 7.0, 3.4, 1.2, 1.45, col);
            c.stroke_capsule(5.5, 7.0, 26.5, 7.0, sw, col);
            c.stroke_polyline(&[(8.0, 7.5), (9.8, 27.5), (22.2, 27.5), (24.0, 7.5)], false, sw, col);
            // Smooth checkmark inside
            c.stroke_polyline(&[(11.8, 17.5), (15.0, 21.0), (20.8, 13.8)], false, 1.8, col);
        }
        ToolbarIcon::Options => {
            let col = pick(Color32::from_rgb(108, 92, 196));
            let n = 8usize;
            let outer = 13.6_f32;
            let inner = 10.2_f32;
            let mut pts = Vec::with_capacity(n * 4);
            for i in 0..n {
                let a0 = (i as f32 / n as f32) * std::f32::consts::TAU;
                let step = std::f32::consts::TAU / n as f32;
                let angles = [a0, a0 + step * 0.22, a0 + step * 0.48, a0 + step * 0.70];
                let radii = [inner, outer, outer, inner];
                for (a, r) in angles.iter().zip(radii.iter()) {
                    pts.push((16.0 + a.cos() * r, 16.0 + a.sin() * r));
                }
            }
            c.stroke_polyline(&pts, true, 1.55, col);
            c.stroke_circle(16.0, 16.0, 5.2, 1.55, col);
        }
        ToolbarIcon::Scheduler => {
            let col = pick(Color32::from_rgb(154, 108, 168));
            let hands = pick(Color32::from_rgb(212, 112, 104));
            // Outer dial
            c.stroke_circle(16.0, 17.0, 11.4, sw, col);
            // Twin bells
            c.stroke_arc(7.5, 8.2, 4.6, 155.0, 295.0, sw, col);
            c.stroke_arc(24.5, 8.2, 4.6, 245.0, 385.0, sw, col);
            // Little feet
            c.stroke_capsule(8.0, 26.2, 6.2, 28.8, sw, col);
            c.stroke_capsule(24.0, 26.2, 25.8, 28.8, sw, col);
            // 4 tick dots
            c.fill_circle(16.0, 9.0, 1.0, col);
            c.fill_circle(16.0, 25.0, 1.0, col);
            c.fill_circle(8.0, 17.0, 1.0, col);
            c.fill_circle(24.0, 17.0, 1.0, col);
            // Clock hands
            c.stroke_capsule(16.0, 17.0, 16.0, 11.0, 1.65, hands);
            c.stroke_capsule(16.0, 17.0, 20.6, 19.6, 1.65, hands);
            c.fill_circle(16.0, 17.0, 1.5, hands);
        }
        ToolbarIcon::StartQueue => {
            let col = pick(Color32::from_rgb(80, 156, 176));
            let fill = pick(Color32::from_rgba_unmultiplied(110, 190, 208, 30));
            c.stroke_rounded_rect(4.0, 4.0, 16.5, 16.5, 2.0, 1.5, col);
            c.fill_rounded_rect(9.0, 9.0, 16.5, 16.5, 2.0, fill);
            c.stroke_rounded_rect(9.0, 9.0, 16.5, 16.5, 2.0, 1.5, col);
            // Bold teal down arrow overlapping bottom-right
            let bg_clear = Color32::from_rgb(246, 246, 246);
            c.fill_rounded_rect(19.5, 15.5, 8.5, 13.5, 2.0, bg_clear);
            c.stroke_capsule(23.8, 16.5, 23.8, 28.0, 1.75, col);
            c.stroke_polyline(&[(19.0, 23.5), (23.8, 28.2), (28.6, 23.5)], false, 1.75, col);
        }
        ToolbarIcon::StopQueue => {
            let col = pick(Color32::from_rgb(142, 102, 168));
            let accent = pick(Color32::from_rgb(198, 78, 126));
            c.stroke_rounded_rect(4.0, 4.0, 16.5, 16.5, 2.0, 1.5, col);
            c.stroke_rounded_rect(9.0, 9.0, 16.5, 16.5, 2.0, 1.5, col);
            c.fill_rounded_rect(18.0, 18.0, 11.0, 11.0, 1.6, Color32::from_rgb(246, 246, 246));
            c.stroke_rounded_rect(19.0, 19.0, 9.0, 9.0, 1.5, 1.85, accent);
        }
        ToolbarIcon::TellAFriend => {
            let col = pick(Color32::from_rgb(100, 118, 202));
            // Wrist cuff
            c.stroke_rounded_rect(4.0, 14.0, 6.2, 13.5, 1.2, 1.55, col);
            // Smooth thumbs-up silhouette
            let pts = [
                (10.2, 15.2),
                (15.2, 4.8),
                (17.8, 5.2),
                (18.2, 7.6),
                (17.0, 12.6),
                (26.4, 12.6),
                (28.0, 14.8),
                (26.8, 25.0),
                (24.6, 27.2),
                (10.2, 27.2),
            ];
            c.stroke_polyline(&pts, true, 1.55, col);
        }
    }

    let name = format!("tb_{icon:?}_{enabled}");
    c.upload(ctx, &name)
}

#[derive(Clone, Copy)]
enum FolderBadge {
    None,
    DownGreen,
    CheckGreen,
    QueueClock,
}

fn build_folder_tex(
    ctx: &egui::Context,
    name: &str,
    fill: Color32,
    badge: FolderBadge,
) -> TextureHandle {
    let mut c = Canvas::new(16, 16);
    let border = Color32::from_rgb(168, 128, 42);
    let highlight = Color32::from_rgb(255, 232, 142);

    // Back tab
    c.fill_rounded_rect(1.0, 2.5, 6.5, 3.8, 0.8, Color32::from_rgb(232, 186, 68));
    c.stroke_rounded_rect(1.0, 2.5, 6.5, 3.8, 0.8, 0.9, border);
    // Main body
    c.fill_rounded_rect(1.0, 4.5, 14.0, 9.5, 1.0, fill);
    c.fill_rect(2.0, 5.4, 14.0, 6.8, highlight);
    c.stroke_rounded_rect(1.0, 4.5, 14.0, 9.5, 1.0, 0.95, border);

    match badge {
        FolderBadge::None => {}
        FolderBadge::DownGreen => {
            c.fill_circle(11.6, 11.2, 3.8, Color32::from_rgb(48, 168, 56));
            c.stroke_circle(11.6, 11.2, 3.8, 0.8, Color32::from_rgb(20, 96, 26));
            c.stroke_capsule(11.6, 9.0, 11.6, 13.0, 1.2, Color32::WHITE);
            c.stroke_polyline(&[(9.8, 11.6), (11.6, 13.4), (13.4, 11.6)], false, 1.1, Color32::WHITE);
        }
        FolderBadge::CheckGreen => {
            c.fill_circle(11.6, 11.2, 3.8, Color32::from_rgb(46, 128, 218));
            c.stroke_circle(11.6, 11.2, 3.8, 0.8, Color32::from_rgb(18, 68, 140));
            c.stroke_polyline(&[(9.6, 11.4), (11.0, 12.9), (13.7, 9.8)], false, 1.2, Color32::WHITE);
        }
        FolderBadge::QueueClock => {
            c.fill_circle(11.6, 11.2, 3.8, Color32::WHITE);
            c.stroke_circle(11.6, 11.2, 3.8, 0.9, Color32::from_rgb(64, 110, 168));
            c.stroke_capsule(11.6, 11.2, 11.6, 9.0, 0.9, Color32::from_rgb(40, 80, 140));
            c.stroke_capsule(11.6, 11.2, 13.4, 11.8, 0.9, Color32::from_rgb(40, 80, 140));
        }
    }

    c.upload(ctx, name)
}

fn build_tree_compressed(ctx: &egui::Context) -> TextureHandle {
    let mut c = Canvas::new(16, 16);
    c.fill_rounded_rect(2.5, 1.5, 11.0, 13.0, 1.2, Color32::from_rgb(248, 224, 132));
    c.stroke_rounded_rect(2.5, 1.5, 11.0, 13.0, 1.2, 1.0, Color32::from_rgb(168, 128, 42));
    // Zipper track down middle
    for i in 0..5 {
        let y = 3.2 + i as f32 * 2.1;
        c.fill_rect(6.8, y, 8.2, y + 1.0, Color32::from_rgb(90, 90, 90));
        c.fill_rect(8.0, y + 1.0, 9.4, y + 2.0, Color32::from_rgb(130, 130, 130));
    }
    c.fill_rounded_rect(6.8, 10.6, 2.6, 3.0, 0.6, Color32::from_rgb(180, 180, 188));
    c.stroke_rounded_rect(6.8, 10.6, 2.6, 3.0, 0.6, 0.7, Color32::from_rgb(70, 70, 80));
    c.upload(ctx, "tree_compressed")
}

fn build_tree_video(ctx: &egui::Context) -> TextureHandle {
    let mut c = Canvas::new(16, 16);
    c.fill_rounded_rect(1.5, 2.5, 13.0, 11.0, 1.0, Color32::from_rgb(66, 146, 186));
    c.stroke_rounded_rect(1.5, 2.5, 13.0, 11.0, 1.0, 1.0, Color32::from_rgb(32, 82, 112));
    // Sprocket holes top/bottom
    for i in 0..4 {
        let x = 2.8 + i as f32 * 2.9;
        c.fill_rect(x, 3.7, x + 1.6, 5.0, Color32::WHITE);
        c.fill_rect(x, 11.0, x + 1.6, 12.3, Color32::WHITE);
    }
    // Center frame
    c.fill_rect(3.2, 6.0, 12.8, 10.0, Color32::from_rgb(232, 246, 255));
    c.fill_triangle((6.8, 6.8), (6.8, 9.2), (10.2, 8.0), Color32::from_rgb(40, 110, 168));
    c.upload(ctx, "tree_video")
}

fn build_tree_grabber(ctx: &egui::Context) -> TextureHandle {
    let mut c = Canvas::new(16, 16);
    c.fill_circle(8.0, 8.0, 6.2, Color32::from_rgb(42, 138, 214));
    c.stroke_circle(8.0, 8.0, 6.2, 0.9, Color32::from_rgb(18, 76, 138));
    c.stroke_capsule(4.5, 8.0, 11.5, 8.0, 1.6, Color32::WHITE);
    c.stroke_arc(8.0, 8.0, 3.5, 35.0, 320.0, 1.5, Color32::WHITE);
    c.upload(ctx, "tree_grabber")
}

fn build_file_tex(ctx: &egui::Context, kind: FileIconKind, size: usize, name: &str) -> TextureHandle {
    let mut c = Canvas::new(size, size);
    let s = size as f32;
    let sw = if size <= 16 { 0.95 } else { 1.8 };

    match kind {
        FileIconKind::Archive => {
            // Iconic WinRAR stacked books: magenta top, blue mid, green bottom + cream pages + gold belt
            let lx = s * 0.14;
            let bw = s * 0.72;
            let bh = s * 0.25;
            let books = [
                (s * 0.10, Color32::from_rgb(174, 42, 140), Color32::from_rgb(88, 18, 72)),
                (s * 0.37, Color32::from_rgb(44, 88, 196), Color32::from_rgb(20, 42, 108)),
                (s * 0.64, Color32::from_rgb(54, 152, 56), Color32::from_rgb(24, 78, 26)),
            ];
            for (y, fill, edge) in books {
                c.fill_rounded_rect(lx, y, bw, bh, s * 0.06, fill);
                c.fill_rect(lx + bw * 0.08, y + bh * 0.34, lx + bw * 0.92, y + bh * 0.64, Color32::from_rgb(248, 240, 212));
                c.stroke_rounded_rect(lx, y, bw, bh, s * 0.06, sw, edge);
            }
            // Gold belt
            let belt_w = s * 0.18;
            let bx = (s - belt_w) * 0.5;
            c.fill_rect(bx, s * 0.08, bx + belt_w, s * 0.91, Color32::from_rgb(220, 158, 34));
            c.stroke_rounded_rect(bx, s * 0.08, belt_w, s * 0.83, s * 0.03, sw * 0.85, Color32::from_rgb(122, 78, 10));
            // Buckle
            let bk_w = belt_w + s * 0.12;
            let bk_h = s * 0.20;
            c.fill_rounded_rect((s - bk_w) * 0.5, (s - bk_h) * 0.5, bk_w, bk_h, s * 0.04, Color32::from_rgb(248, 212, 92));
            c.stroke_rounded_rect((s - bk_w) * 0.5, (s - bk_h) * 0.5, bk_w, bk_h, s * 0.04, sw * 0.85, Color32::from_rgb(112, 72, 8));
        }
        FileIconKind::Pdf => {
            let x = s * 0.12;
            let y = s * 0.06;
            let w = s * 0.76;
            let h = s * 0.88;
            c.fill_rounded_rect(x, y, w, h, s * 0.05, Color32::WHITE);
            c.stroke_rounded_rect(x, y, w, h, s * 0.05, sw, Color32::from_rgb(210, 82, 24));
            // Orange-red PDF ribbon loop
            c.stroke_circle(s * 0.5, s * 0.36, s * 0.16, sw * 1.15, Color32::from_rgb(230, 76, 18));
            // Solid orange bottom band
            c.fill_rect(x, s * 0.58, x + w, y + h, Color32::from_rgb(230, 76, 18));
            // Minimal white bars simulating crisp PDF mark
            let bar_y = s * 0.73;
            c.fill_rect(x + w * 0.18, bar_y, x + w * 0.32, bar_y + s * 0.11, Color32::WHITE);
            c.fill_rect(x + w * 0.43, bar_y, x + w * 0.57, bar_y + s * 0.11, Color32::WHITE);
            c.fill_rect(x + w * 0.68, bar_y, x + w * 0.82, bar_y + s * 0.11, Color32::WHITE);
        }
        FileIconKind::Video => {
            c.fill_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.10, Color32::from_rgb(240, 246, 252));
            c.stroke_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.10, sw, Color32::from_rgb(68, 108, 148));
            c.fill_circle(s * 0.5, s * 0.5, s * 0.28, Color32::from_rgb(44, 126, 208));
            c.fill_triangle(
                (s * 0.42, s * 0.35),
                (s * 0.42, s * 0.65),
                (s * 0.66, s * 0.50),
                Color32::WHITE,
            );
        }
        FileIconKind::Music => {
            let blue = Color32::from_rgb(36, 108, 204);
            let stem = if size <= 16 { 1.3 } else { 3.2 };
            c.stroke_capsule(s * 0.34, s * 0.26, s * 0.34, s * 0.72, stem, blue);
            c.stroke_capsule(s * 0.72, s * 0.18, s * 0.72, s * 0.64, stem, blue);
            c.stroke_capsule(s * 0.34, s * 0.26, s * 0.72, s * 0.18, stem * 1.3, blue);
            c.fill_circle(s * 0.26, s * 0.74, s * 0.14, blue);
            c.fill_circle(s * 0.64, s * 0.66, s * 0.14, blue);
        }
        FileIconKind::Program => {
            c.fill_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.07, Color32::WHITE);
            c.fill_rect(s * 0.08, s * 0.12, s * 0.92, s * 0.34, Color32::from_rgb(70, 96, 188));
            c.stroke_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.07, sw, Color32::from_rgb(48, 62, 128));
            c.fill_circle(s * 0.5, s * 0.60, s * 0.16, Color32::from_rgb(218, 108, 68));
            c.stroke_circle(s * 0.5, s * 0.60, s * 0.16, sw * 0.7, Color32::from_rgb(120, 48, 22));
        }
        FileIconKind::Document => {
            c.fill_rounded_rect(s * 0.14, s * 0.08, s * 0.72, s * 0.84, s * 0.05, Color32::WHITE);
            c.stroke_rounded_rect(s * 0.14, s * 0.08, s * 0.72, s * 0.84, s * 0.05, sw, Color32::from_rgb(120, 134, 152));
            for i in 0..4 {
                let y = s * (0.28 + i as f32 * 0.16);
                c.stroke_capsule(s * 0.27, y, s * 0.73, y, if size <= 16 { 0.85 } else { 2.0 }, Color32::from_rgb(112, 146, 192));
            }
        }
    }

    c.upload(ctx, name)
}

fn build_options_header(ctx: &egui::Context) -> TextureHandle {
    let mut c = Canvas::new(32, 32);
    // Blue globe with green continent
    c.fill_circle(16.5, 13.5, 9.2, Color32::from_rgb(38, 132, 214));
    c.fill_circle(18.8, 11.2, 4.4, Color32::from_rgb(76, 192, 92));
    c.stroke_circle(16.5, 13.5, 9.2, 1.1, Color32::from_rgb(20, 72, 132));
    // Classic monitor on left
    c.fill_rounded_rect(2.5, 12.0, 12.5, 9.5, 1.2, Color32::from_rgb(230, 236, 244));
    c.fill_rect(4.2, 13.6, 13.3, 19.8, Color32::from_rgb(78, 150, 224));
    c.stroke_rounded_rect(2.5, 12.0, 12.5, 9.5, 1.2, 1.1, Color32::from_rgb(80, 92, 112));
    c.fill_rect(6.8, 21.5, 10.8, 23.5, Color32::from_rgb(150, 158, 170));
    // Crisp green arrow right
    c.stroke_capsule(11.5, 22.8, 23.0, 22.8, 3.6, Color32::from_rgb(24, 156, 42));
    c.fill_triangle((20.5, 16.5), (20.5, 29.0), (29.8, 22.8), Color32::from_rgb(32, 182, 52));
    c.stroke_polyline(&[(20.5, 16.5), (20.5, 29.0), (29.8, 22.8)], true, 1.0, Color32::from_rgb(12, 82, 18));
    c.upload(ctx, "options_header_32")
}
