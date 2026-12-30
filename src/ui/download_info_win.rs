use crate::engine::ProbeResult;
use crate::model::{detect_category, format_size};
use crate::ui::main_win::refresh_main_list;
use crate::ui::progress_win::open_progress_window;
use crate::ui::raster::file_icon_kind_for;
use crate::ui::state::{DownloadInfoState, APP, BG_BRUSH};
use crate::ui::win32_util::{
    bring_window_to_front, center_rect, create_child, get_hinstance, get_window_text, rgb,
    sanitize_filename_basename, set_window_text, to_wide,
};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, SetBkColor, SetTextColor, HDC};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, IsWindow, LoadCursorW, RegisterClassExW, SendMessageW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX,
    BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT,
    CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST, ES_AUTOHSCROLL, ES_MULTILINE, ES_READONLY,
    GWLP_USERDATA, ICON_SMALL, IDC_ARROW, MSG, STM_SETICON, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE,
    SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC, WM_SETICON, WNDCLASSEXW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};

const BST_UNCHECKED: u32 = 0;
const BST_CHECKED: u32 = 1;
const SS_CENTER: u32 = 0x01;
const SS_RIGHT: u32 = 0x02;
const SS_ICON: u32 = 0x03;

const IDC_DI_CAT: usize = 4001;
const IDC_DI_ADD_CAT: usize = 4008;
const IDC_DI_BROWSE: usize = 4002;
const IDC_DI_REM_CHK: usize = 4003;
const IDC_DI_PREVIEW: usize = 4004;
const IDC_DI_LATER: usize = 4005;
const IDC_DI_START: usize = 4006;
const IDC_DI_CANCEL: usize = 4007;
const IDC_DI_SAVE_EDIT: usize = 4009;
const IDC_DI_REM_DIR: usize = 4010;
const EN_CHANGE: usize = 0x0300;

