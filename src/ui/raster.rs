use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarIcon {
    AddUrl = 0,
    Resume = 1,
    Stop = 2,
    StopAll = 3,
    Delete = 4,
    DeleteCompleted = 5,
    Options = 6,
    Scheduler = 7,
    StartQueue = 8,
    StopQueue = 9,
    TellAFriend = 10,
}

pub const ALL_TOOLBAR_ICONS: [ToolbarIcon; 11] = [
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileIconKind {
    Archive = 0,
    Pdf = 1,
    Video = 2,
    Music = 3,
    Program = 4,
    Document = 5,
}

pub const ALL_FILE_KINDS: [FileIconKind; 6] = [
    FileIconKind::Archive,
    FileIconKind::Pdf,
    FileIconKind::Video,
    FileIconKind::Music,
    FileIconKind::Program,
    FileIconKind::Document,
];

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

#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Col {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

impl Col {
    const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    const WHITE: Self = Self::rgb(255, 255, 255);
}

struct Canvas {
    w: usize,
    h: usize,
    ss: usize,
    buf: Vec<[f32; 4]>,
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

    fn blend(&mut self, x: i32, y: i32, col: Col, coverage: f32) {
        let sw = (self.w * self.ss) as i32;
        let sh = (self.h * self.ss) as i32;
        if x < 0 || y < 0 || x >= sw || y >= sh || coverage <= 0.0 {
            return;
        }
        let a = (col.a as f32 / 255.0) * coverage.clamp(0.0, 1.0);
        if a <= 0.0001 {
            return;
        }
        let sr = (col.r as f32 / 255.0) * a;
        let sg = (col.g as f32 / 255.0) * a;
        let sb = (col.b as f32 / 255.0) * a;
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

    fn fill_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, col: Col) {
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

    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Col) {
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
        col: Col,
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

    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, col: Col) {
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

    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, thickness: f32, col: Col) {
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
        col: Col,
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

    fn stroke_capsule(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, col: Col) {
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

    fn fill_triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), col: Col) {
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
                if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                    self.blend(px, py, col, 1.0);
                }
            }
        }
    }

    fn stroke_polyline(&mut self, pts: &[(f32, f32)], closed: bool, thickness: f32, col: Col) {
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

    fn finish(self) -> RgbaImage {
        let mut rgba = Vec::with_capacity(self.w * self.h * 4);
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
                    rgba.push(((pr / pa).clamp(0.0, 1.0) * 255.0).round() as u8);
                    rgba.push(((pg / pa).clamp(0.0, 1.0) * 255.0).round() as u8);
                    rgba.push(((pb / pa).clamp(0.0, 1.0) * 255.0).round() as u8);
                    rgba.push((pa.clamp(0.0, 1.0) * 255.0).round() as u8);
                } else {
                    rgba.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
        RgbaImage {
            w: self.w,
            h: self.h,
            rgba,
        }
    }
}

