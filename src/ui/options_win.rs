use crate::model::{DuplicateAction, ServerException, SiteLogin};
use crate::ui::state::{OptionsWinState, APP};
use crate::ui::win32_util::{
    create_child, get_hinstance, get_window_text, lv_add_col, lv_insert_row, lv_set_subitem, rgb,
    set_window_text, to_wide,
};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, SetBkColor, SetTextColor, HDC};
use windows_sys::Win32::UI::Controls::{
    LVM_DELETEALLITEMS, LVM_GETNEXTITEM, LVM_SETEXTENDEDLISTVIEWSTYLE, LVNI_SELECTED,
    LVS_EX_CHECKBOXES, LVS_EX_FULLROWSELECT, LVS_EX_GRIDLINES, LVS_NOCOLUMNHEADER, LVS_REPORT,
    LVS_SINGLESEL, NMHDR, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCM_SETCURSEL,
    TCN_SELCHANGE, TCS_MULTILINE, WC_LISTVIEWW, WC_TABCONTROLW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, MessageBoxW,
    RegisterClassExW, SendMessageW, ShowWindow, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX,
    BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST, ES_AUTOHSCROLL,
    ES_MULTILINE, ES_PASSWORD, ICON_SMALL, IDC_ARROW, MB_ICONINFORMATION, MB_OK,
    STM_SETICON, SW_HIDE, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC,
    WM_NOTIFY, WM_SETICON, WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_SYSMENU, WS_VISIBLE,
    WS_VSCROLL,
};

const BST_UNCHECKED: u32 = 0;
const BST_CHECKED: u32 = 1;
const SS_RIGHT: u32 = 0x02;
const SS_ICON: u32 = 0x03;
const SS_ETCHEDHORZ: u32 = 0x10;

const IDC_OP_TAB: usize = 6001;
const IDC_OP_OK: usize = 6002;
const IDC_OP_HELP: usize = 6003;
const IDC_OP_RESTART: usize = 6010;
const IDC_OP_KEYS: usize = 6011;
const IDC_OP_EDIT_MENU: usize = 6012;
const IDC_OP_ADD_BROWSER: usize = 6013;
const IDC_OP_EX_NEW: usize = 6020;
const IDC_OP_EX_DEL: usize = 6021;
const IDC_OP_EX_EDIT: usize = 6023;
const IDC_OP_LIM_CHK: usize = 6022;
const IDC_OP_SAV_CAT: usize = 6030;
const IDC_OP_SAV_BROWSE: usize = 6031;
const IDC_OP_TMP_BROWSE: usize = 6032;
const IDC_OP_LOG_ADD: usize = 6040;
const IDC_OP_LOG_DEL: usize = 6041;

const TAB_TITLES: [&str; 9] = [
    "Proxy / Socks",
    "Sites Logins",
    "Dial Up / VPN",
    "Sounds",
    "General",
    "File types",
    "Save to",
    "Downloads",
    "Connection",
];

const HEADER_TITLES: [&str; 9] = [
    "Proxy / Socks",
    "Sites Logins",
    "Dial Up / VPN",
    "Sounds",
    "Browser/System Integration",
    "File Types",
    "Save To Folders",
    "Downloads Behavior",
    "Connections and Limits",
];

