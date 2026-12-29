use crate::model::{
    format_eta, format_rate, format_size_3dec, CompletionOptions, DownloadStatus, ShutdownMode,
};
use crate::ui::main_win::refresh_main_list;
use crate::ui::state::{ProgressWinState, APP};
use crate::ui::win32_util::{
    create_child, draw_rect_border, fill_solid, fill_vertical_band, get_hinstance, get_window_text,
    lv_add_col, lv_insert_row, lv_set_subitem, rgb, set_window_text, to_wide,
};
use std::ptr::{null, null_mut};
use uuid::Uuid;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, EndPaint, InvalidateRect, SelectObject, SetBkColor, SetTextColor, HDC,
    PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::UI::Controls::{
    LVM_DELETEALLITEMS, LVM_SETBKCOLOR, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETTEXTBKCOLOR,
    LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT, NMHDR, PBM_SETPOS, PBM_SETRANGE32,
    PROGRESS_CLASSW, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCN_SELCHANGE,
    WC_LISTVIEWW, WC_TABCONTROLW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    LoadCursorW, RegisterClassExW, SendMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, EN_CHANGE, ES_AUTOHSCROLL,
    GWLP_USERDATA, ICON_SMALL, IDC_ARROW, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_NOTIFY, WM_PAINT, WM_SETICON,
    WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_SYSMENU, WS_VISIBLE,
};

const BST_UNCHECKED: u32 = 0;
const BST_CHECKED: u32 = 1;
const SS_CENTER: u32 = 0x01;

const IDC_PW_TAB: usize = 3001;
const IDC_PW_DETAILS: usize = 3002;
const IDC_PW_PAUSE: usize = 3003;
const IDC_PW_CANCEL: usize = 3004;
const IDC_PW_SL_CHK: usize = 3010;
const IDC_PW_SL_EDIT: usize = 3011;
const IDC_PW_SL_REM: usize = 3012;
const IDC_PW_CP_DLG: usize = 3020;
const IDC_PW_CP_FILE: usize = 3021;
const IDC_PW_CP_DIR: usize = 3022;
const IDC_PW_CP_EXIT: usize = 3023;
const IDC_PW_CP_SHUT: usize = 3024;