pub fn render_toolbar_icon(icon: ToolbarIcon, enabled: bool) -> RgbaImage {
    let mut c = Canvas::new(36, 36);
    let dis = Col::rgb(168, 168, 168);
    let pick = |col: Col| if enabled { col } else { dis };
    let sw = 1.55_f32;

    match icon {
        ToolbarIcon::AddUrl => {
            let col = pick(Col::rgb(79, 166, 154));
            if enabled {
                let fill = Col::rgb(227, 245, 242);
                c.fill_rect(13.8, 3.8, 22.2, 32.2, fill);
                c.fill_rect(3.8, 13.8, 32.2, 22.2, fill);
            }
            let pts = [
                (13.8, 3.6),
                (22.2, 3.6),
                (22.2, 13.8),
                (32.4, 13.8),
                (32.4, 22.2),
                (22.2, 22.2),
                (22.2, 32.4),
                (13.8, 32.4),
                (13.8, 22.2),
                (3.6, 22.2),
                (3.6, 13.8),
                (13.8, 13.8),
            ];
            c.stroke_polyline(&pts, true, sw, col);
        }
        ToolbarIcon::Resume => {
            let col = pick(Col::rgb(72, 156, 184));
            if enabled {
                c.fill_circle(18.0, 18.0, 14.5, Col::rgb(228, 243, 248));
            }
            c.stroke_circle(18.0, 18.0, 14.6, sw, col);
            c.stroke_capsule(18.0, 9.5, 18.0, 24.5, sw, col);
            c.stroke_polyline(&[(11.8, 19.0), (18.0, 25.2), (24.2, 19.0)], false, sw, col);
        }
        ToolbarIcon::Stop => {
            let col = pick(Col::rgb(200, 98, 98));
            if enabled {
                c.fill_circle(18.0, 18.0, 14.5, Col::rgb(251, 234, 234));
            }
            c.stroke_circle(18.0, 18.0, 14.6, sw, col);
            c.stroke_rounded_rect(12.2, 12.2, 11.6, 11.6, 2.0, sw, col);
        }
        ToolbarIcon::StopAll => {
            let col = pick(Col::rgb(200, 98, 104));
            if enabled {
                let fill = Col::rgb(251, 236, 238);
                c.fill_circle(18.5, 22.8, 9.2, fill);
                c.fill_rounded_rect(10.0, 7.2, 4.0, 13.0, 2.0, fill);
                c.fill_rounded_rect(14.3, 4.0, 4.0, 15.8, 2.0, fill);
                c.fill_rounded_rect(18.6, 4.8, 4.0, 15.0, 2.0, fill);
                c.fill_rounded_rect(22.9, 8.6, 3.8, 12.2, 1.9, fill);
            }
            c.stroke_arc(18.5, 23.0, 9.2, 8.0, 175.0, sw, col);
            c.stroke_rounded_rect(10.0, 7.0, 4.0, 13.2, 2.0, 1.4, col);
            c.stroke_rounded_rect(14.3, 3.8, 4.0, 16.0, 2.0, 1.4, col);
            c.stroke_rounded_rect(18.6, 4.6, 4.0, 15.2, 2.0, 1.4, col);
            c.stroke_rounded_rect(22.9, 8.4, 3.8, 12.4, 1.9, 1.4, col);
            c.stroke_polyline(&[(9.8, 24.4), (4.4, 17.5), (7.2, 14.8), (10.6, 19.6)], false, 1.4, col);
        }
        ToolbarIcon::Delete => {
            let col = pick(Col::rgb(214, 104, 92));
            if enabled {
                c.fill_rounded_rect(9.4, 8.8, 17.2, 21.8, 1.6, Col::rgb(251, 236, 232));
            }
            c.stroke_rounded_rect(14.0, 3.6, 8.0, 3.8, 1.4, 1.4, col);
            c.stroke_capsule(6.4, 8.0, 29.6, 8.0, sw, col);
            c.stroke_polyline(&[(9.0, 8.5), (10.8, 30.8), (25.2, 30.8), (27.0, 8.5)], false, sw, col);
            c.stroke_capsule(14.6, 13.4, 15.2, 26.0, 1.3, col);
            c.stroke_capsule(18.0, 13.4, 18.0, 26.0, 1.3, col);
            c.stroke_capsule(21.4, 13.4, 20.8, 26.0, 1.3, col);
        }
        ToolbarIcon::DeleteCompleted => {
            let col = pick(Col::rgb(196, 68, 126));
            if enabled {
                c.fill_rounded_rect(9.4, 8.8, 17.2, 21.8, 1.6, Col::rgb(252, 234, 242));
            }
            c.stroke_rounded_rect(14.0, 3.6, 8.0, 3.8, 1.4, 1.4, col);
            c.stroke_capsule(6.4, 8.0, 29.6, 8.0, sw, col);
            c.stroke_polyline(&[(9.0, 8.5), (10.8, 30.8), (25.2, 30.8), (27.0, 8.5)], false, sw, col);
            c.stroke_polyline(&[(13.2, 19.8), (16.8, 23.6), (23.2, 15.6)], false, 1.8, col);
        }
        ToolbarIcon::Options => {
            let col = pick(Col::rgb(111, 98, 196));
            if enabled {
                c.fill_circle(18.0, 18.0, 11.4, Col::rgb(236, 234, 249));
            }
            let n = 8usize;
            let outer = 15.0_f32;
            let inner = 11.2_f32;
            let mut pts = Vec::with_capacity(n * 4);
            for i in 0..n {
                let a0 = (i as f32 / n as f32) * std::f32::consts::TAU;
                let step = std::f32::consts::TAU / n as f32;
                let angles = [a0, a0 + step * 0.22, a0 + step * 0.48, a0 + step * 0.70];
                let radii = [inner, outer, outer, inner];
                for (a, r) in angles.iter().zip(radii.iter()) {
                    pts.push((18.0 + a.cos() * r, 18.0 + a.sin() * r));
                }
            }
            c.stroke_polyline(&pts, true, 1.5, col);
            if enabled {
                c.fill_circle(18.0, 18.0, 5.6, Col::rgb(240, 240, 240));
            }
            c.stroke_circle(18.0, 18.0, 5.8, 1.5, col);
        }
        ToolbarIcon::Scheduler => {
            let col = pick(Col::rgb(154, 108, 168));
            let hands = pick(Col::rgb(212, 114, 104));
            if enabled {
                c.fill_circle(18.0, 19.0, 12.6, Col::rgb(243, 236, 246));
            }
            c.stroke_circle(18.0, 19.0, 12.7, sw, col);
            c.stroke_arc(8.4, 9.2, 5.0, 155.0, 295.0, sw, col);
            c.stroke_arc(27.6, 9.2, 5.0, 245.0, 385.0, sw, col);
            c.stroke_capsule(9.0, 29.2, 7.0, 32.2, sw, col);
            c.stroke_capsule(27.0, 29.2, 29.0, 32.2, sw, col);
            c.fill_circle(18.0, 10.0, 1.1, col);
            c.fill_circle(18.0, 28.0, 1.1, col);
            c.fill_circle(9.0, 19.0, 1.1, col);
            c.fill_circle(27.0, 19.0, 1.1, col);
            c.stroke_capsule(18.0, 19.0, 18.0, 12.5, 1.6, hands);
            c.stroke_capsule(18.0, 19.0, 23.0, 22.0, 1.6, hands);
            c.fill_circle(18.0, 19.0, 1.6, hands);
        }
        ToolbarIcon::StartQueue => {
            let col = pick(Col::rgb(84, 158, 180));
            if enabled {
                c.fill_rounded_rect(4.5, 4.5, 18.5, 18.5, 2.0, Col::rgb(231, 244, 247));
            }
            c.stroke_rounded_rect(4.5, 4.5, 18.5, 18.5, 2.0, 1.45, col);
            if enabled {
                c.fill_rounded_rect(10.0, 10.0, 18.5, 18.5, 2.0, Col::rgb(231, 244, 247));
            } else {
                c.fill_rounded_rect(10.0, 10.0, 18.5, 18.5, 2.0, Col::rgb(240, 240, 240));
            }
            c.stroke_rounded_rect(10.0, 10.0, 18.5, 18.5, 2.0, 1.45, col);
            c.fill_rounded_rect(22.0, 17.5, 9.5, 14.5, 2.0, Col::rgb(240, 240, 240));
            c.stroke_capsule(26.8, 18.5, 26.8, 31.2, 1.7, col);
            c.stroke_polyline(&[(21.5, 26.2), (26.8, 31.5), (32.1, 26.2)], false, 1.7, col);
        }
        ToolbarIcon::StopQueue => {
            let col = pick(Col::rgb(142, 106, 168));
            let accent = pick(Col::rgb(196, 76, 126));
            if enabled {
                c.fill_rounded_rect(4.5, 4.5, 18.5, 18.5, 2.0, Col::rgb(239, 234, 245));
            }
            c.stroke_rounded_rect(4.5, 4.5, 18.5, 18.5, 2.0, 1.45, col);
            if enabled {
                c.fill_rounded_rect(10.0, 10.0, 18.5, 18.5, 2.0, Col::rgb(251, 234, 240));
            } else {
                c.fill_rounded_rect(10.0, 10.0, 18.5, 18.5, 2.0, Col::rgb(240, 240, 240));
            }
            c.stroke_rounded_rect(10.0, 10.0, 18.5, 18.5, 2.0, 1.45, col);
            c.fill_rounded_rect(20.0, 20.0, 12.2, 12.2, 1.8, Col::rgb(240, 240, 240));
            if enabled {
                c.fill_rounded_rect(21.2, 21.2, 9.8, 9.8, 1.5, Col::rgb(251, 234, 240));
            }
            c.stroke_rounded_rect(21.2, 21.2, 9.8, 9.8, 1.5, 1.8, accent);
        }
        ToolbarIcon::TellAFriend => {
            let col = pick(Col::rgb(107, 122, 201));
            if enabled {
                let fill = Col::rgb(234, 239, 249);
                c.fill_rounded_rect(4.6, 15.8, 6.8, 14.8, 1.2, fill);
                c.fill_rounded_rect(11.4, 14.2, 19.2, 16.4, 3.0, fill);
                c.fill_rounded_rect(15.2, 5.4, 5.0, 10.0, 2.4, fill);
            }
            c.stroke_rounded_rect(4.6, 15.8, 6.8, 14.8, 1.2, 1.5, col);
            let pts = [
                (11.4, 17.0),
                (17.0, 5.4),
                (19.8, 5.8),
                (20.4, 8.6),
                (19.0, 14.2),
                (29.2, 14.2),
                (31.2, 16.5),
                (29.8, 28.0),
                (27.2, 30.6),
                (11.4, 30.6),
            ];
            c.stroke_polyline(&pts, true, 1.5, col);
            // 3 subtle horizontal finger-crease marks matching IDM live ref!
            c.stroke_capsule(24.5, 18.4, 29.8, 18.4, 1.0, col);
            c.stroke_capsule(24.2, 22.4, 29.4, 22.4, 1.0, col);
            c.stroke_capsule(23.8, 26.4, 28.8, 26.4, 1.0, col);
        }
    }
    c.finish()
}