thread_local! {
    static DI_SYNCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn set_edit_text_silently(hwnd: HWND, text: &str) {
    DI_SYNCING.with(|f| f.set(true));
    set_window_text(hwnd, text);
    DI_SYNCING.with(|f| f.set(false));
}

pub fn extract_parent_dir(save_path: &str) -> Option<String> {
    let trimmed = save_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    let parent = p.parent()?;
    let s = parent.to_string_lossy().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn sync_save_path_with_dir(current_save: &str, fallback_name: &str, new_dir: &str) -> String {
    let dir = new_dir.trim();
    let fname = PathBuf::from(current_save.trim())
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_string());
    if dir.is_empty() {
        fname
    } else {
        PathBuf::from(dir).join(fname).to_string_lossy().to_string()
    }
}

pub fn resolve_edited_url_metadata(
    orig_url: &str,
    edited_url: &str,
    final_url: Option<String>,
    content_length: Option<u64>,
    resume_capable: bool,
) -> (Option<String>, Option<u64>, bool) {
    if edited_url.trim() == orig_url.trim() {
        (final_url, content_length, resume_capable)
    } else {
        (None, None, false)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn open_download_info_window(
    owner: HWND,
    url: String,
    suggested_name: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
    auth_user: Option<String>,
    auth_pass: Option<String>,
    yt_watch_url: Option<String>,
    yt_height: Option<u32>,
    yt_audio_only: bool,
    yt_itag: Option<u32>,
    suggested_size: Option<u64>,
) {
    // Close any previous info dialog cleanly
    APP.with(|c| {
        if let Some(prev) = c.borrow_mut().as_mut().unwrap().download_info.take() {
            unsafe { DestroyWindow(prev.hwnd) };
        }
    });

    let hinst = get_hinstance();
    let cls = to_wide("VelocityDownloadInfoWnd");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(download_info_proc),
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

        let is_yt = yt_watch_url.is_some();
        let platform =
            crate::engine::detect_media_platform(yt_watch_url.as_deref().unwrap_or(&url));
        let (font, icon_sm, file_name, category, cats, dir, save_as, rem_checked, ficon48) =
            APP.with(|c| {
                let opt = c.borrow();
                let a = opt.as_ref().unwrap();
                let fname = suggested_name
                    .as_deref()
                    .and_then(sanitize_filename_basename)
                    .unwrap_or_else(|| crate::engine::extract_filename(None, &url));
                let cat = if is_yt {
                    if yt_audio_only {
                        "Music".to_string()
                    } else {
                        "Video".to_string()
                    }
                } else {
                    detect_category(&fname, &a.settings)
                };
                let d = a.settings.dir_for_category(&cat);
                let sa = d.join(&fname).to_string_lossy().to_string();
                let rem = *a.settings.save_to.remember_category_paths.get(&cat).unwrap_or(&true);
                let ic = a.icons.file_48(file_icon_kind_for(&fname));
                (
                    a.font_ui,
                    a.icons.app_icon_small,
                    fname,
                    cat,
                    a.settings.all_categories(),
                    d.to_string_lossy().to_string(),
                    sa,
                    rem,
                    ic,
                )
            });

        let (wx, wy) = center_rect(680, 336);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Download File Info").as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            wx,
            wy,
            680,
            336,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        let _ = owner;
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        // URL
        create_child(0, "STATIC", "URL", WS_CHILD | WS_VISIBLE | SS_RIGHT as u32, 12, 20, 82, 20, hwnd, 0, font);
        let url_edit = create_child(0, "EDIT", &url, WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32, 104, 16, 416, 26, hwnd, 0, font);

        // Category + [+] button
        create_child(0, "STATIC", "Category", WS_CHILD | WS_VISIBLE | SS_RIGHT as u32, 12, 54, 82, 20, hwnd, 0, font);
        let cat_combo = create_child(0, "COMBOBOX", "", WS_CHILD | WS_VISIBLE | CBS_DROPDOWNLIST as u32, 104, 50, 250, 220, hwnd, IDC_DI_CAT, font);
        let mut sel_idx = 0usize;
        for (i, c_name) in cats.iter().enumerate() {
            SendMessageW(cat_combo, CB_ADDSTRING, 0, to_wide(c_name).as_ptr() as isize);
            if *c_name == category {
                sel_idx = i;
            }
        }
        SendMessageW(cat_combo, CB_SETCURSEL, sel_idx, 0);
        create_child(0, "BUTTON", "+", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 362, 49, 32, 27, hwnd, IDC_DI_ADD_CAT, font);

        // Save As
        create_child(0, "STATIC", "Save As", WS_CHILD | WS_VISIBLE | SS_RIGHT as u32, 12, 88, 82, 20, hwnd, 0, font);
        let save_edit = create_child(0, "EDIT", &save_as, WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32, 104, 84, 376, 26, hwnd, IDC_DI_SAVE_EDIT, font);
        create_child(0, "BUTTON", "...", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 486, 83, 34, 28, hwnd, IDC_DI_BROWSE, font);

        // Remember path group box + overlapping checkbox
        let rem_group = create_child(0, "BUTTON", "", WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32, 104, 122, 416, 62, hwnd, 0, font);
        let rem_title = format!("Remember this path for \"{category}\" category");
        let rem_check = create_child(0, "BUTTON", &rem_title, WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32, 114, 118, 344, 20, hwnd, IDC_DI_REM_CHK, font);
        SendMessageW(rem_check, BM_SETCHECK, if rem_checked { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let rem_dir_edit = create_child(0, "EDIT", &dir, WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32, 114, 146, 394, 26, hwnd, IDC_DI_REM_DIR, font);
        EnableWindow(rem_dir_edit, if rem_checked { 1 } else { 0 });

        // Description
        create_child(0, "STATIC", "Description", WS_CHILD | WS_VISIBLE | SS_RIGHT as u32, 12, 206, 82, 20, hwnd, 0, font);
        let desc_edit = create_child(0, "EDIT", "", WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32, 104, 202, 416, 26, hwnd, 0, font);

        // Right column: 48x48 icon + file size + Preview button
        let icon_ctrl = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ICON as u32, 566, 38, 48, 48, hwnd, 0, font);
        SendMessageW(icon_ctrl, STM_SETICON, ficon48 as usize, 0);
        let init_size_txt = if let Some(sz) = suggested_size.filter(|&s| s > 0) {
            format_size(sz)
        } else if is_yt {
            if yt_audio_only {
                format!("{platform} Audio")
            } else {
                format!("{platform} Video")
            }
        } else {
            "Fetching...".to_string()
        };
        let size_label = create_child(0, "STATIC", &init_size_txt, WS_CHILD | WS_VISIBLE | SS_CENTER as u32, 532, 96, 116, 22, hwnd, 0, font);
        create_child(0, "BUTTON", "Preview", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 538, 128, 104, 30, hwnd, IDC_DI_PREVIEW, font);

        // Bottom buttons
        create_child(0, "BUTTON", "Download Later", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 104, 248, 134, 32, hwnd, IDC_DI_LATER, font);
        create_child(0, "BUTTON", "Start Download", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 250, 248, 138, 32, hwnd, IDC_DI_START, font);
        create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 400, 248, 120, 32, hwnd, IDC_DI_CANCEL, font);

        // Expandable preview headers box (initially hidden)
        let preview_box = create_child(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_BORDER | WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32,
            16,
            294,
            632,
            124,
            hwnd,
            0,
            font,
        );

        if is_yt {
            let res_txt = if yt_audio_only {
                "Audio Only (M4A/WebM)".to_string()
            } else if let Some(h) = yt_height {
                format!("{h}p MP4")
            } else {
                "Auto Best Quality".to_string()
            };
            let ptxt = format!(
                "Source: {platform}\r\nResolution: {res_txt}\r\nURL: {}\r\nNote: Uses built-in yt-dlp + FFmpeg engine for HD audio/video merge.",
                yt_watch_url.as_deref().unwrap_or(&url)
            );
            set_window_text(preview_box, &ptxt);
        }

        let url_c = url.clone();
        APP.with(|c| {
            let mut opt = c.borrow_mut();
            let a = opt.as_mut().unwrap();
            if !is_yt {
                a.spawn_probe(url_c, referer.clone(), user_agent.clone(), cookies.clone(), auth_user.clone(), auth_pass.clone());
            }
            a.download_info = Some(DownloadInfoState {
                hwnd,
                url_edit,
                cat_combo,
                save_edit,
                rem_check,
                rem_group,
                rem_dir_edit,
                desc_edit,
                icon_ctrl,
                size_label,
                preview_box,
                url,
                final_url: None,
                file_name,
                category,
                content_length: suggested_size.filter(|&s| s > 0),
                resume_capable: !is_yt,
                headers_preview: Vec::new(),
                probing: !is_yt,
                probe_error: None,
                show_preview: false,
                referer,
                user_agent,
                cookies,
                auth_user,
                auth_pass,
                yt_watch_url,
                yt_height,
                yt_audio_only,
                yt_itag,
                user_edited_path: false,
                user_edited_cat: false,
            });
        });

        ShowWindow(hwnd, SW_SHOW);
        bring_window_to_front(hwnd);
    }
}

pub fn update_download_info_probe(url: &str, res: Result<ProbeResult, String>) {
    enum ProbeUiUpdate {
        Ok {
            size_label: HWND,
            size_text: String,
            preview_box: HWND,
            preview_text: String,
            icon_ctrl: HWND,
            icon_handle: Option<windows_sys::Win32::UI::WindowsAndMessaging::HICON>,
            cat_combo: HWND,
            cat_sel: Option<usize>,
            rem_check: HWND,
            rem_check_text: Option<String>,
            rem_dir_edit: HWND,
            new_rem_dir: Option<String>,
            save_edit: HWND,
            new_save_path: Option<String>,
        },
        Err {
            size_label: HWND,
            preview_box: HWND,
            preview_text: String,
        },
    }

    let ui_upd = APP.with(|c| {
        let mut opt = c.borrow_mut();
        let a = opt.as_mut()?;
        let di = a.download_info.as_mut()?;
        if di.url != url {
            return None;
        }
        di.probing = false;
        match res {
            Ok(probe) => {
                di.probe_error = None;
                di.final_url = Some(probe.final_url);
                di.content_length = probe.content_length;
                di.resume_capable = probe.resume_capable;
                di.headers_preview = probe.headers_preview;
                let size_text = probe
                    .content_length
                    .map(format_size)
                    .unwrap_or_else(|| "Unknown".to_string());

                let mut icon_handle = None;
                let mut cat_sel = None;
                let mut rem_check_text = None;
                let mut new_rem_dir = None;
                let mut new_save_path = None;

                if !probe.file_name.is_empty() {
                    di.file_name = probe.file_name.clone();
                    icon_handle = Some(a.icons.file_48(file_icon_kind_for(&di.file_name)));

                    if !di.user_edited_cat {
                        let cat = detect_category(&di.file_name, &a.settings);
                        di.category = cat.clone();
                        rem_check_text = Some(format!("Remember this path for \"{cat}\" category"));
                        let cats = a.settings.all_categories();
                        cat_sel = cats.iter().position(|x| x == &cat);
                    }

                    // Preserve the user's chosen directory (e.g. D:\) if edited while probing!
                    if !di.user_edited_path {
                        let dir = a.settings.dir_for_category(&di.category);
                        new_rem_dir = Some(dir.to_string_lossy().to_string());
                        new_save_path = Some(dir.join(&di.file_name).to_string_lossy().to_string());
                    }
                }

                let mut ptxt = format!(
                    "Resume capability: {}\r\n",
                    if di.resume_capable { "Yes" } else { "No" }
                );
                for (k, v) in &di.headers_preview {
                    ptxt.push_str(&format!("{k}: {v}\r\n"));
                }

                Some(ProbeUiUpdate::Ok {
                    size_label: di.size_label,
                    size_text,
                    preview_box: di.preview_box,
                    preview_text: ptxt,
                    icon_ctrl: di.icon_ctrl,
                    icon_handle,
                    cat_combo: di.cat_combo,
                    cat_sel,
                    rem_check: di.rem_check,
                    rem_check_text,
                    rem_dir_edit: di.rem_dir_edit,
                    new_rem_dir,
                    save_edit: di.save_edit,
                    new_save_path,
                })
            }
            Err(err) => {
                di.probe_error = Some(err.clone());
                Some(ProbeUiUpdate::Err {
                    size_label: di.size_label,
                    preview_box: di.preview_box,
                    preview_text: format!("Note: {err}"),
                })
            }
        }
    });

    unsafe {
        match ui_upd {
            Some(ProbeUiUpdate::Ok {
                size_label,
                size_text,
                preview_box,
                preview_text,
                icon_ctrl,
                icon_handle,
                cat_combo,
                cat_sel,
                rem_check,
                rem_check_text,
                rem_dir_edit,
                new_rem_dir,
                save_edit,
                new_save_path,
            }) => {
                set_window_text(size_label, &size_text);
                if let Some(d) = new_rem_dir {
                    set_edit_text_silently(rem_dir_edit, &d);
                }
                if let Some(s) = new_save_path {
                    set_edit_text_silently(save_edit, &s);
                }
                if let Some(t) = rem_check_text {
                    set_window_text(rem_check, &t);
                }
                if let Some(idx) = cat_sel {
                    SendMessageW(cat_combo, CB_SETCURSEL, idx, 0);
                }
                if let Some(ic) = icon_handle {
                    SendMessageW(icon_ctrl, STM_SETICON, ic as usize, 0);
                }
                set_window_text(preview_box, &preview_text);
            }
            Some(ProbeUiUpdate::Err {
                size_label,
                preview_box,
                preview_text,
            }) => {
                set_window_text(size_label, "Unknown");
                set_window_text(preview_box, &preview_text);
            }
            None => {}
        }
    }
}

unsafe extern "system" fn download_info_proc(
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
            let code = (wparam >> 16) & 0xFFFF;
            if id == IDC_DI_SAVE_EDIT && code == EN_CHANGE {
                if DI_SYNCING.with(|f| f.get()) {
                    return 0;
                }
                let save_hwnd = lparam as HWND;
                let txt = get_window_text(save_hwnd);
                let rem_opt = APP.with(|c| {
                    let mut opt = c.borrow_mut();
                    let a = opt.as_mut()?;
                    let di = a.download_info.as_mut()?;
                    di.user_edited_path = true;
                    if let Some(n) = PathBuf::from(txt.trim())
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .filter(|s| !s.is_empty())
                    {
                        di.file_name = n;
                    }
                    Some(di.rem_dir_edit)
                });
                if let (Some(rem_hwnd), Some(parent)) = (rem_opt, extract_parent_dir(&txt)) {
                    set_edit_text_silently(rem_hwnd, &parent);
                }
            } else if id == IDC_DI_REM_DIR && code == EN_CHANGE {
                if DI_SYNCING.with(|f| f.get()) {
                    return 0;
                }
                let rem_hwnd = lparam as HWND;
                let dir_txt = get_window_text(rem_hwnd);
                if !dir_txt.trim().is_empty() {
                    let target = APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut()?;
                        let di = a.download_info.as_mut()?;
                        di.user_edited_path = true;
                        Some((di.save_edit, di.file_name.clone()))
                    });
                    if let Some((save_hwnd, fallback_name)) = target {
                        let cur_save = get_window_text(save_hwnd);
                        let updated = sync_save_path_with_dir(&cur_save, &fallback_name, &dir_txt);
                        set_edit_text_silently(save_hwnd, &updated);
                    }
                }
            } else if id == IDC_DI_CAT && code == CBN_SELCHANGE as usize {
                let upd = APP.with(|c| {
                    let mut opt = c.borrow_mut();
                    let a = opt.as_mut()?;
                    let di = a.download_info.as_mut()?;
                    let idx = SendMessageW(di.cat_combo, CB_GETCURSEL, 0, 0) as usize;
                    let cats = a.settings.all_categories();
                    let cat = cats.get(idx)?;
                    di.user_edited_cat = true;
                    di.category = cat.clone();
                    let dir = a.settings.dir_for_category(cat);
                    let dir_str = dir.to_string_lossy().to_string();
                    let save_str = sync_save_path_with_dir(
                        &get_window_text(di.save_edit),
                        &di.file_name,
                        &dir_str,
                    );
                    Some((
                        di.rem_dir_edit,
                        dir_str,
                        di.save_edit,
                        save_str,
                        di.rem_check,
                        format!("Remember this path for \"{cat}\" category"),
                    ))
                });
                if let Some((rem_h, dir_s, save_h, save_s, chk_h, chk_s)) = upd {
                    set_edit_text_silently(rem_h, &dir_s);
                    set_edit_text_silently(save_h, &save_s);
                    set_window_text(chk_h, &chk_s);
                }
            } else if id == IDC_DI_ADD_CAT {
                if let Some(new_cat) = prompt_single_text(hwnd, "New Category", "Enter category name:", "") {
                    let trimmed = new_cat.trim().to_string();
                    if !trimmed.is_empty() {
                        APP.with(|c| {
                            let mut opt = c.borrow_mut();
                            let a = opt.as_mut().unwrap();
                            if !a.settings.all_categories().iter().any(|x| x.eq_ignore_ascii_case(&trimmed)) {
                                a.settings.custom_categories.push(trimmed.clone());
                                a.sync_settings();
                            }
                            if let Some(di) = a.download_info.as_mut() {
                                di.user_edited_cat = true;
                                di.category = trimmed.clone();
                                SendMessageW(di.cat_combo, CB_RESETCONTENT, 0, 0);
                                let cats = a.settings.all_categories();
                                let mut idx = 0usize;
                                for (i, cn) in cats.iter().enumerate() {
                                    SendMessageW(di.cat_combo, CB_ADDSTRING, 0, to_wide(cn).as_ptr() as isize);
                                    if cn == &trimmed { idx = i; }
                                }
                                SendMessageW(di.cat_combo, CB_SETCURSEL, idx, 0);
                                set_window_text(di.rem_check, &format!("Remember this path for \"{trimmed}\" category"));
                            }
                        });
                    }
                }
            } else if id == IDC_DI_REM_CHK {
                APP.with(|c| {
                    if let Some(di) = c.borrow().as_ref().and_then(|a| a.download_info.as_ref()) {
                        let chk = SendMessageW(di.rem_check, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                        EnableWindow(di.rem_dir_edit, if chk { 1 } else { 0 });
                    }
                });
            } else if id == IDC_DI_BROWSE {
                let (cur_path, fname) = APP.with(|c| {
                    let opt = c.borrow();
                    let di = opt.as_ref().unwrap().download_info.as_ref().unwrap();
                    (PathBuf::from(get_window_text(di.save_edit)), di.file_name.clone())
                });
                let mut picker = rfd::FileDialog::new();
                if let Some(parent) = cur_path.parent() {
                    picker = picker.set_directory(parent);
                }
                picker = picker.set_file_name(&fname);
                if let Some(path) = picker.save_file() {
                    let handles = APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let di = opt.as_mut()?.download_info.as_mut()?;
                        di.user_edited_path = true;
                        if let Some(n) = path.file_name() {
                            di.file_name = n.to_string_lossy().to_string();
                        }
                        Some((di.save_edit, di.rem_dir_edit))
                    });
                    if let Some((save_hwnd, rem_hwnd)) = handles {
                        set_edit_text_silently(save_hwnd, &path.to_string_lossy());
                        if let Some(p) = path.parent() {
                            set_edit_text_silently(rem_hwnd, &p.to_string_lossy());
                        }
                    }
                }
            } else if id == IDC_DI_PREVIEW {
                APP.with(|c| {
                    if let Some(di) = c.borrow_mut().as_mut().unwrap().download_info.as_mut() {
                        di.show_preview = !di.show_preview;
                        let new_h = if di.show_preview { 468 } else { 336 };
                        ShowWindow(di.preview_box, if di.show_preview { SW_SHOW } else { SW_HIDE });
                        SetWindowPos(hwnd, null_mut(), 0, 0, 680, new_h, SWP_NOMOVE | SWP_NOZORDER);
                    }
                });
            } else if id == IDC_DI_START || id == IDC_DI_LATER {
                let start_now = id == IDC_DI_START;
                let created_id = APP.with(|c| {
                    let mut opt = c.borrow_mut();
                    let a = opt.as_mut().unwrap();
                    let di = a.download_info.take()?;
                    let rem = SendMessageW(di.rem_check, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    let rem_dir = get_window_text(di.rem_dir_edit);
                    if rem && !rem_dir.trim().is_empty() {
                        a.settings
                            .save_to
                            .category_dirs
                            .insert(di.category.clone(), PathBuf::from(rem_dir.trim()));
                        a.settings
                            .save_to
                            .remember_category_paths
                            .insert(di.category.clone(), true);
                        a.sync_settings();
                    }
                    let url = get_window_text(di.url_edit);
                    let (final_url, content_length, resume_capable) = resolve_edited_url_metadata(
                        &di.url,
                        &url,
                        di.final_url,
                        di.content_length,
                        di.resume_capable,
                    );
                    let save_path = PathBuf::from(get_window_text(di.save_edit));
                    let fname = save_path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(di.file_name);
                    let desc = get_window_text(di.desc_edit);
                    let item = a.create_download_item(
                        url,
                        final_url,
                        fname,
                        save_path,
                        di.category,
                        desc,
                        content_length,
                        resume_capable,
                        di.referer,
                        di.user_agent,
                        di.cookies,
                        di.auth_user,
                        di.auth_pass,
                        di.yt_watch_url,
                        di.yt_height,
                        di.yt_audio_only,
                        di.yt_itag,
                        start_now,
                    );
                    Some(item.id)
                });
                DestroyWindow(hwnd);
                refresh_main_list();
                if start_now {
                    if let Some(new_id) = created_id {
                        open_progress_window(new_id);
                    }
                }
            } else if id == IDC_DI_CANCEL {
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.download_info = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct PromptState {
    edit: HWND,
    done: bool,
    result: Option<String>,
}

const IDC_PR_OK: usize = 9101;
const IDC_PR_CANCEL: usize = 9102;

pub fn prompt_single_text(owner: HWND, title: &str, label: &str, initial: &str) -> Option<String> {
    let hinst = get_hinstance();
    let cls = to_wide("VelocityPromptDlg");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(prompt_proc),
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
            (a.font_ui, a.icons.app_icon_small)
        });

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide(title).as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            340,
            260,
            340,
            142,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        create_child(0, "STATIC", label, WS_CHILD | WS_VISIBLE, 14, 14, 298, 18, hwnd, 0, font);
        let edit = create_child(
            0,
            "EDIT",
            initial,
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            14,
            36,
            296,
            22,
            hwnd,
            0,
            font,
        );
        create_child(0, "BUTTON", "OK", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 148, 68, 76, 25, hwnd, IDC_PR_OK, font);
        create_child(0, "BUTTON", "Cancel", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 234, 68, 76, 25, hwnd, IDC_PR_CANCEL, font);

        let mut state = PromptState {
            edit,
            done: false,
            result: None,
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut PromptState as isize);
        EnableWindow(owner, 0);
        ShowWindow(hwnd, SW_SHOW);
        bring_window_to_front(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while !state.done && IsWindow(hwnd) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        EnableWindow(owner, 1);
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        state.result
    }
}

