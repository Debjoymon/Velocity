use crate::bridge::{BatchCaptureRequest, CaptureRequest};
use crate::model::{detect_category, format_size};
use crate::storage::{
    extension_dir, is_extension_installed_in_browser, open_browser_extensions_page, open_file,
    open_folder, sync_embedded_extension,
};
use crate::ui::download_info_win::open_download_info_window;
use crate::ui::main_win::refresh_main_list;
use crate::ui::progress_win::open_progress_window;
use crate::ui::raster::file_icon_kind_for;
use crate::ui::state::{
    BatchWinState, PropertiesWinState, RefreshAddrWinState, SchedulerWinState,
    SpeedLimiterWinState, UpdaterWinState, APP, BG_BRUSH,
};
use crate::updater::{
    spawn_self_replace_and_relaunch, UpdateEvent, BUILD_DATE, BUILD_SHA, BUILD_VERSION,
};
use crate::ui::win32_util::{
    bring_window_to_front, center_rect, create_child, get_hinstance, get_window_text, lv_add_col,
    lv_insert_row, lv_set_subitem, rgb, set_window_text, to_wide,
};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use uuid::Uuid;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, SetBkColor, SetTextColor, HDC};
use windows_sys::Win32::UI::Controls::{
    LVITEMW, LVM_GETITEMSTATE, LVM_SETITEMSTATE, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_CHECKBOXES,
    LVS_EX_FULLROWSELECT, LVS_EX_GRIDLINES, LVS_REPORT, LVS_SINGLESEL, WC_LISTVIEWW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetWindowLongPtrW, LoadCursorW,
    MessageBoxW, RegisterClassExW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
    ShowWindow, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_GROUPBOX,
    BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, ES_AUTOHSCROLL,
    ES_PASSWORD, ES_READONLY, GWLP_USERDATA, ICON_SMALL, IDC_ARROW, MB_ICONINFORMATION, MB_OK,
    STM_SETICON, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC, WM_SETICON, WNDCLASSEXW,
    WS_BORDER, WS_CAPTION, WS_CHILD, WS_SYSMENU, WS_VISIBLE,
};

const BST_UNCHECKED: u32 = 0;
const BST_CHECKED: u32 = 1;
const SS_ICON: u32 = 0x03;
const SS_NOPREFIX: u32 = 0x80;

const IDC_AU_URL: usize = 5001;
const IDC_AU_AUTH: usize = 5002;
const IDC_AU_USER: usize = 5003;
const IDC_AU_PASS: usize = 5004;
const IDC_AU_OK: usize = 5005;
const IDC_AU_CANCEL: usize = 5006;

pub fn open_add_url_window(owner: HWND) {
    let existing = APP.with(|c| c.borrow().as_ref().map(|a| a.add_url_hwnd).unwrap_or(null_mut()));
    if !existing.is_null() {
        return;
    }

    let hinst = get_hinstance();
    let cls = to_wide("VelocityAddUrlWnd");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(add_url_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(rgb(240, 240, 240)),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);

        let (font, icon_sm) = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref().unwrap();
            (a.font_opt, a.icons.app_icon_small)
        });

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Enter new address to download").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            260,
            200,
            510,
            175,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        let prefill = crate::bridge::read_clipboard_url().unwrap_or_default();

        create_child(0, "STATIC", "Address:", WS_CHILD | WS_VISIBLE, 14, 18, 56, 20, hwnd, 0, font);
        let url_edit = create_child(
            0,
            "EDIT",
            &prefill,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            72,
            15,
            322,
            22,
            hwnd,
            IDC_AU_URL,
            font,
        );
        let _ = url_edit;

        create_child(
            0,
            "BUTTON",
            "OK",
            WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32,
            406,
            14,
            78,
            25,
            hwnd,
            IDC_AU_OK,
            font,
        );
        create_child(
            0,
            "BUTTON",
            "Cancel",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
            406,
            46,
            78,
            25,
            hwnd,
            IDC_AU_CANCEL,
            font,
        );

        create_child(
            0,
            "BUTTON",
            "Use authorization",
            WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
            72,
            48,
            150,
            20,
            hwnd,
            IDC_AU_AUTH,
            font,
        );
        create_child(0, "STATIC", "Login:", WS_CHILD | WS_VISIBLE, 72, 82, 42, 20, hwnd, 0, font);
        create_child(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            116,
            79,
            130,
            22,
            hwnd,
            IDC_AU_USER,
            font,
        );
        create_child(0, "STATIC", "Password:", WS_CHILD | WS_VISIBLE, 256, 82, 60, 20, hwnd, 0, font);
        create_child(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            318,
            79,
            130,
            22,
            hwnd,
            IDC_AU_PASS,
            font,
        );

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.add_url_hwnd = hwnd;
            }
        });
        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn add_url_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            if id == IDC_AU_OK {
                let url_hwnd = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_AU_URL as i32);
                let auth_hwnd = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_AU_AUTH as i32);
                let user_hwnd = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_AU_USER as i32);
                let pass_hwnd = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, IDC_AU_PASS as i32);
                let url = get_window_text(url_hwnd).trim().to_string();
                if url.starts_with("http://") || url.starts_with("https://") {
                    let use_auth = SendMessageW(auth_hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    let auth_u = use_auth.then(|| get_window_text(user_hwnd));
                    let auth_p = use_auth.then(|| get_window_text(pass_hwnd));
                    let main_hwnd = APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        a.add_url_hwnd = null_mut();
                        a.main_hwnd
                    });
                    DestroyWindow(hwnd);
                    open_download_info_window(main_hwnd, url, None, None, None, None, auth_u, auth_p, None, None, false, None, None);
                }
            } else if id == IDC_AU_CANCEL {
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.add_url_hwnd = null_mut();
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- Download Complete Window ----------
const IDC_CP_OPEN: usize = 5101;
const IDC_CP_FOLDER: usize = 5102;
const IDC_CP_CLOSE: usize = 5103;

pub fn open_complete_window(owner: HWND, id: Uuid) {
    let hinst = get_hinstance();
    let cls = to_wide("VelocityCompleteWnd");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(complete_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(rgb(240, 240, 240)),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);

        let info = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref()?;
            let d = a.downloads.iter().find(|x| x.id == id)?;
            Some((
                a.font_opt,
                a.font_opt_bold,
                a.icons.app_icon_small,
                a.icons.file_48(file_icon_kind_for(&d.file_name)),
                d.downloaded,
                d.save_path.to_string_lossy().to_string(),
            ))
        });
        let Some((font, font_bold, icon_sm, ficon48, downloaded, path_str)) = info else {
            return;
        };

        let (wx, wy) = center_rect(455, 188);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Download complete").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            wx,
            wy,
            455,
            188,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        let _ = owner;
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        let boxed = Box::into_raw(Box::new(id));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, boxed as isize);

        let icon_st = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ICON as u32, 16, 18, 48, 48, hwnd, 0, font);
        SendMessageW(icon_st, STM_SETICON, ficon48 as usize, 0);

        create_child(0, "STATIC", "Download complete!", WS_CHILD | WS_VISIBLE, 76, 18, 340, 20, hwnd, 0, font_bold);
        create_child(
            0,
            "STATIC",
            &format!("Downloaded {}", format_size(downloaded)),
            WS_CHILD | WS_VISIBLE,
            76,
            40,
            340,
            18,
            hwnd,
            0,
            font,
        );
        create_child(0, "STATIC", &path_str, WS_CHILD | WS_VISIBLE, 76, 60, 348, 34, hwnd, 0, font);

        create_child(0, "BUTTON", "Open", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 16, 112, 100, 26, hwnd, IDC_CP_OPEN, font);
        create_child(0, "BUTTON", "Open Folder", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 126, 112, 110, 26, hwnd, IDC_CP_FOLDER, font);
        create_child(0, "BUTTON", "Close", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 336, 112, 92, 26, hwnd, IDC_CP_CLOSE, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.complete_wins.insert(id, hwnd);
            }
        });
        ShowWindow(hwnd, SW_SHOW);
        bring_window_to_front(hwnd);
    }
}