#[derive(Clone, Copy)]
enum FolderBadge {
    None,
    DownGreen,
    CheckBlue,
    QueueClock,
}

fn render_folder(badge: FolderBadge) -> RgbaImage {
    let mut c = Canvas::new(16, 16);
    let border = Col::rgb(168, 128, 42);
    let fill = Col::rgb(245, 208, 92);
    let highlight = Col::rgb(255, 232, 142);

    c.fill_rounded_rect(1.0, 2.5, 6.5, 3.8, 0.8, Col::rgb(232, 186, 68));
    c.stroke_rounded_rect(1.0, 2.5, 6.5, 3.8, 0.8, 0.9, border);
    c.fill_rounded_rect(1.0, 4.5, 14.0, 9.5, 1.0, fill);
    c.fill_rect(2.0, 5.4, 14.0, 6.8, highlight);
    c.stroke_rounded_rect(1.0, 4.5, 14.0, 9.5, 1.0, 0.95, border);

    match badge {
        FolderBadge::None => {}
        FolderBadge::DownGreen => {
            c.fill_circle(11.6, 11.2, 3.8, Col::rgb(48, 168, 56));
            c.stroke_circle(11.6, 11.2, 3.8, 0.8, Col::rgb(20, 96, 26));
            c.stroke_capsule(11.6, 9.0, 11.6, 13.0, 1.2, Col::WHITE);
            c.stroke_polyline(&[(9.8, 11.6), (11.6, 13.4), (13.4, 11.6)], false, 1.1, Col::WHITE);
        }
        FolderBadge::CheckBlue => {
            c.fill_circle(11.6, 11.2, 3.8, Col::rgb(46, 128, 218));
            c.stroke_circle(11.6, 11.2, 3.8, 0.8, Col::rgb(18, 68, 140));
            c.stroke_polyline(&[(9.6, 11.4), (11.0, 12.9), (13.7, 9.8)], false, 1.2, Col::WHITE);
        }
        FolderBadge::QueueClock => {
            c.fill_circle(11.6, 11.2, 3.8, Col::WHITE);
            c.stroke_circle(11.6, 11.2, 3.8, 0.9, Col::rgb(64, 110, 168));
            c.stroke_capsule(11.6, 11.2, 11.6, 9.0, 0.9, Col::rgb(40, 80, 140));
            c.stroke_capsule(11.6, 11.2, 13.4, 11.8, 0.9, Col::rgb(40, 80, 140));
        }
    }
    c.finish()
}