unsafe fn cstr_to_string(ptr: *const u16) -> String {
    let mut len = 0;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

pub fn open_progress_window(id: Uuid) {
    let already = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.progress_wins.get(&id).map(|p| p.hwnd))
    });
    if let Some(h) = already {
        unsafe { ShowWindow(h, SW_SHOW) };
        return;
    }

    let hinst = get_hinstance();
    let cls = to_wide("VelocityProgressWnd");
    let cls_seg = to_wide("VelocitySegBar");
    let cls_card = to_wide("VelocityWhiteCard");

    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(segbar_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_seg.as_ptr(),
            hIconSm: null_mut(),
        });
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(white_card_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(rgb(255, 255, 255)),
            lpszMenuName: null(),
            lpszClassName: cls_card.as_ptr(),
            hIconSm: null_mut(),
        });
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(progress_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(rgb(240, 240, 240)),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        });

        let init = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref()?;
            let d = a.downloads.iter().find(|x| x.id == id)?;
            Some((
                a.main_hwnd,
                a.font_ui,
                a.icons.app_icon_small,
                d.window_title(),
                d.url.clone(),
                d.speed_limit.clone(),
                d.completion_opts.clone(),
            ))
        });
        let Some((owner, font, icon_sm, title, url, sl, cp)) = init else {
            return;
        };

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide(&title).as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            220,
            160,
            580,
            476,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        let boxed = Box::into_raw(Box::new(id));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, boxed as isize);

        // Native SysTabControl32 (Download status | Speed Limiter | Options on completion)
        let tab_cls = cstr_to_string(WC_TABCONTROLW);
        let tab_ctrl = create_child(0, &tab_cls, "", WS_CHILD | WS_VISIBLE, 10, 8, 544, 162, hwnd, IDC_PW_TAB, font);
        for (idx, lbl) in ["Download status", "Speed Limiter", "Options on completion"].iter().enumerate() {
            let mut w = to_wide(lbl);
            let mut ti: TCITEMW = std::mem::zeroed();
            ti.mask = TCIF_TEXT;
            ti.pszText = w.as_mut_ptr();
            SendMessageW(tab_ctrl, TCM_INSERTITEMW, idx, &ti as *const TCITEMW as isize);
        }

        // White recessed status card (Screenshot #5)
        let card_hwnd = CreateWindowExW(
            0,
            cls_card.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE,
            18,
            34,
            528,
            130,
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        );

        let url_lbl = create_child(0, "STATIC", &url, WS_CHILD | WS_VISIBLE, 12, 6, 504, 16, card_hwnd, 0, font);
        create_child(0, "STATIC", "Status", WS_CHILD | WS_VISIBLE, 12, 24, 98, 16, card_hwnd, 0, font);
        let status_lbl = create_child(0, "STATIC", "Connecting...", WS_CHILD | WS_VISIBLE, 114, 24, 390, 16, card_hwnd, 9901, font);
        create_child(0, "STATIC", "File size", WS_CHILD | WS_VISIBLE, 12, 42, 98, 16, card_hwnd, 0, font);
        let size_lbl = create_child(0, "STATIC", "Unknown", WS_CHILD | WS_VISIBLE, 114, 42, 390, 16, card_hwnd, 0, font);
        create_child(0, "STATIC", "Downloaded", WS_CHILD | WS_VISIBLE, 12, 58, 98, 16, card_hwnd, 0, font);
        let dl_lbl = create_child(0, "STATIC", "0 B", WS_CHILD | WS_VISIBLE, 114, 58, 390, 16, card_hwnd, 0, font);
        create_child(0, "STATIC", "Transfer rate", WS_CHILD | WS_VISIBLE, 12, 74, 98, 16, card_hwnd, 0, font);
        let rate_lbl = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE, 114, 74, 390, 16, card_hwnd, 0, font);
        create_child(0, "STATIC", "Time left", WS_CHILD | WS_VISIBLE, 12, 90, 98, 16, card_hwnd, 0, font);
        let eta_lbl = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE, 114, 90, 390, 16, card_hwnd, 0, font);
        create_child(0, "STATIC", "Resume capability", WS_CHILD | WS_VISIBLE, 12, 106, 130, 16, card_hwnd, 0, font);
        let resume_lbl = create_child(0, "STATIC", "Yes", WS_CHILD | WS_VISIBLE, 184, 106, 180, 16, card_hwnd, 0, font);
        let _ = url_lbl;

        // Speed Limiter tab controls (hidden initially)
        let sl_check = create_child(0, "BUTTON", "Turn on Speed Limiter", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 44, 220, 20, hwnd, IDC_PW_SL_CHK, font);
        SendMessageW(sl_check, BM_SETCHECK, if sl.enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let sl_lbl = create_child(0, "STATIC", "Maximum download speed:", WS_CHILD, 26, 76, 160, 18, hwnd, 0, font);
        let sl_edit = create_child(0, "EDIT", &sl.max_kb_per_sec.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 190, 73, 84, 22, hwnd, IDC_PW_SL_EDIT, font);
        let sl_unit = create_child(0, "STATIC", "KBytes/sec", WS_CHILD, 282, 76, 90, 18, hwnd, 0, font);
        let sl_rem = create_child(0, "BUTTON", "Remember settings for this file", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 108, 260, 20, hwnd, IDC_PW_SL_REM, font);
        SendMessageW(sl_rem, BM_SETCHECK, if sl.remember_for_file { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        EnableWindow(sl_edit, if sl.enabled { 1 } else { 0 });

        // Completion tab controls (hidden initially)
        let cp_dlg = create_child(0, "BUTTON", "Show Download Complete dialog", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 38, 260, 19, hwnd, IDC_PW_CP_DLG, font);
        SendMessageW(cp_dlg, BM_SETCHECK, if cp.show_complete_dialog { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let cp_open_file = create_child(0, "BUTTON", "Open file when download completes", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 59, 260, 19, hwnd, IDC_PW_CP_FILE, font);
        SendMessageW(cp_open_file, BM_SETCHECK, if cp.open_file { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let cp_open_dir = create_child(0, "BUTTON", "Open folder when download completes", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 80, 260, 19, hwnd, IDC_PW_CP_DIR, font);
        SendMessageW(cp_open_dir, BM_SETCHECK, if cp.open_folder { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let cp_exit = create_child(0, "BUTTON", "Exit Velocity when done", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 101, 220, 19, hwnd, IDC_PW_CP_EXIT, font);
        SendMessageW(cp_exit, BM_SETCHECK, if cp.exit_app { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let cp_shut_lbl = create_child(0, "STATIC", "Turn off computer when done:", WS_CHILD, 26, 126, 175, 18, hwnd, 0, font);
        let cp_shut_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 206, 123, 120, 120, hwnd, IDC_PW_CP_SHUT, font);
        for s in ["Do nothing", "Sleep", "Hibernate", "Shut down"] {
            SendMessageW(cp_shut_combo, CB_ADDSTRING, 0, to_wide(s).as_ptr() as isize);
        }
        let sidx = match cp.shutdown_mode {
            ShutdownMode::None => 0,
            ShutdownMode::Sleep => 1,
            ShutdownMode::Hibernate => 2,
            ShutdownMode::Shutdown => 3,
        };
        SendMessageW(cp_shut_combo, CB_SETCURSEL, sidx, 0);

        // Native Windows green progress bar!
        let pb_cls = cstr_to_string(PROGRESS_CLASSW);
        let pbar_hwnd = create_child(0, &pb_cls, "", WS_CHILD | WS_VISIBLE, 10, 176, 544, 18, hwnd, 0, font);
        SendMessageW(pbar_hwnd, PBM_SETRANGE32, 0, 1000);

        // Buttons row
        let details_btn = create_child(0, "BUTTON", "<< Hide details", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 10, 204, 146, 26, hwnd, IDC_PW_DETAILS, font);
        let pause_btn = create_child(0, "BUTTON", "Pause", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 326, 204, 108, 26, hwnd, IDC_PW_PAUSE, font);
        let cancel_btn = create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 446, 204, 108, 26, hwnd, IDC_PW_CANCEL, font);

        // Details section: caption + glossy blue/red segbar + shaded connection ListView (Screenshot #5)
        let seg_caption = create_child(
            0,
            "STATIC",
            "Start positions and download progress by connections",
            WS_CHILD | WS_VISIBLE | SS_CENTER as u32,
            10,
            240,
            544,
            18,
            hwnd,
            0,
            font,
        );
        let seg_bar = CreateWindowExW(
            0,
            cls_seg.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE,
            10,
            260,
            544,
            16,
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        );
        let boxed_seg = Box::into_raw(Box::new(id));
        SetWindowLongPtrW(seg_bar, GWLP_USERDATA, boxed_seg as isize);

        let lv_cls = cstr_to_string(WC_LISTVIEWW);
        let seg_list = create_child(
            0,
            &lv_cls,
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | LVS_REPORT,
            10,
            282,
            544,
            148,
            hwnd,
            0,
            font,
        );
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        SendMessageW(seg_list, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as usize, ex as isize);
        let shade = rgb(198, 192, 204);
        SendMessageW(seg_list, LVM_SETBKCOLOR, 0, shade as isize);
        SendMessageW(seg_list, LVM_SETTEXTBKCOLOR, 0, shade as isize);
        lv_add_col(seg_list, 0, "N.", 40);
        lv_add_col(seg_list, 1, "Downloaded", 104);
        lv_add_col(seg_list, 2, "Info", 376);

        APP.with(|c| {
            let mut opt = c.borrow_mut();
            let a = opt.as_mut().unwrap();
            a.progress_wins.insert(
                id,
                ProgressWinState {
                    hwnd,
                    tab_ctrl,
                    card_hwnd,
                    url_lbl,
                    status_lbl,
                    size_lbl,
                    dl_lbl,
                    rate_lbl,
                    eta_lbl,
                    resume_lbl,
                    pbar_hwnd,
                    details_btn,
                    pause_btn,
                    cancel_btn,
                    seg_caption,
                    seg_bar,
                    seg_list,
                    sl_check,
                    sl_lbl,
                    sl_edit,
                    sl_unit,
                    sl_rem,
                    cp_dlg,
                    cp_open_file,
                    cp_open_dir,
                    cp_exit,
                    cp_shut_lbl,
                    cp_shut_combo,
                    show_details: true,
                    current_tab: 0,
                },
            );
        });

        refresh_progress_window(id);
        ShowWindow(hwnd, SW_SHOW);
    }
}

pub fn refresh_progress_window(id: Uuid) {
    let data = APP.with(|c| {
        let opt = c.borrow();
        let a = opt.as_ref()?;
        let pw = a.progress_wins.get(&id)?;
        let d = a.downloads.iter().find(|x| x.id == id)?;
        Some((
            pw.hwnd,
            pw.status_lbl,
            pw.size_lbl,
            pw.dl_lbl,
            pw.rate_lbl,
            pw.eta_lbl,
            pw.resume_lbl,
            pw.pbar_hwnd,
            pw.pause_btn,
            pw.seg_bar,
            pw.seg_list,
            d.window_title(),
            d.status.clone(),
            d.total_size,
            d.downloaded,
            d.transfer_rate_bps,
            d.eta_secs,
            d.resume_capable,
            d.percent(),
            d.segments.clone(),
        ))
    });
    let Some((
        hwnd,
        status_lbl,
        size_lbl,
        dl_lbl,
        rate_lbl,
        eta_lbl,
        resume_lbl,
        pbar,
        pause_btn,
        seg_bar,
        seg_list,
        title,
        status,
        total_size,
        downloaded,
        rate,
        eta,
        resume_cap,
        pct_f,
        segs,
    )) = data
    else {
        return;
    };

    unsafe {
        set_window_text(hwnd, &title);
        let status_txt = match &status {
            DownloadStatus::Connecting => "Connecting...",
            DownloadStatus::Downloading => "Receiving data...",
            DownloadStatus::Paused => "Paused",
            DownloadStatus::Queued => "Queued",
            DownloadStatus::Complete => "Download complete",
            DownloadStatus::Error(e) => e.as_str(),
        };
        set_window_text(status_lbl, status_txt);
        set_window_text(
            size_lbl,
            &total_size.map(format_size_3dec).unwrap_or_else(|| "Unknown".to_string()),
        );
        let dl_txt = match total_size {
            Some(total) if total > 0 => {
                let pct = (downloaded as f64 / total as f64 * 100.0).min(100.0);
                format!("{} ( {:.2} % )", format_size_3dec(downloaded), pct)
            }
            _ => format_size_3dec(downloaded),
        };
        set_window_text(dl_lbl, &dl_txt);
        let rate_txt = if status.is_active() {
            format_rate(rate)
        } else {
            String::new()
        };
        set_window_text(rate_lbl, &rate_txt);
        set_window_text(
            eta_lbl,
            &if status.is_active() { eta.map(format_eta).unwrap_or_default() } else { String::new() },
        );
        set_window_text(resume_lbl, if resume_cap { "Yes" } else { "No" });
        SendMessageW(pbar, PBM_SETPOS, (pct_f * 1000.0).round() as usize, 0);
        set_window_text(
            pause_btn,
            if status.is_active() {
                "Pause"
            } else if status == DownloadStatus::Complete {
                "Close"
            } else {
                "Resume"
            },
        );
        InvalidateRect(seg_bar, null(), 0);

        SendMessageW(seg_list, LVM_DELETEALLITEMS, 0, 0);
        for (idx, seg) in segs.iter().enumerate() {
            let r = idx as i32;
            lv_insert_row(seg_list, r, &seg.id.to_string(), -1);
            lv_set_subitem(seg_list, r, 1, &format_size_3dec(seg.downloaded), -2);
            lv_set_subitem(seg_list, r, 2, &seg.info, -2);
        }
    }
}

unsafe extern "system" fn white_card_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            fill_solid(hdc, &rc, rgb(255, 255, 255));
            draw_rect_border(hdc, &rc, rgb(208, 208, 208));
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let cid = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(lparam as HWND);
            SetBkColor(hdc, rgb(255, 255, 255));
            SetTextColor(hdc, if cid == 9901 { rgb(0, 0, 235) } else { rgb(20, 20, 20) });
            APP.with(|c| c.borrow().as_ref().map(|a| a.brush_white as LRESULT).unwrap_or(0))
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn segbar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bm = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
            let old_bm = SelectObject(mem_dc, mem_bm);

            // Glossy silver track
            fill_vertical_band(mem_dc, &rc, (220, 224, 232), (252, 253, 255), (212, 218, 228));

            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Uuid;
            if !ptr.is_null() {
                let id = *ptr;
                APP.with(|c| {
                    if let Some(a) = c.borrow().as_ref() {
                        if let Some(d) = a.downloads.iter().find(|x| x.id == id) {
                            if let Some(total) = d.total_size {
                                if total > 0 && w > 2 {
                                    let inner_w = (w - 2) as f64;
                                    for seg in &d.segments {
                                        let x0 = 1 + ((seg.start as f64 / total as f64) * inner_w).round() as i32;
                                        let fill_w = ((seg.downloaded.min(seg.len()) as f64 / total as f64) * inner_w).round() as i32;
                                        if fill_w > 0 {
                                            let band = RECT {
                                                left: x0,
                                                top: 1,
                                                right: (x0 + fill_w.max(2)).min(w - 1),
                                                bottom: h - 1,
                                            };
                                            fill_vertical_band(mem_dc, &band, (22, 108, 210), (80, 175, 255), (0, 62, 148));
                                        }
                                        // Crisp red start marker
                                        let marker = RECT { left: x0, top: 1, right: x0 + 2, bottom: h - 1 };
                                        fill_solid(mem_dc, &marker, rgb(215, 25, 25));
                                    }
                                }
                            }
                        }
                    }
                });
            }

            draw_rect_border(mem_dc, &rc, rgb(130, 140, 160));
            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bm);
            DeleteObject(mem_bm);
            DeleteDC(mem_dc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CLOSE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Uuid;
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn progress_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetBkColor(hdc, rgb(240, 240, 240));
            SetTextColor(hdc, rgb(20, 20, 20));
            APP.with(|c| c.borrow().as_ref().map(|a| a.brush_bg as LRESULT).unwrap_or(0))
        }
        WM_NOTIFY => {
            let hdr = &*(lparam as *const NMHDR);
            if hdr.idFrom == IDC_PW_TAB && hdr.code == TCN_SELCHANGE {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Uuid;
                if !ptr.is_null() {
                    let id = *ptr;
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        if let Some(pw) = a.progress_wins.get_mut(&id) {
                            let tab = SendMessageW(pw.tab_ctrl, TCM_GETCURSEL, 0, 0) as i32;
                            pw.current_tab = tab;
                            let s0 = if tab == 0 { SW_SHOW } else { SW_HIDE };
                            let s1 = if tab == 1 { SW_SHOW } else { SW_HIDE };
                            let s2 = if tab == 2 { SW_SHOW } else { SW_HIDE };
                            ShowWindow(pw.card_hwnd, s0);
                            ShowWindow(pw.sl_check, s1);
                            ShowWindow(pw.sl_lbl, s1);
                            ShowWindow(pw.sl_edit, s1);
                            ShowWindow(pw.sl_unit, s1);
                            ShowWindow(pw.sl_rem, s1);
                            ShowWindow(pw.cp_dlg, s2);
                            ShowWindow(pw.cp_open_file, s2);
                            ShowWindow(pw.cp_open_dir, s2);
                            ShowWindow(pw.cp_exit, s2);
                            ShowWindow(pw.cp_shut_lbl, s2);
                            ShowWindow(pw.cp_shut_combo, s2);
                        }
                    });
                }
            }
            0
        }
        WM_COMMAND => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Uuid;
            if ptr.is_null() {
                return 0;
            }
            let id = *ptr;
            let cmd = wparam & 0xFFFF;
            let code = (wparam >> 16) & 0xFFFF;

            match cmd {
                IDC_PW_DETAILS => {
                    APP.with(|c| {
                        if let Some(pw) = c.borrow_mut().as_mut().unwrap().progress_wins.get_mut(&id) {
                            pw.show_details = !pw.show_details;
                            let sw = if pw.show_details { SW_SHOW } else { SW_HIDE };
                            ShowWindow(pw.seg_caption, sw);
                            ShowWindow(pw.seg_bar, sw);
                            ShowWindow(pw.seg_list, sw);
                            set_window_text(
                                pw.details_btn,
                                if pw.show_details { "<< Hide details" } else { "Show details >>" },
                            );
                            SetWindowPos(
                                hwnd,
                                null_mut(),
                                0,
                                0,
                                580,
                                if pw.show_details { 476 } else { 270 },
                                SWP_NOMOVE | SWP_NOZORDER,
                            );
                        }
                    });
                }
                IDC_PW_PAUSE => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        let st = a.downloads.iter().find(|d| d.id == id).map(|d| d.status.clone());
                        if let Some(s) = st {
                            if s.is_active() {
                                a.manager.pause(id);
                            } else if s == DownloadStatus::Complete {
                                SendMessageW(hwnd, WM_CLOSE, 0, 0);
                            } else {
                                a.start_or_resume_id(id, false);
                            }
                        }
                    });
                    refresh_progress_window(id);
                    refresh_main_list();
                }
                IDC_PW_CANCEL => {
                    APP.with(|c| {
                        c.borrow().as_ref().unwrap().manager.cancel(id);
                    });
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                IDC_PW_SL_CHK | IDC_PW_SL_REM | IDC_PW_SL_EDIT => {
                    if cmd == IDC_PW_SL_EDIT && code != EN_CHANGE as usize {
                        return 0;
                    }
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        if let Some(pw) = a.progress_wins.get(&id) {
                            let en = SendMessageW(pw.sl_check, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            let rem = SendMessageW(pw.sl_rem, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            let kb = get_window_text(pw.sl_edit).trim().parse::<u64>().unwrap_or(512).max(1);
                            EnableWindow(pw.sl_edit, if en { 1 } else { 0 });
                            a.manager.set_speed_limit(id, en, kb);
                            if let Some(d) = a.downloads.iter_mut().find(|x| x.id == id) {
                                d.speed_limit.enabled = en;
                                d.speed_limit.max_kb_per_sec = kb;
                                d.speed_limit.remember_for_file = rem;
                            }
                            a.dirty = true;
                        }
                    });
                }
                IDC_PW_CP_DLG | IDC_PW_CP_FILE | IDC_PW_CP_DIR | IDC_PW_CP_EXIT | IDC_PW_CP_SHUT => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        if let Some(pw) = a.progress_wins.get(&id) {
                            let mode = match SendMessageW(pw.cp_shut_combo, CB_GETCURSEL, 0, 0) {
                                1 => ShutdownMode::Sleep,
                                2 => ShutdownMode::Hibernate,
                                3 => ShutdownMode::Shutdown,
                                _ => ShutdownMode::None,
                            };
                            let opts = CompletionOptions {
                                show_complete_dialog: SendMessageW(pw.cp_dlg, BM_GETCHECK, 0, 0) == BST_CHECKED as isize,
                                open_file: SendMessageW(pw.cp_open_file, BM_GETCHECK, 0, 0) == BST_CHECKED as isize,
                                open_folder: SendMessageW(pw.cp_open_dir, BM_GETCHECK, 0, 0) == BST_CHECKED as isize,
                                exit_app: SendMessageW(pw.cp_exit, BM_GETCHECK, 0, 0) == BST_CHECKED as isize,
                                shutdown_mode: mode,
                            };
                            if let Some(d) = a.downloads.iter_mut().find(|x| x.id == id) {
                                d.completion_opts = opts;
                            }
                            a.dirty = true;
                        }
                    });
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Uuid;
            if !ptr.is_null() {
                let id = *Box::from_raw(ptr);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                APP.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        a.progress_wins.remove(&id);
                    }
                });
            }
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