unsafe extern "system" fn complete_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Uuid;
            if !ptr.is_null() {
                let id = *ptr;
                let cmd = wparam & 0xFFFF;
                if cmd == IDC_CP_OPEN || cmd == IDC_CP_FOLDER {
                    APP.with(|c| {
                        if let Some(a) = c.borrow().as_ref() {
                            if let Some(d) = a.downloads.iter().find(|x| x.id == id) {
                                if cmd == IDC_CP_OPEN {
                                    open_file(&d.save_path);
                                } else {
                                    open_folder(&d.save_path);
                                }
                            }
                        }
                    });
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                } else if cmd == IDC_CP_CLOSE {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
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
                        a.complete_wins.remove(&id);
                    }
                });
            }
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- Scheduler Window ----------
const IDC_SC_START: usize = 5201;
const IDC_SC_STOP: usize = 5202;
const IDC_SC_APPLY: usize = 5203;
const IDC_SC_CLOSE: usize = 5204;

pub fn open_scheduler_window(owner: HWND) {
    let existing = APP.with(|c| c.borrow().as_ref().and_then(|a| a.scheduler_win.as_ref().map(|s| s.hwnd)));
    if existing.is_some() {
        return;
    }

    let hinst = get_hinstance();
    let cls = to_wide("VelocitySchedulerWnd");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(scheduler_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(rgb(240, 240, 240)),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);

        let (font, icon_sm, sched) = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref().unwrap();
            (a.font_opt, a.icons.app_icon_small, a.settings.scheduler.clone())
        });

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Scheduler").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            280,
            200,
            435,
            245,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(0, "BUTTON", "Main Download Queue", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 14, 12, 392, 136, hwnd, 0, font);
        create_child(0, "STATIC", "Download at the same time:", WS_CHILD | WS_VISIBLE, 28, 42, 165, 20, hwnd, 0, font);
        let conc_combo = create_child(
            0,
            "COMBOBOX",
            "",
            WS_CHILD | WS_VISIBLE | CBS_DROPDOWNLIST as u32,
            198,
            39,
            64,
            140,
            hwnd,
            0,
            font,
        );
        let opts = [1usize, 2, 3, 4, 6, 8];
        let mut sel = 2usize;
        for (i, n) in opts.iter().enumerate() {
            SendMessageW(conc_combo, CB_ADDSTRING, 0, to_wide(&n.to_string()).as_ptr() as isize);
            if *n == sched.max_concurrent {
                sel = i;
            }
        }
        SendMessageW(conc_combo, CB_SETCURSEL, sel, 0);
        create_child(0, "STATIC", "files", WS_CHILD | WS_VISIBLE, 270, 42, 40, 20, hwnd, 0, font);

        let start_chk = create_child(0, "BUTTON", "Start queue at (HH:MM):", WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32, 28, 76, 165, 20, hwnd, 0, font);
        SendMessageW(start_chk, BM_SETCHECK, if sched.start_enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let start_edit = create_child(0, "EDIT", &sched.start_time, WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32, 198, 74, 64, 22, hwnd, 0, font);

        let stop_chk = create_child(0, "BUTTON", "Stop queue at (HH:MM):", WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32, 28, 108, 165, 20, hwnd, 0, font);
        SendMessageW(stop_chk, BM_SETCHECK, if sched.stop_enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let stop_edit = create_child(0, "EDIT", &sched.stop_time, WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32, 198, 106, 64, 22, hwnd, 0, font);

        create_child(0, "BUTTON", "Start now", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 14, 164, 92, 26, hwnd, IDC_SC_START, font);
        create_child(0, "BUTTON", "Stop", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 114, 164, 72, 26, hwnd, IDC_SC_STOP, font);
        create_child(0, "BUTTON", "Apply", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 240, 164, 78, 26, hwnd, IDC_SC_APPLY, font);
        create_child(0, "BUTTON", "Close", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 326, 164, 78, 26, hwnd, IDC_SC_CLOSE, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.scheduler_win = Some(SchedulerWinState {
                    hwnd,
                    conc_combo,
                    start_chk,
                    start_edit,
                    stop_chk,
                    stop_edit,
                });
            }
        });
        let _ = set_window_text;
        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn scheduler_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDC_SC_START => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        a.active_queues.insert("Main Download Queue".into());
                        a.pump_queues();
                    });
                }
                IDC_SC_STOP => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        a.active_queues.remove("Main Download Queue");
                    });
                }
                IDC_SC_APPLY => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        if let Some(sw) = a.scheduler_win.take() {
                            let opts = [1usize, 2, 3, 4, 6, 8];
                            let idx = SendMessageW(sw.conc_combo, CB_GETCURSEL, 0, 0) as usize;
                            a.settings.scheduler.max_concurrent = *opts.get(idx).unwrap_or(&4);
                            a.settings.scheduler.start_enabled = SendMessageW(sw.start_chk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            a.settings.scheduler.start_time = get_window_text(sw.start_edit);
                            a.settings.scheduler.stop_enabled = SendMessageW(sw.stop_chk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            a.settings.scheduler.stop_time = get_window_text(sw.stop_edit);
                            a.sync_settings();
                        }
                    });
                    DestroyWindow(hwnd);
                }
                IDC_SC_CLOSE => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.scheduler_win = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn cstr_to_string(ptr: *const u16) -> String {
    let mut len = 0;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

unsafe fn set_lv_checked(lv: HWND, row: usize, checked: bool) {
    let mut item: LVITEMW = std::mem::zeroed();
    item.state = if checked { 2u32 << 12 } else { 1u32 << 12 };
    item.stateMask = 0xF000;
    SendMessageW(lv, LVM_SETITEMSTATE, row, &item as *const _ as isize);
}

unsafe fn is_lv_checked(lv: HWND, row: usize) -> bool {
    let st = SendMessageW(lv, LVM_GETITEMSTATE, row, 0xF000);
    ((st >> 12) & 0xF) == 2
}

// ---------- Browser Extension Setup Helper (Chrome & Edge) ----------
const IDC_EXT_PATH: usize = 5301;
const IDC_EXT_COPY: usize = 5302;
const IDC_EXT_OPEN_DIR: usize = 5303;
const IDC_EXT_CHROME: usize = 5304;
const IDC_EXT_EDGE: usize = 5305;
const IDC_EXT_HIDE: usize = 5306;
const IDC_EXT_CLOSE: usize = 5307;

pub fn open_extension_setup_window(owner: HWND) {
    let existing = APP.with(|c| c.borrow().as_ref().map(|a| a.ext_setup_hwnd).unwrap_or(null_mut()));
    if !existing.is_null() {
        unsafe {
            ShowWindow(existing, SW_SHOW);
            SetForegroundWindow(existing);
        }
        return;
    }

    let ext_path = sync_embedded_extension()
        .unwrap_or_else(|_| extension_dir())
        .to_string_lossy()
        .to_string();
    let chrome_ok = is_extension_installed_in_browser("chrome");
    let edge_ok = is_extension_installed_in_browser("edge");

    let hinst = get_hinstance();
    let cls = to_wide("VelocityExtSetupWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(ext_setup_proc),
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

        let (font, font_bold, icon_sm, hide_startup) = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref().unwrap();
            (
                a.font_opt,
                a.font_opt_bold,
                a.icons.app_icon_small,
                a.settings.general.hide_ext_setup_on_startup,
            )
        });

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Install Velocity Browser Extension (Chrome & Edge)").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            240,
            150,
            548,
            372,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(
            0,
            "STATIC",
            "Browser Integration Setup (Chrome & Microsoft Edge)",
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            16,
            14,
            500,
            20,
            hwnd,
            0,
            font_bold,
        );

        let chrome_txt = if chrome_ok {
            "Google Chrome:   Installed"
        } else {
            "Google Chrome:   Not installed yet"
        };
        let edge_txt = if edge_ok {
            "Microsoft Edge:  Installed"
        } else {
            "Microsoft Edge:  Not installed yet"
        };
        create_child(0, "BUTTON", "Status", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 16, 40, 500, 62, hwnd, 0, font);
        create_child(0, "STATIC", chrome_txt, WS_CHILD | WS_VISIBLE, 30, 60, 220, 18, hwnd, 0, font);
        create_child(0, "STATIC", edge_txt, WS_CHILD | WS_VISIBLE, 270, 60, 220, 18, hwnd, 0, font);
        create_child(
            0,
            "STATIC",
            "Features: Cookies + Referer + UA capture, Right-click menus, Floating video panel",
            WS_CHILD | WS_VISIBLE,
            30,
            80,
            470,
            16,
            hwnd,
            0,
            font,
        );

        create_child(
            0,
            "STATIC",
            "Extension folder (auto-extracted by Velocity):",
            WS_CHILD | WS_VISIBLE,
            16,
            112,
            320,
            16,
            hwnd,
            0,
            font,
        );
        create_child(
            0,
            "EDIT",
            &ext_path,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_READONLY as u32,
            16,
            132,
            336,
            22,
            hwnd,
            IDC_EXT_PATH,
            font,
        );
        create_child(0, "BUTTON", "Copy Path", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 358, 131, 76, 24, hwnd, IDC_EXT_COPY, font);
        create_child(0, "BUTTON", "Open Folder", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 438, 131, 78, 24, hwnd, IDC_EXT_OPEN_DIR, font);

        create_child(0, "BUTTON", "Quick 1-Time Setup", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 16, 164, 500, 92, hwnd, 0, font);
        create_child(
            0,
            "STATIC",
            "1. Click \"Open Chrome Extensions\" or \"Open Edge Extensions\" below (path is auto-copied).\r\n2. Turn ON \"Developer mode\" (top-right in Chrome, left sidebar in Edge).\r\n3. Click \"Load unpacked\", press Ctrl+V, and select the Velocity extension folder.",
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            28,
            182,
            478,
            66,
            hwnd,
            0,
            font,
        );

        create_child(
            0,
            "BUTTON",
            "Open Chrome Extensions",
            WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32,
            16,
            266,
            174,
            28,
            hwnd,
            IDC_EXT_CHROME,
            font,
        );
        create_child(
            0,
            "BUTTON",
            "Open Edge Extensions",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
            198,
            266,
            170,
            28,
            hwnd,
            IDC_EXT_EDGE,
            font,
        );
        create_child(
            0,
            "BUTTON",
            "Close",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
            430,
            266,
            86,
            28,
            hwnd,
            IDC_EXT_CLOSE,
            font,
        );

        let hide_chk = create_child(
            0,
            "BUTTON",
            "Don't show this dialog automatically on startup",
            WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
            16,
            304,
            360,
            18,
            hwnd,
            IDC_EXT_HIDE,
            font,
        );
        SendMessageW(
            hide_chk,
            BM_SETCHECK,
            if hide_startup { BST_CHECKED } else { BST_UNCHECKED } as usize,
            0,
        );

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.ext_setup_hwnd = hwnd;
            }
        });
        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn ext_setup_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDC_EXT_COPY => {
                    let path_hwnd = GetDlgItem(hwnd, IDC_EXT_PATH as i32);
                    let path_str = get_window_text(path_hwnd);
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(path_str);
                    }
                    MessageBoxW(
                        hwnd,
                        to_wide("Extension folder path copied to clipboard!\nPaste it (Ctrl+V) in the 'Load unpacked' dialog.").as_ptr(),
                        to_wide("Velocity Extension").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_EXT_OPEN_DIR => {
                    let dir = sync_embedded_extension().unwrap_or_else(|_| extension_dir());
                    let _ = open::that(dir);
                }
                IDC_EXT_CHROME => {
                    if !open_browser_extensions_page("chrome") {
                        MessageBoxW(
                            hwnd,
                            to_wide("Google Chrome was not found on this PC.\nThe extension folder path has been copied to your clipboard.").as_ptr(),
                            to_wide("Velocity Extension").as_ptr(),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                }
                IDC_EXT_EDGE => {
                    if !open_browser_extensions_page("edge") {
                        MessageBoxW(
                            hwnd,
                            to_wide("Microsoft Edge was not found on this PC.\nThe extension folder path has been copied to your clipboard.").as_ptr(),
                            to_wide("Velocity Extension").as_ptr(),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                }
                IDC_EXT_HIDE => {
                    let chk_hwnd = GetDlgItem(hwnd, IDC_EXT_HIDE as i32);
                    let hide = SendMessageW(chk_hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    APP.with(|c| {
                        if let Some(a) = c.borrow_mut().as_mut() {
                            a.settings.general.hide_ext_setup_on_startup = hide;
                            a.sync_settings();
                        }
                    });
                }
                IDC_EXT_CLOSE => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.ext_setup_hwnd = null_mut();
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- Batch Download Links Window ("Download all links with Velocity") ----------
const IDC_BT_ALL: usize = 5401;
const IDC_BT_NONE: usize = 5402;
const IDC_BT_START: usize = 5403;
const IDC_BT_CANCEL: usize = 5404;

pub fn open_batch_links_window(owner: HWND, req: BatchCaptureRequest) {
    let old_hwnd = APP.with(|c| c.borrow_mut().as_mut().and_then(|a| a.batch_win.take().map(|b| b.hwnd)));
    if let Some(h) = old_hwnd {
        unsafe { DestroyWindow(h) };
    }

    let hinst = get_hinstance();
    let cls = to_wide("VelocityBatchWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(batch_proc),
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

        let (font, icon_sm) = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref().unwrap();
            (a.font_opt, a.icons.app_icon_small)
        });

        let count = req.links.len();
        let (wx, wy) = center_rect(636, 422);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Download All Links with Velocity").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            wx,
            wy,
            636,
            422,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        let _ = owner;
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(
            0,
            "STATIC",
            &format!("Captured {count} link(s). Select the files you want to download with Velocity:"),
            WS_CHILD | WS_VISIBLE,
            14,
            12,
            590,
            18,
            hwnd,
            0,
            font,
        );

        let lv_cls = cstr_to_string(WC_LISTVIEWW);
        let lv = create_child(
            0,
            &lv_cls,
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | LVS_REPORT | LVS_SINGLESEL,
            14,
            34,
            592,
            298,
            hwnd,
            0,
            font,
        );
        let ex_style = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES;
        SendMessageW(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_style as usize, ex_style as isize);
        lv_add_col(lv, 0, "File / Link", 212);
        lv_add_col(lv, 1, "URL", 356);

        for (i, item) in req.links.iter().enumerate() {
            let label = item
                .text
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .map(|t| t.to_string())
                .unwrap_or_else(|| crate::engine::extract_filename(None, &item.url));
            lv_insert_row(lv, i as i32, &label, -1);
            lv_set_subitem(lv, i as i32, 1, &item.url, -2);
            set_lv_checked(lv, i, true);
        }

        create_child(0, "BUTTON", "Check All", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 14, 344, 88, 26, hwnd, IDC_BT_ALL, font);
        create_child(0, "BUTTON", "Uncheck All", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 110, 344, 94, 26, hwnd, IDC_BT_NONE, font);
        create_child(
            0,
            "BUTTON",
            "Download Selected",
            WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32,
            382,
            344,
            136,
            26,
            hwnd,
            IDC_BT_START,
            font,
        );
        create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 526, 344, 80, 26, hwnd, IDC_BT_CANCEL, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.batch_win = Some(BatchWinState { hwnd, lv, req });
            }
        });
        ShowWindow(hwnd, SW_SHOW);
        bring_window_to_front(hwnd);
    }
}

unsafe extern "system" fn batch_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDC_BT_ALL | IDC_BT_NONE => {
                    let check = (wparam & 0xFFFF) == IDC_BT_ALL;
                    APP.with(|c| {
                        if let Some(bw) = c.borrow().as_ref().and_then(|a| a.batch_win.as_ref()) {
                            for i in 0..bw.req.links.len() {
                                set_lv_checked(bw.lv, i, check);
                            }
                        }
                    });
                }
                IDC_BT_START => {
                    let first_started = APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        let bw = a.batch_win.take()?;
                        let mut first_id: Option<Uuid> = None;
                        let start_now = !a.settings.downloads.add_to_queue_only;
                        for (i, link) in bw.req.links.into_iter().enumerate() {
                            if !is_lv_checked(bw.lv, i) {
                                continue;
                            }
                            let fname = crate::engine::extract_filename(None, &link.url);
                            let cat = detect_category(&fname, &a.settings);
                            let dir = a.settings.dir_for_category(&cat);
                            let save_path: PathBuf = dir.join(&fname);
                            let desc = link.text.unwrap_or_default();
                            let item = a.create_download_item(
                                link.url,
                                None,
                                fname,
                                save_path,
                                cat,
                                desc,
                                None,
                                false,
                                bw.req.referer.clone(),
                                bw.req.user_agent.clone(),
                                bw.req.cookies.clone(),
                                None,
                                None,
                                None,
                                None,
                                false,
                                None,
                                start_now && first_id.is_none(),
                            );
                            if first_id.is_none() {
                                first_id = Some(item.id);
                            }
                        }
                        if start_now {
                            a.active_queues.insert("Main Download Queue".into());
                            a.pump_queues();
                        }
                        first_id.map(|id| (id, start_now))
                    });
                    DestroyWindow(hwnd);
                    refresh_main_list();
                    if let Some((id, true)) = first_started {
                        open_progress_window(id);
                    }
                }
                IDC_BT_CANCEL => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.batch_win = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- Download Properties Window ----------