fn render_tree_compressed() -> RgbaImage {
    let mut c = Canvas::new(16, 16);
    c.fill_rounded_rect(2.5, 1.5, 11.0, 13.0, 1.2, Col::rgb(248, 224, 132));
    c.stroke_rounded_rect(2.5, 1.5, 11.0, 13.0, 1.2, 1.0, Col::rgb(168, 128, 42));
    for i in 0..5 {
        let y = 3.2 + i as f32 * 2.1;
        c.fill_rect(6.8, y, 8.2, y + 1.0, Col::rgb(90, 90, 90));
        c.fill_rect(8.0, y + 1.0, 9.4, y + 2.0, Col::rgb(130, 130, 130));
    }
    c.fill_rounded_rect(6.8, 10.6, 2.6, 3.0, 0.6, Col::rgb(180, 180, 188));
    c.stroke_rounded_rect(6.8, 10.6, 2.6, 3.0, 0.6, 0.7, Col::rgb(70, 70, 80));
    c.finish()
}

fn render_tree_video() -> RgbaImage {
    let mut c = Canvas::new(16, 16);
    c.fill_rounded_rect(1.5, 2.5, 13.0, 11.0, 1.0, Col::rgb(66, 146, 186));
    c.stroke_rounded_rect(1.5, 2.5, 13.0, 11.0, 1.0, 1.0, Col::rgb(32, 82, 112));
    for i in 0..4 {
        let x = 2.8 + i as f32 * 2.9;
        c.fill_rect(x, 3.7, x + 1.6, 5.0, Col::WHITE);
        c.fill_rect(x, 11.0, x + 1.6, 12.3, Col::WHITE);
    }
    c.fill_rect(3.2, 6.0, 12.8, 10.0, Col::rgb(232, 246, 255));
    c.fill_triangle((6.8, 6.8), (6.8, 9.2), (10.2, 8.0), Col::rgb(40, 110, 168));
    c.finish()
}

fn render_tree_grabber() -> RgbaImage {
    // Classic yellow folder with blue 'e' globe badge matching IDM 6.43 live ref!
    let mut c = Canvas::new(16, 16);
    let border = Col::rgb(168, 128, 42);
    c.fill_rounded_rect(1.0, 2.5, 6.5, 3.8, 0.8, Col::rgb(232, 186, 68));
    c.stroke_rounded_rect(1.0, 2.5, 6.5, 3.8, 0.8, 0.85, border);
    c.fill_rounded_rect(1.0, 4.5, 13.2, 9.5, 1.0, Col::rgb(245, 208, 92));
    c.fill_rect(2.0, 5.4, 13.2, 6.6, Col::rgb(255, 232, 142));
    c.stroke_rounded_rect(1.0, 4.5, 13.2, 9.5, 1.0, 0.9, border);
    // Blue 'e' globe badge on bottom-right
    c.fill_circle(11.0, 10.6, 4.3, Col::rgb(42, 138, 214));
    c.stroke_circle(11.0, 10.6, 4.3, 0.75, Col::rgb(18, 76, 138));
    c.stroke_capsule(8.6, 10.6, 13.4, 10.6, 1.1, Col::WHITE);
    c.stroke_arc(11.0, 10.6, 2.3, 30.0, 320.0, 1.0, Col::WHITE);
    c.finish()
}