unsafe extern "system" fn prompt_proc(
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
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                match wparam & 0xFFFF {
                    IDC_PR_OK => {
                        st.result = Some(get_window_text(st.edit));
                        st.done = true;
                    }
                    IDC_PR_CANCEL => {
                        st.result = None;
                        st.done = true;
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CLOSE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptState;
            if !ptr.is_null() {
                (*ptr).done = true;
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_parent_dir_and_sync_save_path() {
        assert_eq!(
            extract_parent_dir(r"D:\Games\HELLDIVERS.zip").as_deref(),
            Some(r"D:\Games")
        );
        assert_eq!(
            extract_parent_dir(r"D:\HELLDIVERS.zip").as_deref(),
            Some(r"D:\")
        );
        assert_eq!(
            sync_save_path_with_dir(r"G:\HELLDIVERS.zip", "fallback.zip", r"D:\"),
            r"D:\HELLDIVERS.zip"
        );
        assert_eq!(
            sync_save_path_with_dir("", "BigTest.zip", r"D:\Downloads"),
            r"D:\Downloads\BigTest.zip"
        );
    }

    #[test]
    fn test_resolve_edited_url_metadata() {
        let same = resolve_edited_url_metadata(
            "https://a.example/file.zip",
            "  https://a.example/file.zip  ",
            Some("https://cdn.example/file.zip".to_string()),
            Some(12345),
            true,
        );
        assert_eq!(same.0.as_deref(), Some("https://cdn.example/file.zip"));
        assert_eq!(same.1, Some(12345));
        assert!(same.2);

        let edited = resolve_edited_url_metadata(
            "https://a.example/file.zip",
            "https://b.example/new.zip",
            Some("https://cdn.example/file.zip".to_string()),
            Some(12345),
            true,
        );
        assert_eq!(edited, (None, None, false));
    }
}