unsafe fn cstr_to_string(ptr: *const u16) -> String {
    let mut len = 0;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

pub fn open_options_window(owner: HWND) {
    let existing = APP.with(|c| {
        c.borrow()
            .as_ref()
            .and_then(|a| a.options_win.as_ref().map(|o| o.hwnd))
    });
    if let Some(h) = existing {
        unsafe { ShowWindow(h, SW_SHOW) };
        return;
    }

    let hinst = get_hinstance();
    let cls = to_wide("VelocityOptionsWnd");
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(options_proc),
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

        let (font, font_bold, icon_sm, opt_hdr_icon, draft) = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref().unwrap();
            (
                a.font_ui,
                a.font_bold,
                a.icons.app_icon_small,
                a.icons.options_header,
                a.settings.clone(),
            )
        });

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Velocity Configuration").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            260,
            120,
            495,
            585,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        // Native multiline SysTabControl32 (Screenshots #2 & #3)
        let tab_cls = cstr_to_string(WC_TABCONTROLW);
        let tab_ctrl = create_child(
            0,
            &tab_cls,
            "",
            WS_CHILD | WS_VISIBLE | TCS_MULTILINE,
            10,
            10,
            458,
            492,
            hwnd,
            IDC_OP_TAB,
            font,
        );
        for (i, t) in TAB_TITLES.iter().enumerate() {
            let mut w = to_wide(t);
            let mut ti: TCITEMW = std::mem::zeroed();
            ti.mask = TCIF_TEXT;
            ti.pszText = w.as_mut_ptr();
            SendMessageW(tab_ctrl, TCM_INSERTITEMW, i, &ti as *const TCITEMW as isize);
        }
        // Start on General tab (index 4)
        SendMessageW(tab_ctrl, TCM_SETCURSEL, 4, 0);

        // Shared header inside tab area
        let header_icon = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ICON as u32, 26, 66, 32, 32, hwnd, 0, font);
        SendMessageW(header_icon, STM_SETICON, opt_hdr_icon as usize, 0);
        let header_title = create_child(0, "STATIC", "Browser/System Integration", WS_CHILD | WS_VISIBLE | SS_RIGHT as u32, 70, 70, 378, 22, hwnd, 0, font_bold);
        let header_line = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ETCHEDHORZ as u32, 70, 94, 378, 2, hwnd, 0, font);

        let mut panels: [Vec<HWND>; 9] = Default::default();
        let lv_cls = cstr_to_string(WC_LISTVIEWW);

        // --- TAB 0: Proxy / Socks ---
        let prx_enable = create_child(0, "BUTTON", "Use Proxy / SOCKS server", WS_CHILD | BS_AUTOCHECKBOX as u32, 28, 120, 240, 20, hwnd, 0, font);
        SendMessageW(prx_enable, BM_SETCHECK, if draft.proxy.enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let l1 = create_child(0, "STATIC", "Proxy URL:", WS_CHILD, 28, 156, 80, 18, hwnd, 0, font);
        let prx_url = create_child(0, "EDIT", &draft.proxy.proxy_url, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 114, 153, 326, 22, hwnd, 0, font);
        let l2 = create_child(0, "STATIC", "Username:", WS_CHILD, 28, 188, 80, 18, hwnd, 0, font);
        let prx_user = create_child(0, "EDIT", &draft.proxy.username, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 114, 185, 200, 22, hwnd, 0, font);
        let l3 = create_child(0, "STATIC", "Password:", WS_CHILD, 28, 220, 80, 18, hwnd, 0, font);
        let prx_pass = create_child(0, "EDIT", &draft.proxy.password, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32, 114, 217, 200, 22, hwnd, 0, font);
        panels[0] = vec![prx_enable, l1, prx_url, l2, prx_user, l3, prx_pass];

        // --- TAB 1: Sites Logins ---
        let log_lv = create_child(0, &lv_cls, "", WS_CHILD | WS_BORDER | LVS_REPORT | LVS_SINGLESEL, 28, 118, 418, 190, hwnd, 0, font);
        let ex_l = LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES;
        SendMessageW(log_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_l as usize, ex_l as isize);
        lv_add_col(log_lv, 0, "Site", 240);
        lv_add_col(log_lv, 1, "User", 160);
        for (i, lg) in draft.site_logins.iter().enumerate() {
            lv_insert_row(log_lv, i as i32, &lg.site, -1);
            lv_set_subitem(log_lv, i as i32, 1, &lg.username, -2);
        }
        let log_site = create_child(0, "EDIT", "", WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 28, 320, 150, 22, hwnd, 0, font);
        let log_user = create_child(0, "EDIT", "", WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 184, 320, 100, 22, hwnd, 0, font);
        let log_pass = create_child(0, "EDIT", "", WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32, 290, 320, 96, 22, hwnd, 0, font);
        let log_add = create_child(0, "BUTTON", "Add", WS_CHILD | BS_PUSHBUTTON as u32, 392, 319, 54, 24, hwnd, IDC_OP_LOG_ADD, font);
        let log_del = create_child(0, "BUTTON", "Delete Selected", WS_CHILD | BS_PUSHBUTTON as u32, 28, 352, 120, 24, hwnd, IDC_OP_LOG_DEL, font);
        panels[1] = vec![log_lv, log_site, log_user, log_pass, log_add, log_del];

        // --- TAB 2: Dial Up / VPN ---
        let du_lbl = create_child(
            0,
            "STATIC",
            "Velocity automatically uses your active Windows Ethernet, Wi-Fi, or VPN connection for all parallel download threads.",
            WS_CHILD,
            28,
            124,
            418,
            60,
            hwnd,
            0,
            font,
        );
        panels[2] = vec![du_lbl];

        // --- TAB 3: Sounds ---
        let snd_enable = create_child(0, "BUTTON", "Enable sound notifications", WS_CHILD | BS_AUTOCHECKBOX as u32, 28, 122, 240, 20, hwnd, 0, font);
        SendMessageW(snd_enable, BM_SETCHECK, if draft.sounds.enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let snd_comp = create_child(0, "BUTTON", "Download complete", WS_CHILD | BS_AUTOCHECKBOX as u32, 46, 152, 220, 20, hwnd, 0, font);
        SendMessageW(snd_comp, BM_SETCHECK, if draft.sounds.play_on_complete { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let snd_err = create_child(0, "BUTTON", "Download failed", WS_CHILD | BS_AUTOCHECKBOX as u32, 46, 178, 220, 20, hwnd, 0, font);
        SendMessageW(snd_err, BM_SETCHECK, if draft.sounds.play_on_error { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        panels[3] = vec![snd_enable, snd_comp, snd_err];

        // --- TAB 4: General (Screenshot #2!) ---
        let g_int = create_child(0, "STATIC", "Advanced browser integration is enabled", WS_CHILD, 130, 118, 232, 18, hwnd, 0, font);
        let g_rst = create_child(0, "BUTTON", "Restart", WS_CHILD | BS_PUSHBUTTON as u32, 366, 114, 82, 24, hwnd, IDC_OP_RESTART, font);
        let gen_startup = create_child(0, "BUTTON", "Launch Velocity on startup", WS_CHILD | BS_AUTOCHECKBOX as u32, 28, 148, 300, 20, hwnd, 0, font);
        SendMessageW(gen_startup, BM_SETCHECK, if draft.general.launch_on_startup { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let gen_clip = create_child(0, "BUTTON", "Automatically start downloading of URLs placed to clipboard", WS_CHILD | BS_AUTOCHECKBOX as u32, 28, 172, 410, 20, hwnd, 0, font);
        SendMessageW(gen_clip, BM_SETCHECK, if draft.general.auto_clipboard_download { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let g_grp = create_child(0, "BUTTON", "Capture downloads from the following browsers:", WS_CHILD | BS_GROUPBOX as u32, 26, 204, 422, 214, hwnd, 0, font);
        let gen_browsers_lv = create_child(
            0,
            &lv_cls,
            "",
            WS_CHILD | WS_BORDER | LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL,
            38,
            224,
            398,
            120,
            hwnd,
            0,
            font,
        );
        let ex_b = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT;
        SendMessageW(gen_browsers_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_b as usize, ex_b as isize);
        lv_add_col(gen_browsers_lv, 0, "Browser", 360);
        for (i, (name, chk)) in draft.general.captured_browsers.iter().enumerate() {
            lv_insert_row(gen_browsers_lv, i as i32, name, -1);
            if *chk {
                let state_bits = 2u32 << 12;
                let mut item: windows_sys::Win32::UI::Controls::LVITEMW = std::mem::zeroed();
                item.state = state_bits;
                item.stateMask = 0xF000;
                SendMessageW(gen_browsers_lv, windows_sys::Win32::UI::Controls::LVM_SETITEMSTATE, i, &item as *const _ as isize);
            }
        }
        let g_add_br = create_child(0, "BUTTON", "Add browser...", WS_CHILD | BS_PUSHBUTTON as u32, 330, 350, 106, 24, hwnd, IDC_OP_ADD_BROWSER, font);
        let g_sep = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 38, 380, 398, 2, hwnd, 0, font);
        let g_k_lbl = create_child(0, "STATIC", "Customize keys to prevent or force downloading with Velocity", WS_CHILD, 38, 390, 316, 18, hwnd, 0, font);
        let g_k_btn = create_child(0, "BUTTON", "Keys...", WS_CHILD | BS_PUSHBUTTON as u32, 358, 386, 78, 24, hwnd, IDC_OP_KEYS, font);
        let g_m_lbl = create_child(0, "STATIC", "Customize Velocity menu items in context menu of browsers", WS_CHILD, 32, 434, 330, 18, hwnd, 0, font);
        let g_m_btn = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 366, 430, 82, 24, hwnd, IDC_OP_EDIT_MENU, font);
        let g_p_lbl = create_child(0, "STATIC", "Customize Velocity Download panels in browsers", WS_CHILD, 32, 464, 330, 18, hwnd, 0, font);
        let g_p_btn = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 366, 460, 82, 24, hwnd, IDC_OP_EDIT_MENU, font);
        panels[4] = vec![
            g_int, g_rst, gen_startup, gen_clip, g_grp, gen_browsers_lv, g_add_br, g_sep,
            g_k_lbl, g_k_btn, g_m_lbl, g_m_btn, g_p_lbl, g_p_btn,
        ];

        // --- TAB 5: File types ---
        let ft_lbl = create_child(0, "STATIC", "Automatically start downloading the following file types:", WS_CHILD, 28, 120, 410, 18, hwnd, 0, font);
        let ft_edit = create_child(
            0,
            "EDIT",
            &draft.file_types.capture_extensions,
            WS_CHILD | WS_BORDER | WS_VSCROLL | ES_MULTILINE as u32,
            28,
            144,
            418,
            160,
            hwnd,
            0,
            font,
        );
        panels[5] = vec![ft_lbl, ft_edit];

        // --- TAB 6: Save to ---
        let sv_cl = create_child(0, "STATIC", "Category:", WS_CHILD, 28, 124, 68, 18, hwnd, 0, font);
        let sav_cat_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 100, 120, 180, 160, hwnd, IDC_OP_SAV_CAT, font);
        for (i, c_name) in draft.all_categories().iter().enumerate() {
            SendMessageW(sav_cat_combo, CB_ADDSTRING, 0, to_wide(c_name).as_ptr() as isize);
            if c_name == "Compressed" {
                SendMessageW(sav_cat_combo, CB_SETCURSEL, i, 0);
            }
        }
        let init_dir = draft.dir_for_category("Compressed").to_string_lossy().to_string();
        let sav_dir_edit = create_child(0, "EDIT", &init_dir, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 28, 152, 330, 22, hwnd, 0, font);
        let sav_br = create_child(0, "BUTTON", "Browse...", WS_CHILD | BS_PUSHBUTTON as u32, 364, 151, 82, 24, hwnd, IDC_OP_SAV_BROWSE, font);
        let sv_tl = create_child(0, "STATIC", "Temporary directory for segmented parts:", WS_CHILD, 28, 198, 300, 18, hwnd, 0, font);
        let sav_tmp_edit = create_child(0, "EDIT", &draft.save_to.temp_dir.to_string_lossy(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 28, 220, 330, 22, hwnd, 0, font);
        let sav_tbr = create_child(0, "BUTTON", "Browse...", WS_CHILD | BS_PUSHBUTTON as u32, 364, 219, 82, 24, hwnd, IDC_OP_TMP_BROWSE, font);
        panels[6] = vec![sv_cl, sav_cat_combo, sav_dir_edit, sav_br, sv_tl, sav_tmp_edit, sav_tbr];

        // --- TAB 7: Downloads ---
        let dl_show_start = create_child(0, "BUTTON", "Show start download dialog (Download File Info)", WS_CHILD | BS_AUTOCHECKBOX as u32, 28, 122, 380, 20, hwnd, 0, font);
        SendMessageW(dl_show_start, BM_SETCHECK, if draft.downloads.show_start_dialog { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_show_comp = create_child(0, "BUTTON", "Show Download Complete dialog", WS_CHILD | BS_AUTOCHECKBOX as u32, 28, 148, 320, 20, hwnd, 0, font);
        SendMessageW(dl_show_comp, BM_SETCHECK, if draft.downloads.show_complete_dialog { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_grp = create_child(0, "BUTTON", "Duplicate filenames", WS_CHILD | BS_GROUPBOX as u32, 28, 184, 418, 108, hwnd, 0, font);
        let dl_dup_rename = create_child(0, "BUTTON", "Automatically rename file (file (1).zip)", WS_CHILD | BS_AUTORADIOBUTTON as u32, 42, 208, 340, 20, hwnd, 0, font);
        let dl_dup_over = create_child(0, "BUTTON", "Overwrite existing file", WS_CHILD | BS_AUTORADIOBUTTON as u32, 42, 232, 340, 20, hwnd, 0, font);
        let dl_dup_ask = create_child(0, "BUTTON", "Use safe rename", WS_CHILD | BS_AUTORADIOBUTTON as u32, 42, 256, 340, 20, hwnd, 0, font);
        match draft.downloads.duplicate_action {
            DuplicateAction::AutoRename => SendMessageW(dl_dup_rename, BM_SETCHECK, BST_CHECKED as usize, 0),
            DuplicateAction::Overwrite => SendMessageW(dl_dup_over, BM_SETCHECK, BST_CHECKED as usize, 0),
            DuplicateAction::Ask => SendMessageW(dl_dup_ask, BM_SETCHECK, BST_CHECKED as usize, 0),
        };
        panels[7] = vec![dl_show_start, dl_show_comp, dl_grp, dl_dup_rename, dl_dup_over, dl_dup_ask];

        // --- TAB 8: Connection (Screenshot #3!) ---
        let cn_grp = create_child(0, "BUTTON", "Max. connections number", WS_CHILD | BS_GROUPBOX as u32, 26, 114, 422, 234, hwnd, 0, font);
        let cn_ml = create_child(0, "STATIC", "Default max. conn. number", WS_CHILD, 130, 140, 158, 18, hwnd, 0, font);
        let conn_max_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 294, 136, 108, 180, hwnd, 0, font);
        let c_opts = [1u32, 2, 4, 8, 16, 24, 32];
        let mut csel = 4usize; // default 16
        for (i, n) in c_opts.iter().enumerate() {
            SendMessageW(conn_max_combo, CB_ADDSTRING, 0, to_wide(&n.to_string()).as_ptr() as isize);
            if *n == draft.connection.default_max_conn {
                csel = i;
            }
        }
        SendMessageW(conn_max_combo, CB_SETCURSEL, csel, 0);

        let cn_exl = create_child(0, "STATIC", "Exceptions:", WS_CHILD, 38, 174, 100, 18, hwnd, 0, font);
        let conn_ex_lv = create_child(0, &lv_cls, "", WS_CHILD | WS_BORDER | LVS_REPORT | LVS_SINGLESEL, 38, 194, 304, 138, hwnd, 0, font);
        SendMessageW(conn_ex_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_l as usize, ex_l as isize);
        lv_add_col(conn_ex_lv, 0, "Server", 216);
        lv_add_col(conn_ex_lv, 1, "Number", 76);
        for (i, ex) in draft.connection.exceptions.iter().enumerate() {
            lv_insert_row(conn_ex_lv, i as i32, &ex.server, -1);
            lv_set_subitem(conn_ex_lv, i as i32, 1, &ex.max_connections.to_string(), -2);
        }
        let cn_new = create_child(0, "BUTTON", "New", WS_CHILD | BS_PUSHBUTTON as u32, 354, 194, 82, 26, hwnd, IDC_OP_EX_NEW, font);
        let cn_del = create_child(0, "BUTTON", "Delete", WS_CHILD | BS_PUSHBUTTON as u32, 354, 228, 82, 26, hwnd, IDC_OP_EX_DEL, font);
        let cn_edit = create_child(0, "BUTTON", "Edit", WS_CHILD | BS_PUSHBUTTON as u32, 354, 262, 82, 26, hwnd, IDC_OP_EX_EDIT, font);

        let cn_lgrp = create_child(0, "BUTTON", "", WS_CHILD | BS_GROUPBOX as u32, 26, 366, 422, 114, hwnd, 0, font);
        let conn_lim_check = create_child(0, "BUTTON", "Download limits", WS_CHILD | BS_AUTOCHECKBOX as u32, 36, 362, 120, 18, hwnd, IDC_OP_LIM_CHK, font);
        SendMessageW(conn_lim_check, BM_SETCHECK, if draft.connection.download_limits_enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let cl_t1 = create_child(0, "STATIC", "Download no more than", WS_CHILD, 56, 392, 148, 18, hwnd, 0, font);
        let conn_lim_mb = create_child(0, "EDIT", &draft.connection.limit_mb.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 206, 389, 46, 22, hwnd, 0, font);
        let cl_t2 = create_child(0, "STATIC", "MBytes", WS_CHILD, 258, 392, 60, 18, hwnd, 0, font);
        let cl_t3 = create_child(0, "STATIC", "every", WS_CHILD, 158, 420, 42, 18, hwnd, 0, font);
        let conn_lim_hr = create_child(0, "EDIT", &draft.connection.limit_hours.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 206, 417, 46, 22, hwnd, 0, font);
        let cl_t4 = create_child(0, "STATIC", "hours", WS_CHILD, 258, 420, 60, 18, hwnd, 0, font);
        let conn_lim_warn = create_child(0, "BUTTON", "Show warning before stopping downloads", WS_CHILD | BS_AUTOCHECKBOX as u32, 42, 448, 300, 20, hwnd, 0, font);
        SendMessageW(conn_lim_warn, BM_SETCHECK, if draft.connection.show_limit_warning { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let lim_en = if draft.connection.download_limits_enabled { 1 } else { 0 };
        EnableWindow(conn_lim_mb, lim_en);
        EnableWindow(conn_lim_hr, lim_en);
        EnableWindow(conn_lim_warn, lim_en);
        panels[8] = vec![
            cn_grp, cn_ml, conn_max_combo, cn_exl, conn_ex_lv, cn_new, cn_del, cn_edit, cn_lgrp,
            conn_lim_check, cl_t1, conn_lim_mb, cl_t2, cl_t3, conn_lim_hr, cl_t4, conn_lim_warn,
        ];

        // Bottom OK / Help buttons (Screenshots #2 & #3)
        create_child(0, "BUTTON", "OK", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 294, 512, 82, 26, hwnd, IDC_OP_OK, font);
        create_child(0, "BUTTON", "Help", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 386, 512, 82, 26, hwnd, IDC_OP_HELP, font);

        // Show General tab initially
        for h in &panels[4] {
            ShowWindow(*h, SW_SHOW);
        }

        APP.with(|c| {
            c.borrow_mut().as_mut().unwrap().options_win = Some(OptionsWinState {
                hwnd,
                tab_ctrl,
                header_icon,
                header_title,
                header_line,
                draft,
                current_tab: 4,
                panels,
                gen_startup,
                gen_clip,
                gen_browsers_lv,
                conn_max_combo,
                conn_ex_lv,
                conn_lim_check,
                conn_lim_mb,
                conn_lim_hr,
                conn_lim_warn,
                ft_edit,
                sav_cat_combo,
                sav_dir_edit,
                sav_tmp_edit,
                dl_show_start,
                dl_show_comp,
                dl_dup_rename,
                dl_dup_over,
                dl_dup_ask,
                prx_enable,
                prx_url,
                prx_user,
                prx_pass,
                log_lv,
                log_site,
                log_user,
                log_pass,
                snd_enable,
                snd_comp,
                snd_err,
                selected_save_cat: "Compressed".to_string(),
            });
        });

        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe extern "system" fn options_proc(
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
            if hdr.idFrom == IDC_OP_TAB && hdr.code == TCN_SELCHANGE {
                APP.with(|c| {
                    if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                        let new_tab = (SendMessageW(ow.tab_ctrl, TCM_GETCURSEL, 0, 0) as usize).min(8);
                        for h in &ow.panels[ow.current_tab as usize] {
                            ShowWindow(*h, SW_HIDE);
                        }
                        for h in &ow.panels[new_tab] {
                            ShowWindow(*h, SW_SHOW);
                        }
                        set_window_text(ow.header_title, HEADER_TITLES[new_tab]);
                        ow.current_tab = new_tab as i32;
                    }
                });
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let code = (wparam >> 16) & 0xFFFF;
            match id {
                IDC_OP_RESTART => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Browser capture bridge active on http://127.0.0.1:17420").as_ptr(),
                        to_wide("Velocity Integration").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_OP_KEYS => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Prevent key: Alt\nForce key: Ins").as_ptr(),
                        to_wide("Velocity Keys").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_OP_EDIT_MENU => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Load the 'browser-extension' folder in chrome://extensions or edge://extensions to auto-catch browser downloads.").as_ptr(),
                        to_wide("Browser Integration").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_OP_LIM_CHK => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow().as_ref().and_then(|a| a.options_win.as_ref()) {
                            let en = SendMessageW(ow.conn_lim_check, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            let f = if en { 1 } else { 0 };
                            EnableWindow(ow.conn_lim_mb, f);
                            EnableWindow(ow.conn_lim_hr, f);
                            EnableWindow(ow.conn_lim_warn, f);
                        }
                    });
                }
                IDC_OP_SAV_CAT if code == CBN_SELCHANGE as usize => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            ow.draft.save_to.category_dirs.insert(
                                ow.selected_save_cat.clone(),
                                PathBuf::from(get_window_text(ow.sav_dir_edit)),
                            );
                            let idx = SendMessageW(ow.sav_cat_combo, CB_GETCURSEL, 0, 0) as usize;
                            if let Some(cat) = ow.draft.all_categories().get(idx) {
                                ow.selected_save_cat = cat.clone();
                                let dir = ow.draft.dir_for_category(cat);
                                set_window_text(ow.sav_dir_edit, &dir.to_string_lossy());
                            }
                        }
                    });
                }
                IDC_OP_SAV_BROWSE | IDC_OP_TMP_BROWSE => {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        APP.with(|c| {
                            if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                if id == IDC_OP_SAV_BROWSE {
                                    set_window_text(ow.sav_dir_edit, &folder.to_string_lossy());
                                } else {
                                    set_window_text(ow.sav_tmp_edit, &folder.to_string_lossy());
                                }
                            }
                        });
                    }
                }
                IDC_OP_ADD_BROWSER => {
                    if let Some(name) = crate::ui::download_info_win::prompt_single_text(hwnd, "Add Browser", "Browser executable or name:", "") {
                        let trimmed = name.trim().to_string();
                        if !trimmed.is_empty() {
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    let idx = ow.draft.general.captured_browsers.len();
                                    ow.draft.general.captured_browsers.push((trimmed.clone(), true));
                                    lv_insert_row(ow.gen_browsers_lv, idx as i32, &trimmed, -1);
                                    let mut item: windows_sys::Win32::UI::Controls::LVITEMW = std::mem::zeroed();
                                    item.state = 2u32 << 12;
                                    item.stateMask = 0xF000;
                                    SendMessageW(ow.gen_browsers_lv, windows_sys::Win32::UI::Controls::LVM_SETITEMSTATE, idx, &item as *const _ as isize);
                                }
                            });
                        }
                    }
                }
                IDC_OP_EX_NEW | IDC_OP_EX_EDIT => {
                    let existing = if id == IDC_OP_EX_EDIT {
                        APP.with(|c| {
                            let opt = c.borrow();
                            let ow = opt.as_ref()?.options_win.as_ref()?;
                            let idx = SendMessageW(ow.conn_ex_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                            if idx >= 0 {
                                ow.draft.connection.exceptions.get(idx as usize).map(|e| (idx as usize, e.server.clone(), e.max_connections))
                            } else {
                                None
                            }
                        })
                    } else {
                        None
                    };
                    if id == IDC_OP_EX_EDIT && existing.is_none() {
                        return 0;
                    }
                    let def_srv = existing.as_ref().map(|x| x.1.as_str()).unwrap_or("example.com");
                    let def_num = existing.as_ref().map(|x| x.2.to_string()).unwrap_or_else(|| "8".to_string());
                    if let Some(srv) = crate::ui::download_info_win::prompt_single_text(
                        hwnd,
                        if id == IDC_OP_EX_EDIT { "Edit Server Exception" } else { "New Server Exception" },
                        "Server domain (e.g. example.com):",
                        def_srv,
                    ) {
                        if let Some(num_s) = crate::ui::download_info_win::prompt_single_text(
                            hwnd,
                            "Max Connections",
                            "Maximum connections (1-32):",
                            &def_num,
                        ) {
                            let n = num_s.trim().parse::<u32>().unwrap_or(8).clamp(1, 32);
                            let entry = ServerException { server: srv.trim().to_string(), max_connections: n };
                            if !entry.server.is_empty() {
                                APP.with(|c| {
                                    if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                        if let Some((idx, _, _)) = existing {
                                            if let Some(slot) = ow.draft.connection.exceptions.get_mut(idx) {
                                                *slot = entry;
                                            }
                                        } else {
                                            ow.draft.connection.exceptions.push(entry);
                                        }
                                        SendMessageW(ow.conn_ex_lv, LVM_DELETEALLITEMS, 0, 0);
                                        for (i, ex) in ow.draft.connection.exceptions.iter().enumerate() {
                                            lv_insert_row(ow.conn_ex_lv, i as i32, &ex.server, -1);
                                            lv_set_subitem(ow.conn_ex_lv, i as i32, 1, &ex.max_connections.to_string(), -2);
                                        }
                                    }
                                });
                            }
                        }
                    }
                }
                IDC_OP_EX_DEL => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            let idx = SendMessageW(ow.conn_ex_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                            if idx >= 0 && (idx as usize) < ow.draft.connection.exceptions.len() {
                                ow.draft.connection.exceptions.remove(idx as usize);
                                SendMessageW(ow.conn_ex_lv, LVM_DELETEALLITEMS, 0, 0);
                                for (i, ex) in ow.draft.connection.exceptions.iter().enumerate() {
                                    lv_insert_row(ow.conn_ex_lv, i as i32, &ex.server, -1);
                                    lv_set_subitem(ow.conn_ex_lv, i as i32, 1, &ex.max_connections.to_string(), -2);
                                }
                            }
                        }
                    });
                }
                IDC_OP_LOG_ADD => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            let site = get_window_text(ow.log_site);
                            if !site.trim().is_empty() {
                                ow.draft.site_logins.push(SiteLogin {
                                    site: site.trim().to_string(),
                                    username: get_window_text(ow.log_user),
                                    password: get_window_text(ow.log_pass),
                                });
                                set_window_text(ow.log_site, "");
                                set_window_text(ow.log_user, "");
                                set_window_text(ow.log_pass, "");
                                SendMessageW(ow.log_lv, LVM_DELETEALLITEMS, 0, 0);
                                for (i, lg) in ow.draft.site_logins.iter().enumerate() {
                                    lv_insert_row(ow.log_lv, i as i32, &lg.site, -1);
                                    lv_set_subitem(ow.log_lv, i as i32, 1, &lg.username, -2);
                                }
                            }
                        }
                    });
                }
                IDC_OP_LOG_DEL => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            let idx = SendMessageW(ow.log_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                            if idx >= 0 && (idx as usize) < ow.draft.site_logins.len() {
                                ow.draft.site_logins.remove(idx as usize);
                                SendMessageW(ow.log_lv, LVM_DELETEALLITEMS, 0, 0);
                                for (i, lg) in ow.draft.site_logins.iter().enumerate() {
                                    lv_insert_row(ow.log_lv, i as i32, &lg.site, -1);
                                    lv_set_subitem(ow.log_lv, i as i32, 1, &lg.username, -2);
                                }
                            }
                        }
                    });
                }
                IDC_OP_HELP => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Velocity uses 16-connection (up to 32) HTTP Range acceleration with dynamic midpoint chunk splitting.").as_ptr(),
                        to_wide("Velocity Help").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_OP_OK => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        if let Some(mut ow) = a.options_win.take() {
                            ow.draft.general.launch_on_startup =
                                SendMessageW(ow.gen_startup, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.general.auto_clipboard_download =
                                SendMessageW(ow.gen_clip, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;

                            for i in 0..ow.draft.general.captured_browsers.len() {
                                let st = SendMessageW(
                                    ow.gen_browsers_lv,
                                    windows_sys::Win32::UI::Controls::LVM_GETITEMSTATE,
                                    i,
                                    0xF000,
                                );
                                ow.draft.general.captured_browsers[i].1 = ((st >> 12) & 0xF) == 2;
                            }

                            let c_opts = [1u32, 2, 4, 8, 16, 24, 32];
                            let ci = SendMessageW(ow.conn_max_combo, CB_GETCURSEL, 0, 0) as usize;
                            ow.draft.connection.default_max_conn = *c_opts.get(ci).unwrap_or(&16);
                            ow.draft.connection.download_limits_enabled =
                                SendMessageW(ow.conn_lim_check, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            if let Ok(v) = get_window_text(ow.conn_lim_mb).trim().parse::<u64>() {
                                ow.draft.connection.limit_mb = v.max(1);
                            }
                            if let Ok(v) = get_window_text(ow.conn_lim_hr).trim().parse::<u32>() {
                                ow.draft.connection.limit_hours = v.max(1);
                            }
                            ow.draft.connection.show_limit_warning =
                                SendMessageW(ow.conn_lim_warn, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;

                            ow.draft.file_types.capture_extensions = get_window_text(ow.ft_edit);
                            ow.draft.save_to.category_dirs.insert(
                                ow.selected_save_cat.clone(),
                                PathBuf::from(get_window_text(ow.sav_dir_edit)),
                            );
                            ow.draft.save_to.temp_dir = PathBuf::from(get_window_text(ow.sav_tmp_edit));

                            ow.draft.downloads.show_start_dialog =
                                SendMessageW(ow.dl_show_start, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.show_complete_dialog =
                                SendMessageW(ow.dl_show_comp, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.duplicate_action =
                                if SendMessageW(ow.dl_dup_over, BM_GETCHECK, 0, 0) == BST_CHECKED as isize {
                                    DuplicateAction::Overwrite
                                } else if SendMessageW(ow.dl_dup_ask, BM_GETCHECK, 0, 0) == BST_CHECKED as isize {
                                    DuplicateAction::Ask
                                } else {
                                    DuplicateAction::AutoRename
                                };

                            ow.draft.proxy.enabled =
                                SendMessageW(ow.prx_enable, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.proxy.proxy_url = get_window_text(ow.prx_url);
                            ow.draft.proxy.username = get_window_text(ow.prx_user);
                            ow.draft.proxy.password = get_window_text(ow.prx_pass);

                            ow.draft.sounds.enabled =
                                SendMessageW(ow.snd_enable, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.sounds.play_on_complete =
                                SendMessageW(ow.snd_comp, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.sounds.play_on_error =
                                SendMessageW(ow.snd_err, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;

                            a.settings = ow.draft;
                            a.sync_settings();
                        }
                    });
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            APP.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.options_win = None;
                }
            });
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