pub fn render_file_icon(kind: FileIconKind, size: usize) -> RgbaImage {
    let mut c = Canvas::new(size, size);
    let s = size as f32;
    let sw = if size <= 16 { 0.95 } else { 1.8 };

    match kind {
        FileIconKind::Archive => {
            let lx = s * 0.14;
            let bw = s * 0.72;
            let bh = s * 0.25;
            let books = [
                (s * 0.10, Col::rgb(174, 42, 140), Col::rgb(88, 18, 72)),
                (s * 0.37, Col::rgb(44, 88, 196), Col::rgb(20, 42, 108)),
                (s * 0.64, Col::rgb(54, 152, 56), Col::rgb(24, 78, 26)),
            ];
            for (y, fill, edge) in books {
                c.fill_rounded_rect(lx, y, bw, bh, s * 0.06, fill);
                c.fill_rect(lx + bw * 0.08, y + bh * 0.34, lx + bw * 0.92, y + bh * 0.64, Col::rgb(248, 240, 212));
                c.stroke_rounded_rect(lx, y, bw, bh, s * 0.06, sw, edge);
            }
            let belt_w = s * 0.18;
            let bx = (s - belt_w) * 0.5;
            c.fill_rect(bx, s * 0.08, bx + belt_w, s * 0.91, Col::rgb(220, 158, 34));
            c.stroke_rounded_rect(bx, s * 0.08, belt_w, s * 0.83, s * 0.03, sw * 0.85, Col::rgb(122, 78, 10));
            let bk_w = belt_w + s * 0.12;
            let bk_h = s * 0.20;
            c.fill_rounded_rect((s - bk_w) * 0.5, (s - bk_h) * 0.5, bk_w, bk_h, s * 0.04, Col::rgb(248, 212, 92));
            c.stroke_rounded_rect((s - bk_w) * 0.5, (s - bk_h) * 0.5, bk_w, bk_h, s * 0.04, sw * 0.85, Col::rgb(112, 72, 8));
        }
        FileIconKind::Pdf => {
            let x = s * 0.12;
            let y = s * 0.06;
            let w = s * 0.76;
            let h = s * 0.88;
            c.fill_rounded_rect(x, y, w, h, s * 0.05, Col::WHITE);
            c.stroke_rounded_rect(x, y, w, h, s * 0.05, sw, Col::rgb(210, 82, 24));
            c.stroke_circle(s * 0.5, s * 0.36, s * 0.16, sw * 1.15, Col::rgb(230, 76, 18));
            c.fill_rect(x, s * 0.58, x + w, y + h, Col::rgb(230, 76, 18));
            let bar_y = s * 0.73;
            c.fill_rect(x + w * 0.18, bar_y, x + w * 0.32, bar_y + s * 0.11, Col::WHITE);
            c.fill_rect(x + w * 0.43, bar_y, x + w * 0.57, bar_y + s * 0.11, Col::WHITE);
            c.fill_rect(x + w * 0.68, bar_y, x + w * 0.82, bar_y + s * 0.11, Col::WHITE);
        }
        FileIconKind::Video => {
            c.fill_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.10, Col::rgb(240, 246, 252));
            c.stroke_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.10, sw, Col::rgb(68, 108, 148));
            c.fill_circle(s * 0.5, s * 0.5, s * 0.28, Col::rgb(44, 126, 208));
            c.fill_triangle((s * 0.42, s * 0.35), (s * 0.42, s * 0.65), (s * 0.66, s * 0.50), Col::WHITE);
        }
        FileIconKind::Music => {
            let blue = Col::rgb(36, 108, 204);
            let stem = if size <= 16 { 1.3 } else { 3.2 };
            c.stroke_capsule(s * 0.34, s * 0.26, s * 0.34, s * 0.72, stem, blue);
            c.stroke_capsule(s * 0.72, s * 0.18, s * 0.72, s * 0.64, stem, blue);
            c.stroke_capsule(s * 0.34, s * 0.26, s * 0.72, s * 0.18, stem * 1.3, blue);
            c.fill_circle(s * 0.26, s * 0.74, s * 0.14, blue);
            c.fill_circle(s * 0.64, s * 0.66, s * 0.14, blue);
        }
        FileIconKind::Program => {
            c.fill_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.07, Col::WHITE);
            c.fill_rect(s * 0.08, s * 0.12, s * 0.92, s * 0.34, Col::rgb(70, 96, 188));
            c.stroke_rounded_rect(s * 0.08, s * 0.12, s * 0.84, s * 0.76, s * 0.07, sw, Col::rgb(48, 62, 128));
            c.fill_circle(s * 0.5, s * 0.60, s * 0.16, Col::rgb(218, 108, 68));
            c.stroke_circle(s * 0.5, s * 0.60, s * 0.16, sw * 0.7, Col::rgb(120, 48, 22));
        }
        FileIconKind::Document => {
            c.fill_rounded_rect(s * 0.14, s * 0.08, s * 0.72, s * 0.84, s * 0.05, Col::WHITE);
            c.stroke_rounded_rect(s * 0.14, s * 0.08, s * 0.72, s * 0.84, s * 0.05, sw, Col::rgb(120, 134, 152));
            for i in 0..4 {
                let y = s * (0.28 + i as f32 * 0.16);
                c.stroke_capsule(s * 0.27, y, s * 0.73, y, if size <= 16 { 0.85 } else { 2.0 }, Col::rgb(112, 146, 192));
            }
        }
    }
    c.finish()
}

pub fn render_globe_icon(size: usize) -> RgbaImage {
    let mut c = Canvas::new(size, size);
    let s = size as f32;
    let r = s * 0.36;
    let gc = (s * 0.46, s * 0.44);
    c.fill_circle(gc.0, gc.1, r, Col::rgb(32, 126, 218));
    c.fill_circle(gc.0 + r * 0.25, gc.1 - r * 0.2, r * 0.46, Col::rgb(70, 192, 92));
    c.stroke_circle(gc.0, gc.1, r, s * 0.035, Col::rgb(18, 68, 128));
    c.stroke_capsule(s * 0.14, s * 0.66, s * 0.62, s * 0.66, s * 0.16, Col::rgb(24, 158, 42));
    c.fill_triangle((s * 0.56, s * 0.46), (s * 0.56, s * 0.86), (s * 0.90, s * 0.66), Col::rgb(32, 186, 52));
    c.stroke_polyline(
        &[(s * 0.56, s * 0.46), (s * 0.56, s * 0.86), (s * 0.90, s * 0.66)],
        true,
        s * 0.03,
        Col::rgb(10, 78, 16),
    );
    c.finish()
}