const IDC_PROP_REFRESH: usize = 5401;
const IDC_PROP_BROWSE: usize = 5402;
const IDC_PROP_OPEN_DIR: usize = 5403;
const IDC_PROP_OK: usize = 5404;
const IDC_PROP_CANCEL: usize = 5405;

pub fn open_properties_window(_owner: HWND, id: Uuid) {
    let existing = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.properties_win.as_ref().map(|p| (p.hwnd, p.item_id)))
    });
    if let Some((h, eid)) = existing {
        if eid == id {
            bring_window_to_front(h);
            return;
        }
        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.properties_win = None;
            }
        });
        unsafe { DestroyWindow(h) };
    }

    let snap = APP.with(|c| {
        let opt = c.borrow();
        let a = opt.as_ref()?;
        let item = a.downloads.iter().find(|d| d.id == id)?.clone();
        let kind = file_icon_kind_for(&item.file_name);
        let cats = a.settings.all_categories();
        Some((
            item,
            cats,
            a.font_opt,
            a.font_opt_bold,
            a.icons.app_icon_small,
            a.icons.file_48(kind),
        ))
    });
    let Some((item, cats, font, font_bold, icon_sm, file_icon)) = snap else {
        return;
    };

    let hinst = get_hinstance();
    let cls = to_wide("VelocityPropertiesWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(properties_proc),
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

        let w = 548;
        let h = 468;
        let (x, y) = center_rect(w, h);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Download Properties").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        let ic = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ICON, 16, 14, 48, 48, hwnd, 0, font);
        SendMessageW(ic, STM_SETICON, file_icon as usize, 0);

        create_child(
            0,
            "STATIC",
            &item.file_name,
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            74,
            16,
            450,
            20,
            hwnd,
            0,
            font_bold,
        );
        let size_txt = item.total_size.map(format_size).unwrap_or_else(|| "Unknown".to_string());
        let info_line = format!(
            "Status: {}   |   {} / {}   |   Last try: {}",
            item.status.display_text(item.downloaded, item.total_size),
            format_size(item.downloaded),
            size_txt,
            item.last_try_short()
        );
        create_child(0, "STATIC", &info_line, WS_CHILD | WS_VISIBLE | SS_NOPREFIX, 74, 38, 450, 18, hwnd, 0, font);

        create_child(0, "STATIC", "Address:", WS_CHILD | WS_VISIBLE, 16, 76, 80, 18, hwnd, 0, font);
        let url_edit = create_child(
            0,
            "EDIT",
            &item.url,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            102,
            73,
            336,
            23,
            hwnd,
            0,
            font,
        );
        create_child(0, "BUTTON", "Refresh...", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 444, 72, 80, 24, hwnd, IDC_PROP_REFRESH, font);

        create_child(0, "STATIC", "Referer:", WS_CHILD | WS_VISIBLE, 16, 108, 80, 18, hwnd, 0, font);
        let ref_edit = create_child(
            0,
            "EDIT",
            item.referer.as_deref().unwrap_or(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            102,
            105,
            422,
            23,
            hwnd,
            0,
            font,
        );

        create_child(0, "STATIC", "Category:", WS_CHILD | WS_VISIBLE, 16, 140, 80, 18, hwnd, 0, font);
        let cat_combo = create_child(
            0,
            "COMBOBOX",
            "",
            WS_CHILD | WS_VISIBLE | CBS_DROPDOWNLIST as u32,
            102,
            137,
            200,
            200,
            hwnd,
            0,
            font,
        );
        let mut sel_cat = 0usize;
        for (i, c) in cats.iter().enumerate() {
            let cw = to_wide(c);
            SendMessageW(cat_combo, CB_ADDSTRING, 0, cw.as_ptr() as isize);
            if c.eq_ignore_ascii_case(&item.category) {
                sel_cat = i;
            }
        }
        SendMessageW(cat_combo, CB_SETCURSEL, sel_cat, 0);

        create_child(0, "STATIC", "Save As:", WS_CHILD | WS_VISIBLE, 16, 174, 80, 18, hwnd, 0, font);
        let save_edit = create_child(
            0,
            "EDIT",
            &item.save_path.to_string_lossy(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            102,
            171,
            378,
            23,
            hwnd,
            0,
            font,
        );
        create_child(0, "BUTTON", "...", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 486, 170, 38, 24, hwnd, IDC_PROP_BROWSE, font);

        create_child(0, "STATIC", "Description:", WS_CHILD | WS_VISIBLE, 16, 206, 80, 18, hwnd, 0, font);
        let desc_edit = create_child(
            0,
            "EDIT",
            &item.description,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            102,
            203,
            422,
            23,
            hwnd,
            0,
            font,
        );

        create_child(0, "BUTTON", "Authorization", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 16, 238, 508, 66, hwnd, 0, font);
        create_child(0, "STATIC", "Login:", WS_CHILD | WS_VISIBLE, 30, 265, 50, 18, hwnd, 0, font);
        let user_edit = create_child(
            0,
            "EDIT",
            item.auth_user.as_deref().unwrap_or(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            82,
            262,
            168,
            23,
            hwnd,
            0,
            font,
        );
        create_child(0, "STATIC", "Password:", WS_CHILD | WS_VISIBLE, 264, 265, 62, 18, hwnd, 0, font);
        let pass_edit = create_child(
            0,
            "EDIT",
            item.auth_pass.as_deref().unwrap_or(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            330,
            262,
            178,
            23,
            hwnd,
            0,
            font,
        );

        create_child(0, "BUTTON", "Session Details", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 16, 314, 508, 68, hwnd, 0, font);
        let res_txt = if item.resume_capable { "Yes" } else { "No" };
        let ck_txt = match item.cookies.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(c) => format!("Captured ({} chars)", c.len()),
            None => "None".to_string(),
        };
        let meta1 = format!("Resume capability: {}   |   Segments: {}", res_txt, item.segments.len());
        let meta2 = format!("Cookies: {}", ck_txt);
        create_child(0, "STATIC", &meta1, WS_CHILD | WS_VISIBLE, 30, 336, 476, 18, hwnd, 0, font);
        create_child(0, "STATIC", &meta2, WS_CHILD | WS_VISIBLE, 30, 356, 476, 18, hwnd, 0, font);

        create_child(0, "BUTTON", "Open Folder", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 16, 396, 102, 26, hwnd, IDC_PROP_OPEN_DIR, font);
        create_child(0, "BUTTON", "OK", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 352, 396, 82, 26, hwnd, IDC_PROP_OK, font);
        create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 442, 396, 82, 26, hwnd, IDC_PROP_CANCEL, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.properties_win = Some(PropertiesWinState {
                    hwnd,
                    item_id: id,
                    url_edit,
                    ref_edit,
                    cat_combo,
                    save_edit,
                    desc_edit,
                    user_edit,
                    pass_edit,
                });
            }
        });
        bring_window_to_front(hwnd);
    }
}

