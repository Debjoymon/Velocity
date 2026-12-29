use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, FillRect, FrameRect, HBRUSH, HDC, HFONT,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS,
    FW_BOLD, FW_NORMAL, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    HTREEITEM, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCFMT_LEFT, LVCOLUMNW, LVIF_IMAGE, LVIF_TEXT,
    LVITEMW, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETITEMW, TVIF_IMAGE, TVIF_PARAM,
    TVIF_SELECTEDIMAGE, TVIF_TEXT, TVINSERTSTRUCTW, TVI_LAST, TVM_INSERTITEMW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextLengthW, GetWindowTextW, SendMessageW, SetForegroundWindow,
    SetWindowPos, SetWindowTextW, ShowWindow, HMENU, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_SHOW, WM_SETFONT,
};

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn get_hinstance() -> windows_sys::Win32::Foundation::HMODULE {
    unsafe { GetModuleHandleW(null()) }
}

pub fn create_ui_font(height_px: i32, bold: bool) -> HFONT {
    let face = to_wide("Segoe UI");
    unsafe {
        CreateFontW(
            height_px,
            0,
            0,
            0,
            if bold { FW_BOLD as i32 } else { FW_NORMAL as i32 },
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_SWISS) as u32,
            face.as_ptr(),
        )
    }
}

pub fn set_font(hwnd: HWND, font: HFONT) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}

pub fn get_window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

pub fn set_window_text(hwnd: HWND, s: &str) {
    let w = to_wide(s);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

#[allow(clippy::too_many_arguments)]
pub fn create_child(
    ex_style: u32,
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    font: HFONT,
) -> HWND {
    let cls_w = to_wide(class);
    let txt_w = to_wide(text);
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            cls_w.as_ptr(),
            txt_w.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            parent,
            id as HMENU,
            get_hinstance(),
            null_mut(),
        )
    };
    if !hwnd.is_null() && !font.is_null() {
        set_font(hwnd, font);
    }
    hwnd
}

pub fn lv_add_col(hwnd: HWND, index: i32, title: &str, width: i32) {
    let mut w = to_wide(title);
    let mut col: LVCOLUMNW = unsafe { std::mem::zeroed() };
    col.mask = LVCF_FMT | LVCF_WIDTH | LVCF_TEXT;
    col.fmt = LVCFMT_LEFT;
    col.cx = width;
    col.pszText = w.as_mut_ptr();
    unsafe {
        SendMessageW(
            hwnd,
            LVM_INSERTCOLUMNW,
            index as usize,
            &col as *const LVCOLUMNW as isize,
        );
    }
}

pub fn lv_insert_row(hwnd: HWND, row: i32, text: &str, image: i32) -> i32 {
    let mut w = to_wide(text);
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.mask = LVIF_TEXT | if image >= 0 { LVIF_IMAGE } else { 0 };
    item.iItem = row;
    item.iSubItem = 0;
    item.iImage = image;
    item.pszText = w.as_mut_ptr();
    unsafe { SendMessageW(hwnd, LVM_INSERTITEMW, 0, &item as *const LVITEMW as isize) as i32 }
}

pub fn lv_set_subitem(hwnd: HWND, row: i32, col: i32, text: &str, image: i32) {
    let mut w = to_wide(text);
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.mask = LVIF_TEXT | if image >= -1 { LVIF_IMAGE } else { 0 };
    item.iItem = row;
    item.iSubItem = col;
    item.iImage = image;
    item.pszText = w.as_mut_ptr();
    unsafe {
        SendMessageW(hwnd, LVM_SETITEMW, 0, &item as *const LVITEMW as isize);
    }
}