pub fn render_opt_icon(idx: usize) -> RgbaImage {
    let mut c = Canvas::new(32, 32);
    match idx {
        // 0: General (monitors + globe + green arrow)
        0 => return render_options_header(),
        // 1: File types (mini window + folder/gear badge)
        1 => {
            c.fill_rounded_rect(5.0, 5.0, 22.0, 20.0, 1.8, Col::rgb(248, 250, 252));
            c.fill_rect(5.0, 5.0, 27.0, 10.0, Col::rgb(52, 114, 198));
            c.stroke_rounded_rect(5.0, 5.0, 22.0, 20.0, 1.8, 1.1, Col::rgb(52, 74, 128));
            c.fill_rounded_rect(2.0, 13.0, 14.0, 11.0, 1.2, Col::rgb(245, 206, 86));
            c.stroke_rounded_rect(2.0, 13.0, 14.0, 11.0, 1.2, 1.0, Col::rgb(156, 116, 32));
            c.fill_circle(16.0, 21.5, 6.2, Col::rgb(68, 162, 228));
            c.stroke_circle(16.0, 21.5, 6.2, 1.0, Col::rgb(26, 82, 136));
            c.stroke_capsule(13.0, 21.5, 19.0, 21.5, 1.6, Col::WHITE);
            c.stroke_polyline(&[(16.8, 19.0), (19.4, 21.5), (16.8, 24.0)], false, 1.5, Col::WHITE);
        }
        // 2: Save to (open yellow folder with crisp white document sheets)
        2 => {
            c.fill_rounded_rect(3.0, 8.0, 20.0, 18.0, 1.5, Col::rgb(228, 184, 72));
            c.stroke_rounded_rect(3.0, 8.0, 20.0, 18.0, 1.5, 1.0, Col::rgb(148, 110, 32));
            // White sheets peeking out
            c.fill_rounded_rect(7.0, 4.0, 15.0, 16.0, 1.0, Col::WHITE);
            c.stroke_rounded_rect(7.0, 4.0, 15.0, 16.0, 1.0, 0.9, Col::rgb(110, 132, 168));
            c.stroke_capsule(9.5, 8.0, 19.5, 8.0, 1.0, Col::rgb(110, 148, 200));
            c.stroke_capsule(9.5, 11.5, 19.5, 11.5, 1.0, Col::rgb(110, 148, 200));
            // Front angled yellow flap
            c.fill_triangle((3.0, 14.0), (29.0, 14.0), (24.0, 27.0), Col::rgb(252, 224, 120));
            c.fill_triangle((3.0, 14.0), (24.0, 27.0), (3.0, 27.0), Col::rgb(246, 208, 92));
            c.stroke_polyline(&[(3.0, 14.0), (29.0, 14.0), (24.0, 27.0), (3.0, 27.0)], true, 1.05, Col::rgb(148, 110, 32));
        }
        // 3: Downloads (blue-green globe + yellow folder + orange swoop)
        3 => {
            c.fill_circle(12.5, 14.5, 9.6, Col::rgb(42, 144, 220));
            c.fill_circle(14.5, 12.2, 4.6, Col::rgb(82, 196, 98));
            c.stroke_circle(12.5, 14.5, 9.6, 1.0, Col::rgb(22, 76, 136));
            c.fill_rounded_rect(13.0, 15.0, 15.5, 11.5, 1.2, Col::rgb(246, 208, 88));
            c.stroke_rounded_rect(13.0, 15.0, 15.5, 11.5, 1.2, 1.0, Col::rgb(148, 110, 30));
            c.stroke_arc(16.0, 19.0, 11.0, 125.0, 250.0, 2.2, Col::rgb(232, 112, 34));
        }
        // 4: Connection (twin monitors + globe)
        4 => {
            c.fill_circle(16.0, 14.5, 9.2, Col::rgb(38, 132, 214));
            c.fill_circle(18.0, 12.2, 4.4, Col::rgb(78, 194, 96));
            c.stroke_circle(16.0, 14.5, 9.2, 1.0, Col::rgb(20, 72, 132));
            c.fill_rounded_rect(2.5, 14.0, 11.5, 9.0, 1.0, Col::rgb(230, 236, 244));
            c.fill_rect(4.0, 15.5, 12.5, 21.5, Col::rgb(76, 150, 224));
            c.stroke_rounded_rect(2.5, 14.0, 11.5, 9.0, 1.0, 1.0, Col::rgb(80, 92, 112));
            c.fill_rounded_rect(14.5, 16.0, 14.5, 10.5, 1.2, Col::rgb(230, 236, 244));
            c.fill_rect(16.2, 17.6, 27.2, 24.6, Col::rgb(76, 150, 224));
            c.stroke_rounded_rect(14.5, 16.0, 14.5, 10.5, 1.2, 1.0, Col::rgb(80, 92, 112));
        }
        // 5: Proxy / Socks (monitor + purple-gray server tower)
        5 => {
            c.fill_rounded_rect(2.5, 9.0, 16.5, 13.5, 1.2, Col::rgb(232, 238, 246));
            c.fill_rect(4.5, 11.0, 17.0, 20.0, Col::rgb(78, 152, 224));
            c.stroke_rounded_rect(2.5, 9.0, 16.5, 13.5, 1.2, 1.1, Col::rgb(74, 86, 110));
            c.fill_rect(7.5, 22.5, 14.0, 25.0, Col::rgb(138, 146, 160));
            // Server tower right
            c.fill_rounded_rect(19.5, 5.0, 10.0, 22.0, 1.2, Col::rgb(198, 194, 214));
            c.stroke_rounded_rect(19.5, 5.0, 10.0, 22.0, 1.2, 1.0, Col::rgb(96, 88, 122));
            for i in 0..4 {
                let y = 8.5 + i as f32 * 4.5;
                c.fill_rect(21.2, y, 27.8, y + 1.6, Col::rgb(112, 106, 140));
            }
            c.fill_circle(26.2, 23.8, 1.3, Col::rgb(52, 192, 72));
        }
        // 6: Sites Logins (green user + twin gold keys)
        6 => {
            c.fill_circle(11.0, 14.0, 4.6, Col::rgb(232, 188, 136));
            c.stroke_circle(11.0, 14.0, 4.6, 0.9, Col::rgb(138, 96, 56));
            c.fill_rounded_rect(4.5, 19.0, 13.0, 9.5, 4.0, Col::rgb(52, 164, 72));
            c.stroke_rounded_rect(4.5, 19.0, 13.0, 9.5, 4.0, 0.9, Col::rgb(22, 92, 34));
            // Gold key #1
            c.stroke_circle(21.5, 9.5, 4.0, 1.8, Col::rgb(218, 166, 28));
            c.stroke_capsule(21.5, 13.5, 21.5, 27.0, 2.0, Col::rgb(218, 166, 28));
            c.stroke_capsule(21.5, 23.0, 25.5, 23.0, 1.8, Col::rgb(218, 166, 28));
            c.stroke_capsule(21.5, 26.2, 24.8, 26.2, 1.8, Col::rgb(218, 166, 28));
            // Gold key #2 offset
            c.stroke_circle(26.2, 12.0, 3.2, 1.5, Col::rgb(238, 192, 54));
            c.stroke_capsule(26.2, 15.2, 26.2, 25.0, 1.5, Col::rgb(238, 192, 54));
        }
        // 7: Dial Up / VPN (classic yellow telephone + blue monitor)
        7 => {
            c.fill_rounded_rect(12.5, 6.0, 16.5, 13.5, 1.2, Col::rgb(226, 234, 244));
            c.fill_rect(14.5, 8.0, 27.0, 17.0, Col::rgb(70, 142, 224));
            c.stroke_rounded_rect(12.5, 6.0, 16.5, 13.5, 1.2, 1.0, Col::rgb(68, 82, 108));
            // Yellow telephone body
            c.fill_rounded_rect(3.5, 16.5, 15.5, 10.5, 2.2, Col::rgb(246, 206, 62));
            c.stroke_rounded_rect(3.5, 16.5, 15.5, 10.5, 2.2, 1.0, Col::rgb(148, 110, 24));
            // Handset
            c.stroke_arc(11.2, 18.0, 7.2, 200.0, 340.0, 3.2, Col::rgb(236, 186, 36));
            c.fill_rect(7.2, 19.6, 15.0, 24.4, Col::WHITE);
        }
        // 8: Sounds (blue musical note + metallic speaker cone)
        _ => {
            // Metallic speaker
            c.fill_rounded_rect(14.0, 12.0, 6.0, 9.0, 1.0, Col::rgb(138, 144, 154));
            c.fill_triangle((18.0, 12.0), (26.5, 6.5), (26.5, 26.5), Col::rgb(184, 190, 202));
            c.fill_triangle((18.0, 12.0), (26.5, 26.5), (18.0, 21.0), Col::rgb(146, 154, 166));
            c.stroke_polyline(&[(18.0, 12.0), (26.5, 6.5), (26.5, 26.5), (18.0, 21.0)], true, 1.0, Col::rgb(66, 72, 82));
            c.fill_circle(23.8, 16.5, 3.4, Col::rgb(78, 84, 96));
            // Blue eighth note
            let blue = Col::rgb(52, 88, 214);
            c.stroke_capsule(8.0, 8.5, 8.0, 22.5, 2.2, blue);
            c.stroke_capsule(8.0, 8.5, 13.8, 11.8, 2.6, blue);
            c.fill_circle(6.2, 23.0, 3.4, blue);
        }
    }
    c.finish()
}