unsafe extern "system" fn properties_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDC_PROP_REFRESH => {
                    let info = APP.with(|c| {
                        let opt = c.borrow();
                        let a = opt.as_ref()?;
                        let pw = a.properties_win.as_ref()?;
                        Some((a.main_hwnd, pw.item_id))
                    });
                    if let Some((main_hwnd, item_id)) = info {
                        APP.with(|c| {
                            if let Some(a) = c.borrow_mut().as_mut() {
                                a.properties_win = None;
                            }
                        });
                        DestroyWindow(hwnd);
                        open_refresh_address_window(main_hwnd, item_id);
                    }
                }
                IDC_PROP_BROWSE => {
                    let cur = APP.with(|c| {
                        c.borrow()
                            .as_ref()
                            .and_then(|a| a.properties_win.as_ref().map(|p| p.save_edit))
                    });
                    if let Some(se) = cur {
                        let cur_path = get_window_text(se);
                        let p = PathBuf::from(&cur_path);
                        let mut dlg = rfd::FileDialog::new();
                        if let Some(dir) = p.parent() {
                            dlg = dlg.set_directory(dir);
                        }
                        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                            dlg = dlg.set_file_name(name);
                        }
                        if let Some(chosen) = dlg.save_file() {
                            set_window_text(se, &chosen.to_string_lossy());
                        }
                    }
                }
                IDC_PROP_OPEN_DIR => {
                    let se_opt = APP.with(|c| {
                        c.borrow()
                            .as_ref()
                            .and_then(|a| a.properties_win.as_ref().map(|p| p.save_edit))
                    });
                    if let Some(se) = se_opt {
                        let p = PathBuf::from(get_window_text(se));
                        open_folder(&p);
                    }
                }
                IDC_PROP_OK => {
                    let handles = APP.with(|c| {
                        let opt = c.borrow();
                        let pw = opt.as_ref()?.properties_win.as_ref()?;
                        Some((
                            pw.item_id,
                            pw.url_edit,
                            pw.ref_edit,
                            pw.cat_combo,
                            pw.save_edit,
                            pw.desc_edit,
                            pw.user_edit,
                            pw.pass_edit,
                        ))
                    });
                    if let Some((item_id, ue, re, cc, se, de, uie, pie)) = handles {
                        let new_url = get_window_text(ue).trim().to_string();
                        let new_ref = get_window_text(re).trim().to_string();
                        let cat_idx = SendMessageW(cc, CB_GETCURSEL, 0, 0) as usize;
                        let new_save = get_window_text(se).trim().to_string();
                        let new_desc = get_window_text(de);
                        let new_user = get_window_text(uie).trim().to_string();
                        let new_pass = get_window_text(pie);

                        APP.with(|c| {
                            if let Some(a) = c.borrow_mut().as_mut() {
                                let cats = a.settings.all_categories();
                                if let Some(item) = a.downloads.iter_mut().find(|d| d.id == item_id) {
                                    if !new_url.is_empty() && new_url != item.url {
                                        item.url = new_url;
                                        item.final_url = None;
                                    }
                                    item.referer = if new_ref.is_empty() { None } else { Some(new_ref) };
                                    if let Some(cat) = cats.get(cat_idx) {
                                        item.category = cat.clone();
                                    }
                                    if !item.status.is_active() && !new_save.is_empty() {
                                        let pb = PathBuf::from(&new_save);
                                        if let Some(name) = pb.file_name().map(|s| s.to_string_lossy().to_string()) {
                                            item.file_name = name;
                                        }
                                        item.save_path = pb;
                                    }
                                    item.description = new_desc;
                                    item.auth_user = if new_user.is_empty() { None } else { Some(new_user) };
                                    item.auth_pass = if new_pass.is_empty() { None } else { Some(new_pass) };
                                }
                                a.properties_win = None;
                                a.dirty = true;
                                a.save_all();
                            }
                        });
                        DestroyWindow(hwnd);
                        refresh_main_list();
                    }
                }
                IDC_PROP_CANCEL => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.properties_win = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- Refresh Download Address Window ----------