pub fn tv_insert(
    hwnd: HWND,
    parent: HTREEITEM,
    text: &str,
    image: i32,
    param: isize,
) -> HTREEITEM {
    let mut w = to_wide(text);
    let mut tvis: TVINSERTSTRUCTW = unsafe { std::mem::zeroed() };
    tvis.hParent = parent;
    tvis.hInsertAfter = TVI_LAST;
    tvis.Anonymous.item.mask = TVIF_TEXT | TVIF_IMAGE | TVIF_SELECTEDIMAGE | TVIF_PARAM;
    tvis.Anonymous.item.pszText = w.as_mut_ptr();
    tvis.Anonymous.item.iImage = image;
    tvis.Anonymous.item.iSelectedImage = image;
    tvis.Anonymous.item.lParam = param;
    unsafe {
        SendMessageW(
            hwnd,
            TVM_INSERTITEMW,
            0,
            &tvis as *const TVINSERTSTRUCTW as isize,
        ) as HTREEITEM
    }
}

pub fn fill_solid(hdc: HDC, rect: &RECT, color: COLORREF) {
    unsafe {
        let brush: HBRUSH = CreateSolidBrush(color);
        FillRect(hdc, rect, brush);
        DeleteObject(brush);
    }
}

pub fn draw_rect_border(hdc: HDC, rect: &RECT, color: COLORREF) {
    unsafe {
        let brush: HBRUSH = CreateSolidBrush(color);
        FrameRect(hdc, rect, brush);
        DeleteObject(brush);
    }
}

pub fn fill_vertical_band(hdc: HDC, rect: &RECT, top: (u8, u8, u8), mid: (u8, u8, u8), bot: (u8, u8, u8)) {
    let h = (rect.bottom - rect.top).max(1);
    let mid_y = (h as f32 * 0.42) as i32;
    for dy in 0..h {
        let (r, g, b) = if dy <= mid_y {
            let t = dy as f32 / mid_y.max(1) as f32;
            (
                (top.0 as f32 + (mid.0 as f32 - top.0 as f32) * t) as u8,
                (top.1 as f32 + (mid.1 as f32 - top.1 as f32) * t) as u8,
                (top.2 as f32 + (mid.2 as f32 - top.2 as f32) * t) as u8,
            )
        } else {
            let t = (dy - mid_y) as f32 / (h - mid_y).max(1) as f32;
            (
                (mid.0 as f32 + (bot.0 as f32 - mid.0 as f32) * t) as u8,
                (mid.1 as f32 + (bot.1 as f32 - mid.1 as f32) * t) as u8,
                (mid.2 as f32 + (bot.2 as f32 - mid.2 as f32) * t) as u8,
            )
        };
        let row = RECT {
            left: rect.left,
            top: rect.top + dy,
            right: rect.right,
            bottom: rect.top + dy + 1,
        };
        fill_solid(hdc, &row, rgb(r, g, b));
    }
}

pub fn get_hwnd_from_ptr(h: HWND) -> bool {
    !h.is_null()
}

pub fn center_rect(w: i32, h: i32) -> (i32, i32) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetSystemMetrics(n_index: i32) -> i32;
        }
        let sw = unsafe { GetSystemMetrics(0) }.max(800);
        let sh = unsafe { GetSystemMetrics(1) }.max(600);
        (((sw - w) / 2).max(20), ((sh - h) / 2).max(20))
    }
    #[cfg(not(windows))]
    {
        let _ = (w, h);
        (160, 120)
    }
}

pub fn bring_window_to_front(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    #[cfg(windows)]
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn IsIconic(hwnd: HWND) -> i32;
            fn GetForegroundWindow() -> HWND;
            fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
            fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
            fn BringWindowToTop(hwnd: HWND) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThreadId() -> u32;
        }

        const SW_RESTORE: i32 = 9;
        let hwnd_topmost = (-1isize) as HWND;
        let hwnd_notopmost = (-2isize) as HWND;

        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }

        let fg = GetForegroundWindow();
        let fg_tid = if !fg.is_null() {
            GetWindowThreadProcessId(fg, null_mut())
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;

        SetWindowPos(
            hwnd,
            hwnd_topmost,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetWindowPos(
            hwnd,
            hwnd_notopmost,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);

        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

pub fn sanitize_filename_basename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let name = std::path::Path::new(trimmed)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| trimmed.to_string());
    let cleaned = name.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}