pub fn render_options_header() -> RgbaImage {
    let mut c = Canvas::new(32, 32);
    c.fill_circle(16.5, 13.5, 9.2, Col::rgb(38, 132, 214));
    c.fill_circle(18.8, 11.2, 4.4, Col::rgb(76, 192, 92));
    c.stroke_circle(16.5, 13.5, 9.2, 1.1, Col::rgb(20, 72, 132));
    c.fill_rounded_rect(2.5, 12.0, 12.5, 9.5, 1.2, Col::rgb(230, 236, 244));
    c.fill_rect(4.2, 13.6, 13.3, 19.8, Col::rgb(78, 150, 224));
    c.stroke_rounded_rect(2.5, 12.0, 12.5, 9.5, 1.2, 1.1, Col::rgb(80, 92, 112));
    c.fill_rect(6.8, 21.5, 10.8, 23.5, Col::rgb(150, 158, 170));
    c.stroke_capsule(11.5, 22.8, 23.0, 22.8, 3.6, Col::rgb(24, 156, 42));
    c.fill_triangle((20.5, 16.5), (20.5, 29.0), (29.8, 22.8), Col::rgb(32, 182, 52));
    c.stroke_polyline(&[(20.5, 16.5), (20.5, 29.0), (29.8, 22.8)], true, 1.0, Col::rgb(12, 82, 18));
    c.finish()
}