const IDC_RF_OPEN_PAGE: usize = 5501;
const IDC_RF_OK: usize = 5502;
const IDC_RF_CANCEL: usize = 5503;

pub fn handle_browser_refresh_capture(req: CaptureRequest) -> bool {
    let info = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.refresh_addr_win.as_ref().map(|rw| (rw.hwnd, rw.item_id, rw.resume_chk)))
    });
    let Some((hwnd, item_id, resume_chk)) = info else {
        return false;
    };
    let start_now = unsafe { SendMessageW(resume_chk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize };
    APP.with(|c| {
        if let Some(a) = c.borrow_mut().as_mut() {
            a.refresh_addr_win = None;
            a.apply_refreshed_address(
                item_id,
                req.url,
                req.referer,
                req.user_agent,
                req.cookies,
                start_now,
            );
        }
    });
    unsafe { DestroyWindow(hwnd) };
    refresh_main_list();
    if start_now {
        open_progress_window(item_id);
    }
    true
}

pub fn open_refresh_address_window(_owner: HWND, id: Uuid) {
    let existing = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.refresh_addr_win.as_ref().map(|rw| rw.hwnd))
    });
    if let Some(h) = existing {
        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.refresh_addr_win = None;
            }
        });
        unsafe { DestroyWindow(h) };
    }

    let snap = APP.with(|c| {
        let opt = c.borrow();
        let a = opt.as_ref()?;
        let item = a.downloads.iter().find(|d| d.id == id)?.clone();
        Some((item, a.font_opt, a.font_opt_bold, a.icons.app_icon_small))
    });
    let Some((item, font, font_bold, icon_sm)) = snap else {
        return;
    };

    let hinst = get_hinstance();
    let cls = to_wide("VelocityRefreshAddrWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(refresh_addr_proc),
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

        let w = 560;
        let h = 322;
        let (x, y) = center_rect(w, h);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Refresh Download Address").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(0, "STATIC", &item.file_name, WS_CHILD | WS_VISIBLE | SS_NOPREFIX, 16, 14, 514, 20, hwnd, 0, font_bold);
        let tot_txt = item.total_size.map(format_size).unwrap_or_else(|| "Unknown".to_string());
        let prog_txt = format!(
            "{} / {} downloaded — existing .vdm.part will be resumed from current offset.",
            format_size(item.downloaded),
            tot_txt
        );
        create_child(0, "STATIC", &prog_txt, WS_CHILD | WS_VISIBLE, 16, 36, 514, 18, hwnd, 0, font);
        let status_lbl = create_child(
            0,
            "STATIC",
            "Waiting for browser capture OR paste the new download link below:",
            WS_CHILD | WS_VISIBLE,
            16,
            60,
            514,
            18,
            hwnd,
            0,
            font,
        );
        create_child(
            0,
            "BUTTON",
            "Open Source Page in Browser",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
            16,
            84,
            210,
            25,
            hwnd,
            IDC_RF_OPEN_PAGE,
            font,
        );

        let prefill_url = crate::bridge::read_clipboard_url()
            .filter(|u| u != &item.url)
            .unwrap_or_else(|| item.url.clone());

        create_child(0, "STATIC", "New URL:", WS_CHILD | WS_VISIBLE, 16, 124, 72, 18, hwnd, 0, font);
        let url_edit = create_child(
            0,
            "EDIT",
            &prefill_url,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            92,
            121,
            438,
            23,
            hwnd,
            0,
            font,
        );
        create_child(0, "STATIC", "Referer:", WS_CHILD | WS_VISIBLE, 16, 156, 72, 18, hwnd, 0, font);
        let ref_edit = create_child(
            0,
            "EDIT",
            item.referer.as_deref().unwrap_or(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            92,
            153,
            438,
            23,
            hwnd,
            0,
            font,
        );
        create_child(0, "STATIC", "Cookies:", WS_CHILD | WS_VISIBLE, 16, 188, 72, 18, hwnd, 0, font);
        let cookies_edit = create_child(
            0,
            "EDIT",
            item.cookies.as_deref().unwrap_or(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            92,
            185,
            438,
            23,
            hwnd,
            0,
            font,
        );

        let resume_chk = create_child(
            0,
            "BUTTON",
            "Resume download immediately after updating address",
            WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
            92,
            218,
            380,
            20,
            hwnd,
            0,
            font,
        );
        SendMessageW(resume_chk, BM_SETCHECK, BST_CHECKED as usize, 0);

        create_child(0, "BUTTON", "OK", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 358, 250, 82, 26, hwnd, IDC_RF_OK, font);
        create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 448, 250, 82, 26, hwnd, IDC_RF_CANCEL, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.refresh_addr_win = Some(RefreshAddrWinState {
                    hwnd,
                    item_id: id,
                    url_edit,
                    ref_edit,
                    cookies_edit,
                    resume_chk,
                    status_lbl,
                });
            }
        });
        bring_window_to_front(hwnd);
    }
}

unsafe extern "system" fn refresh_addr_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDC_RF_OPEN_PAGE => {
                    let target = APP.with(|c| {
                        let opt = c.borrow();
                        let a = opt.as_ref()?;
                        let rw = a.refresh_addr_win.as_ref()?;
                        let item = a.downloads.iter().find(|d| d.id == rw.item_id)?;
                        Some(
                            item.referer
                                .clone()
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or_else(|| item.url.clone()),
                        )
                    });
                    if let Some(url) = target {
                        let _ = open::that(url);
                    }
                }
                IDC_RF_OK => {
                    let handles = APP.with(|c| {
                        let opt = c.borrow();
                        let rw = opt.as_ref()?.refresh_addr_win.as_ref()?;
                        Some((rw.item_id, rw.url_edit, rw.ref_edit, rw.cookies_edit, rw.resume_chk))
                    });
                    if let Some((item_id, ue, re, ce, rchk)) = handles {
                        let new_url = get_window_text(ue).trim().to_string();
                        if !new_url.starts_with("http://") && !new_url.starts_with("https://") {
                            MessageBoxW(
                                hwnd,
                                to_wide("Please enter a valid http:// or https:// download URL.").as_ptr(),
                                to_wide("Refresh Download Address").as_ptr(),
                                MB_OK | MB_ICONINFORMATION,
                            );
                            return 0;
                        }
                        let new_ref = get_window_text(re).trim().to_string();
                        let new_ck = get_window_text(ce).trim().to_string();
                        let start_now = SendMessageW(rchk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                        APP.with(|c| {
                            if let Some(a) = c.borrow_mut().as_mut() {
                                a.refresh_addr_win = None;
                                a.apply_refreshed_address(
                                    item_id,
                                    new_url,
                                    if new_ref.is_empty() { None } else { Some(new_ref) },
                                    None,
                                    if new_ck.is_empty() { None } else { Some(new_ck) },
                                    start_now,
                                );
                            }
                        });
                        DestroyWindow(hwnd);
                        refresh_main_list();
                        if start_now {
                            open_progress_window(item_id);
                        }
                    }
                }
                IDC_RF_CANCEL => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.refresh_addr_win = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- Global Speed Limiter Settings Window ----------
const IDC_SLG_ENABLE: usize = 5601;
const IDC_SLG_KBPS: usize = 5602;
const IDC_SLG_P1: usize = 5611;
const IDC_SLG_P2: usize = 5612;
const IDC_SLG_P3: usize = 5613;
const IDC_SLG_P4: usize = 5614;
const IDC_SLG_P5: usize = 5615;
const IDC_SLG_OK: usize = 5620;
const IDC_SLG_CANCEL: usize = 5621;

pub fn open_speed_limiter_window(_owner: HWND) {
    let existing = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.speed_limiter_win.as_ref().map(|s| s.hwnd))
    });
    if let Some(h) = existing {
        bring_window_to_front(h);
        return;
    }

    let (enabled, kbps, font, font_bold, icon_sm) = APP.with(|c| {
        let opt = c.borrow();
        let a = opt.as_ref().unwrap();
        (
            a.settings.speed_limiter.enabled,
            a.settings.speed_limiter.max_kb_per_sec,
            a.font_opt,
            a.font_opt_bold,
            a.icons.app_icon_small,
        )
    });

    let hinst = get_hinstance();
    let cls = to_wide("VelocitySpeedLimiterWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(speed_limiter_proc),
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

        let w = 416;
        let h = 232;
        let (x, y) = center_rect(w, h);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Speed Limiter Settings").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(0, "STATIC", "Global Download Speed Limiter", WS_CHILD | WS_VISIBLE, 16, 14, 370, 20, hwnd, 0, font_bold);
        let enable_chk = create_child(
            0,
            "BUTTON",
            "Turn on Global Speed Limiter",
            WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
            16,
            40,
            300,
            20,
            hwnd,
            IDC_SLG_ENABLE,
            font,
        );
        SendMessageW(enable_chk, BM_SETCHECK, if enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        create_child(0, "STATIC", "Maximum download speed:", WS_CHILD | WS_VISIBLE, 16, 72, 160, 18, hwnd, 0, font);
        let kbps_edit = create_child(
            0,
            "EDIT",
            &kbps.to_string(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            178,
            69,
            96,
            23,
            hwnd,
            IDC_SLG_KBPS,
            font,
        );
        create_child(0, "STATIC", "KBytes/sec", WS_CHILD | WS_VISIBLE, 282, 72, 90, 18, hwnd, 0, font);

        create_child(0, "STATIC", "Quick presets:", WS_CHILD | WS_VISIBLE, 16, 102, 120, 16, hwnd, 0, font);
        let presets: [(usize, &str); 5] = [
            (IDC_SLG_P1, "256 KB/s"),
            (IDC_SLG_P2, "512 KB/s"),
            (IDC_SLG_P3, "1 MB/s"),
            (IDC_SLG_P4, "2 MB/s"),
            (IDC_SLG_P5, "5 MB/s"),
        ];
        for (i, (pid, lbl)) in presets.iter().enumerate() {
            create_child(
                0,
                "BUTTON",
                lbl,
                WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                16 + (i as i32) * 75,
                120,
                70,
                23,
                hwnd,
                *pid,
                font,
            );
        }

        create_child(0, "BUTTON", "OK", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 214, 152, 82, 26, hwnd, IDC_SLG_OK, font);
        create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 304, 152, 82, 26, hwnd, IDC_SLG_CANCEL, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.speed_limiter_win = Some(SpeedLimiterWinState {
                    hwnd,
                    enable_chk,
                    kbps_edit,
                });
            }
        });
        bring_window_to_front(hwnd);
    }
}