#[cfg(windows)]
pub mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::Controls::{
        ImageList_Create, ImageList_ReplaceIcon, HIMAGELIST, ILC_COLOR32, ILC_MASK,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

    pub const TV_ICON_FOLDER: i32 = 0;
    pub const TV_ICON_UNFINISHED: i32 = 1;
    pub const TV_ICON_FINISHED: i32 = 2;
    pub const TV_ICON_COMPRESSED: i32 = 3;
    pub const TV_ICON_DOCUMENTS: i32 = 4;
    pub const TV_ICON_MUSIC: i32 = 5;
    pub const TV_ICON_PROGRAMS: i32 = 6;
    pub const TV_ICON_VIDEO: i32 = 7;
    pub const TV_ICON_GRABBER: i32 = 8;
    pub const TV_ICON_QUEUES: i32 = 9;

    pub const FILE_ICON_QUEUE: i32 = 6;

    pub fn rgba_to_hicon(img: &RgbaImage) -> HICON {
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = img.w as i32;
            bi.bmiHeader.biHeight = -(img.h as i32); // top-down
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;

            let mut bits: *mut c_void = null_mut();
            let hbm_color = CreateDIBSection(
                null_mut(),
                &bi,
                DIB_RGB_COLORS,
                &mut bits,
                null_mut(),
                0,
            );
            if hbm_color.is_null() || bits.is_null() {
                return null_mut();
            }

            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, img.w * img.h * 4);
            for i in 0..(img.w * img.h) {
                let r = img.rgba[i * 4];
                let g = img.rgba[i * 4 + 1];
                let b = img.rgba[i * 4 + 2];
                let a = img.rgba[i * 4 + 3];
                dst[i * 4] = b;
                dst[i * 4 + 1] = g;
                dst[i * 4 + 2] = r;
                dst[i * 4 + 3] = a;
            }

            let hbm_mask = CreateBitmap(img.w as i32, img.h as i32, 1, 1, null_mut());
            let ii = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: hbm_color,
            };
            let hicon = CreateIconIndirect(&ii);
            DeleteObject(hbm_color);
            DeleteObject(hbm_mask);
            hicon
        }
    }

    pub struct NativeIcons {
        pub toolbar_active: [HICON; 11],
        pub toolbar_disabled: [HICON; 11],
        pub file_48: [HICON; 6],
        pub opt_icons: [HICON; 9],
        pub options_header: HICON,
        pub app_icon_small: HICON,
        pub app_icon_big: HICON,
        pub tree_iml: HIMAGELIST,
        pub file_iml: HIMAGELIST,
    }

    impl NativeIcons {
        pub fn new() -> Self {
            let toolbar_active = ALL_TOOLBAR_ICONS.map(|ic| rgba_to_hicon(&render_toolbar_icon(ic, true)));
            let toolbar_disabled = ALL_TOOLBAR_ICONS.map(|ic| rgba_to_hicon(&render_toolbar_icon(ic, false)));
            let file_48 = ALL_FILE_KINDS.map(|k| rgba_to_hicon(&render_file_icon(k, 48)));
            let opt_icons = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|i| rgba_to_hicon(&render_opt_icon(i)));
            let options_header = opt_icons[0];
            let app_icon_small = rgba_to_hicon(&render_globe_icon(16));
            let app_icon_big = rgba_to_hicon(&render_globe_icon(32));

            let tree_iml = unsafe { ImageList_Create(16, 16, ILC_COLOR32 | ILC_MASK, 10, 2) };
            let tree_imgs = [
                render_folder(FolderBadge::None),
                render_folder(FolderBadge::DownGreen),
                render_folder(FolderBadge::CheckBlue),
                render_tree_compressed(),
                render_file_icon(FileIconKind::Document, 16),
                render_file_icon(FileIconKind::Music, 16),
                render_file_icon(FileIconKind::Program, 16),
                render_tree_video(),
                render_tree_grabber(),
                render_folder(FolderBadge::QueueClock),
            ];
            for img in &tree_imgs {
                let h = rgba_to_hicon(img);
                unsafe { ImageList_ReplaceIcon(tree_iml, -1, h) };
            }

            let file_iml = unsafe { ImageList_Create(16, 16, ILC_COLOR32 | ILC_MASK, 7, 2) };
            for kind in ALL_FILE_KINDS {
                let h = rgba_to_hicon(&render_file_icon(kind, 16));
                unsafe { ImageList_ReplaceIcon(file_iml, -1, h) };
            }
            let h_queue = rgba_to_hicon(&render_folder(FolderBadge::None));
            unsafe { ImageList_ReplaceIcon(file_iml, -1, h_queue) };

            Self {
                toolbar_active,
                toolbar_disabled,
                file_48,
                opt_icons,
                options_header,
                app_icon_small,
                app_icon_big,
                tree_iml,
                file_iml,
            }
        }

        pub fn toolbar(&self, icon: ToolbarIcon, enabled: bool) -> HICON {
            let idx = icon as usize;
            if enabled {
                self.toolbar_active[idx]
            } else {
                self.toolbar_disabled[idx]
            }
        }

        pub fn file_48(&self, kind: FileIconKind) -> HICON {
            self.file_48[kind as usize]
        }
    }
}