unsafe extern "system" fn speed_limiter_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let preset_val = match id {
                IDC_SLG_P1 => Some(256u64),
                IDC_SLG_P2 => Some(512),
                IDC_SLG_P3 => Some(1024),
                IDC_SLG_P4 => Some(2048),
                IDC_SLG_P5 => Some(5120),
                _ => None,
            };
            if let Some(val) = preset_val {
                let handles = APP.with(|c| {
                    let opt = c.borrow();
                    let sw = opt.as_ref()?.speed_limiter_win.as_ref()?;
                    Some((sw.enable_chk, sw.kbps_edit))
                });
                if let Some((echk, kedit)) = handles {
                    set_window_text(kedit, &val.to_string());
                    SendMessageW(echk, BM_SETCHECK, BST_CHECKED as usize, 0);
                }
                return 0;
            }
            match id {
                IDC_SLG_OK => {
                    let handles = APP.with(|c| {
                        let opt = c.borrow();
                        let sw = opt.as_ref()?.speed_limiter_win.as_ref()?;
                        Some((sw.enable_chk, sw.kbps_edit))
                    });
                    if let Some((echk, kedit)) = handles {
                        let en = SendMessageW(echk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                        let parsed = get_window_text(kedit).trim().parse::<u64>().unwrap_or(512).max(1);
                        APP.with(|c| {
                            if let Some(a) = c.borrow_mut().as_mut() {
                                a.settings.speed_limiter.enabled = en;
                                a.settings.speed_limiter.max_kb_per_sec = parsed;
                                a.speed_limiter_win = None;
                                a.sync_settings();
                            }
                        });
                        DestroyWindow(hwnd);
                        crate::ui::main_win::refresh_speed_limiter_ui();
                    }
                }
                IDC_SLG_CANCEL => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.speed_limiter_win = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------- In-App Auto-Updater Window ----------
const PBM_SETRANGE32: u32 = 0x0406;
const PBM_SETPOS: u32 = 0x0402;

const IDC_UPD_CHECK: usize = 5701;
const IDC_UPD_INSTALL: usize = 5702;
const IDC_UPD_OPEN_WEB: usize = 5703;
const IDC_UPD_CLOSE: usize = 5704;

pub fn handle_update_event(main_hwnd: HWND, ev: UpdateEvent) {
    match ev {
        UpdateEvent::CheckDone { silent, result } => {
            let ui_handles = APP.with(|c| {
                let opt = c.borrow();
                let a = opt.as_ref()?;
                let uw = a.updater_win.as_ref()?;
                Some((uw.status_lbl, uw.details_lbl, uw.check_btn, uw.install_btn))
            });
            match ui_handles {
                Some((status_lbl, details_lbl, check_btn, install_btn)) => {
                    match result {
                        Ok(info) => {
                            let mb = info.asset_size as f64 / (1024.0 * 1024.0);
                            let short_sha = if info.local_sha256.len() >= 8 {
                                &info.local_sha256[..8]
                            } else {
                                &info.local_sha256
                            };
                            let detail = format!(
                                "Release: {} ({:.2} MB)  |  Local SHA: {}  |  Updated: {}",
                                info.tag_name,
                                mb,
                                short_sha,
                                if info.updated_at.len() >= 10 {
                                    &info.updated_at[..10]
                                } else {
                                    &info.updated_at
                                }
                            );
                            let avail = info.update_available;
                            APP.with(|c| {
                                if let Some(uw) = c.borrow_mut().as_mut().and_then(|a| a.updater_win.as_mut()) {
                                    uw.latest = Some(info);
                                    uw.busy = false;
                                }
                            });
                            set_window_text(
                                status_lbl,
                                if avail {
                                    "A new Velocity update is available! Click 'Update & Restart'."
                                } else {
                                    "You are running the latest version of Velocity."
                                },
                            );
                            set_window_text(details_lbl, &detail);
                            unsafe {
                                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(check_btn, 1);
                                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                                    install_btn,
                                    if avail { 1 } else { 0 },
                                );
                            }
                        }
                        Err(err) => {
                            APP.with(|c| {
                                if let Some(uw) = c.borrow_mut().as_mut().and_then(|a| a.updater_win.as_mut()) {
                                    uw.latest = None;
                                    uw.busy = false;
                                }
                            });
                            set_window_text(status_lbl, &err);
                            set_window_text(details_lbl, "");
                            unsafe {
                                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(check_btn, 1);
                                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(install_btn, 0);
                            }
                        }
                    }
                }
                None => {
                    if silent {
                        if let Ok(info) = result {
                            if info.update_available {
                                crate::ui::main_win::notify_update_available(
                                    main_hwnd,
                                    "Velocity Update Available! Open Help -> Check for updates to install.",
                                );
                            }
                        }
                    }
                }
            }
        }
        UpdateEvent::DownloadProgress { downloaded, total } => {
            let handles = APP.with(|c| {
                let opt = c.borrow();
                let uw = opt.as_ref()?.updater_win.as_ref()?;
                Some((uw.status_lbl, uw.pbar))
            });
            if let Some((status_lbl, pbar)) = handles {
                let pct = if total > 0 {
                    ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as u32
                } else {
                    0
                };
                let permille = if total > 0 {
                    ((downloaded as f64 / total as f64) * 1000.0).clamp(0.0, 1000.0) as usize
                } else {
                    0
                };
                let txt = format!(
                    "Downloading update... {} / {} ({pct}%)",
                    format_size(downloaded),
                    format_size(total)
                );
                set_window_text(status_lbl, &txt);
                unsafe {
                    SendMessageW(pbar, PBM_SETPOS, permille, 0);
                }
            }
        }
        UpdateEvent::InstallReady(res) => match res {
            Ok(new_exe) => match spawn_self_replace_and_relaunch(&new_exe) {
                Ok(()) => {
                    APP.with(|c| {
                        if let Some(a) = c.borrow_mut().as_mut() {
                            a.force_exit = true;
                        }
                    });
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                            main_hwnd,
                            WM_CLOSE,
                            0,
                            0,
                        );
                    }
                }
                Err(err) => {
                    let handles = APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let uw = opt.as_mut()?.updater_win.as_mut()?;
                        uw.busy = false;
                        Some((uw.status_lbl, uw.check_btn, uw.install_btn))
                    });
                    if let Some((status_lbl, check_btn, install_btn)) = handles {
                        set_window_text(status_lbl, &err);
                        unsafe {
                            windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(check_btn, 1);
                            windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(install_btn, 1);
                        }
                    }
                }
            },
            Err(err) => {
                let handles = APP.with(|c| {
                    let mut opt = c.borrow_mut();
                    let uw = opt.as_mut()?.updater_win.as_mut()?;
                    uw.busy = false;
                    Some((uw.status_lbl, uw.check_btn, uw.install_btn))
                });
                if let Some((status_lbl, check_btn, install_btn)) = handles {
                    set_window_text(status_lbl, &err);
                    unsafe {
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(check_btn, 1);
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(install_btn, 1);
                    }
                }
            }
        },
    }
}

pub fn open_updater_window(_owner: HWND) {
    let existing = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.updater_win.as_ref().map(|u| u.hwnd))
    });
    if let Some(h) = existing {
        bring_window_to_front(h);
        return;
    }

    let (repo, token, auto_chk_val, font, font_bold, icon_sm) = APP.with(|c| {
        let opt = c.borrow();
        let a = opt.as_ref().unwrap();
        (
            a.settings.updater.repo.clone(),
            a.settings.updater.github_token.clone(),
            a.settings.updater.auto_check_on_startup,
            a.font_opt,
            a.font_opt_bold,
            a.icons.app_icon_small,
        )
    });

    let hinst = get_hinstance();
    let cls = to_wide("VelocityUpdaterWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(updater_proc),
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

        let w = 516;
        let h = 362;
        let (x, y) = center_rect(w, h);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Check for Updates").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(0, "STATIC", "Velocity Auto-Updater", WS_CHILD | WS_VISIBLE, 16, 14, 470, 20, hwnd, 0, font_bold);
        let cur_line = format!("Current build: v{BUILD_VERSION} ({BUILD_SHA}, {BUILD_DATE})");
        create_child(0, "STATIC", &cur_line, WS_CHILD | WS_VISIBLE, 16, 36, 470, 18, hwnd, 0, font);

        let status_lbl = create_child(
            0,
            "STATIC",
            "Checking GitHub Releases for updates...",
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            16,
            62,
            470,
            34,
            hwnd,
            0,
            font,
        );
        let details_lbl = create_child(
            0,
            "STATIC",
            "",
            WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
            16,
            98,
            470,
            18,
            hwnd,
            0,
            font,
        );
        let pbar = create_child(
            0,
            "msctls_progress32",
            "",
            WS_CHILD | WS_VISIBLE,
            16,
            122,
            468,
            18,
            hwnd,
            0,
            font,
        );
        SendMessageW(pbar, PBM_SETRANGE32, 0, 1000);
        SendMessageW(pbar, PBM_SETPOS, 0, 0);

        create_child(0, "BUTTON", "GitHub Release Access", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 16, 152, 468, 118, hwnd, 0, font);
        create_child(0, "STATIC", "Repository:", WS_CHILD | WS_VISIBLE, 30, 178, 130, 18, hwnd, 0, font);
        let repo_edit = create_child(
            0,
            "EDIT",
            &repo,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            194,
            175,
            274,
            23,
            hwnd,
            0,
            font,
        );
        create_child(0, "STATIC", "GitHub Token (private repo):", WS_CHILD | WS_VISIBLE, 30, 210, 160, 18, hwnd, 0, font);
        let token_edit = create_child(
            0,
            "EDIT",
            &token,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            194,
            207,
            274,
            23,
            hwnd,
            0,
            font,
        );
        let auto_chk = create_child(
            0,
            "BUTTON",
            "Check for updates automatically on startup",
            WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
            30,
            238,
            420,
            20,
            hwnd,
            0,
            font,
        );
        SendMessageW(auto_chk, BM_SETCHECK, if auto_chk_val { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        let check_btn = create_child(0, "BUTTON", "Check Now", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 16, 286, 98, 26, hwnd, IDC_UPD_CHECK, font);
        let install_btn = create_child(0, "BUTTON", "Update && Restart", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 122, 286, 128, 26, hwnd, IDC_UPD_INSTALL, font);
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(check_btn, 0);
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(install_btn, 0);
        create_child(0, "BUTTON", "Open Releases", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 290, 286, 108, 26, hwnd, IDC_UPD_OPEN_WEB, font);
        create_child(0, "BUTTON", "Close", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 406, 286, 78, 26, hwnd, IDC_UPD_CLOSE, font);

        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.updater_win = Some(UpdaterWinState {
                    hwnd,
                    status_lbl,
                    details_lbl,
                    pbar,
                    repo_edit,
                    token_edit,
                    auto_chk,
                    check_btn,
                    install_btn,
                    latest: None,
                    busy: true,
                });
                a.spawn_update_check(false);
            }
        });
        bring_window_to_front(hwnd);
    }
}

unsafe extern "system" fn updater_proc(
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
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                IDC_UPD_CHECK => {
                    let handles = APP.with(|c| {
                        let opt = c.borrow();
                        let uw = opt.as_ref()?.updater_win.as_ref()?;
                        Some((uw.status_lbl, uw.details_lbl, uw.pbar, uw.repo_edit, uw.token_edit, uw.auto_chk, uw.check_btn, uw.install_btn))
                    });
                    if let Some((sl, dl, pb, re, te, ac, cb, ib)) = handles {
                        let repo = get_window_text(re).trim().to_string();
                        let tok = get_window_text(te).trim().to_string();
                        let auto_chk = SendMessageW(ac, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                        set_window_text(sl, "Checking GitHub Releases for updates...");
                        set_window_text(dl, "");
                        SendMessageW(pb, PBM_SETPOS, 0, 0);
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(cb, 0);
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(ib, 0);
                        APP.with(|c| {
                            if let Some(a) = c.borrow_mut().as_mut() {
                                if !repo.is_empty() {
                                    a.settings.updater.repo = repo;
                                }
                                a.settings.updater.github_token = tok;
                                a.settings.updater.auto_check_on_startup = auto_chk;
                                a.sync_settings();
                                if let Some(uw) = a.updater_win.as_mut() {
                                    uw.busy = true;
                                }
                                a.spawn_update_check(false);
                            }
                        });
                    }
                }
                IDC_UPD_INSTALL => {
                    let handles = APP.with(|c| {
                        let opt = c.borrow();
                        let uw = opt.as_ref()?.updater_win.as_ref()?;
                        let info = uw.latest.clone()?;
                        Some((info, uw.status_lbl, uw.repo_edit, uw.token_edit, uw.auto_chk, uw.check_btn, uw.install_btn))
                    });
                    if let Some((info, sl, re, te, ac, cb, ib)) = handles {
                        let repo = get_window_text(re).trim().to_string();
                        let tok = get_window_text(te).trim().to_string();
                        let auto_chk = SendMessageW(ac, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                        set_window_text(sl, "Starting update download...");
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(cb, 0);
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(ib, 0);
                        APP.with(|c| {
                            if let Some(a) = c.borrow_mut().as_mut() {
                                if !repo.is_empty() {
                                    a.settings.updater.repo = repo;
                                }
                                a.settings.updater.github_token = tok;
                                a.settings.updater.auto_check_on_startup = auto_chk;
                                a.sync_settings();
                                if let Some(uw) = a.updater_win.as_mut() {
                                    uw.busy = true;
                                }
                                a.spawn_update_download(info);
                            }
                        });
                    }
                }
                IDC_UPD_OPEN_WEB => {
                    let repo = APP.with(|c| {
                        c.borrow()
                            .as_ref()
                            .map(|a| a.settings.updater.repo.clone())
                            .unwrap_or_else(|| "Debjoymon/Velocity".to_string())
                    });
                    let _ = open::that(format!("https://github.com/{repo}/releases"));
                }
                IDC_UPD_CLOSE => {
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            let handles = APP.with(|c| {
                let opt = c.borrow();
                let uw = opt.as_ref()?.updater_win.as_ref()?;
                Some((uw.repo_edit, uw.token_edit, uw.auto_chk))
            });
            if let Some((re, te, ac)) = handles {
                let repo = get_window_text(re).trim().to_string();
                let tok = get_window_text(te).trim().to_string();
                let auto_chk = SendMessageW(ac, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                APP.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        if !repo.is_empty() {
                            a.settings.updater.repo = repo;
                        }
                        a.settings.updater.github_token = tok;
                        a.settings.updater.auto_check_on_startup = auto_chk;
                        a.updater_win = None;
                        a.sync_settings();
                    }
                });
            } else {
                APP.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        a.updater_win = None;
                    }
                });
            }
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
