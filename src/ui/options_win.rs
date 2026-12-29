use crate::model::{
    DuplicateAction, ProxyMode, ServerException, SiteLogin, DEFAULT_CAPTURE_EXTENSIONS,
    DEFAULT_EXCLUDED_SITES,
};
use crate::storage::{
    list_windows_vpn_connections, play_wav_sound, read_windows_system_proxy,
    sync_embedded_extension,
};
use crate::ui::download_info_win::prompt_single_text;
use crate::ui::extra_wins::open_extension_setup_window;
use crate::ui::state::{OptionsWinState, APP, TAB_BG_BRUSH};
use crate::ui::win32_util::{
    create_child, get_hinstance, get_window_text, lv_add_col, lv_insert_row, lv_set_subitem, rgb,
    set_window_text, to_wide,
};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, SetBkColor, SetTextColor, HDC};
use windows_sys::Win32::UI::Controls::{
    LVITEMW, LVM_DELETEALLITEMS, LVM_GETITEMSTATE, LVM_GETNEXTITEM, LVM_SETITEMSTATE,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVNI_SELECTED, LVS_EX_CHECKBOXES, LVS_EX_FULLROWSELECT,
    LVS_EX_GRIDLINES, LVS_NOCOLUMNHEADER, LVS_REPORT, LVS_SINGLESEL, NMHDR, TCIF_TEXT, TCITEMW,
    TCM_GETCURSEL, TCM_INSERTITEMW, TCM_SETCURSEL, TCN_SELCHANGE, TCS_MULTILINE, WC_LISTVIEWW,
    WC_TABCONTROLW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, MessageBoxW, RegisterClassExW,
    SendMessageW, ShowWindow, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON,
    BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT,
    CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST, ES_AUTOHSCROLL, ES_MULTILINE, ES_PASSWORD,
    ES_READONLY, ICON_SMALL, IDC_ARROW, MB_ICONINFORMATION, MB_OK, STM_SETICON, SW_HIDE, SW_SHOW,
    WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC, WM_NOTIFY, WM_SETICON, WNDCLASSEXW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_GROUP, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};

const BST_UNCHECKED: u32 = 0;
const BST_CHECKED: u32 = 1;
const BS_MULTILINE: u32 = 0x2000;
const SS_RIGHT: u32 = 0x02;
const SS_ICON: u32 = 0x03;
const SS_ETCHEDHORZ: u32 = 0x10;

// Control IDs
const IDC_OP_TAB: usize = 6001;
const IDC_OP_OK: usize = 6002;
const IDC_OP_HELP: usize = 6003;

// Tab 0: General
const IDC_OP_GEN_RESTART: usize = 6101;
const IDC_OP_GEN_ADD_BR: usize = 6102;
const IDC_OP_GEN_KEYS: usize = 6103;
const IDC_OP_GEN_CTX: usize = 6104;
const IDC_OP_GEN_PANEL: usize = 6105;

// Tab 1: File types
const IDC_OP_FT_DEF_EXT: usize = 6110;
const IDC_OP_FT_DEF_SITES: usize = 6111;
const IDC_OP_FT_EDIT_ADDR: usize = 6112;

// Tab 2: Save to
const IDC_OP_SAV_CAT: usize = 6120;
const IDC_OP_SAV_NEW: usize = 6121;
const IDC_OP_SAV_EDIT: usize = 6122;
const IDC_OP_SAV_BROWSE: usize = 6123;
const IDC_OP_TMP_BROWSE: usize = 6124;

// Tab 3: Downloads
const IDC_OP_DL_PROG_EDIT: usize = 6130;
const IDC_OP_DL_SHOW_START: usize = 6131;
const IDC_OP_DL_VIRUS_EDIT: usize = 6132;

// Tab 4: Connection
const IDC_OP_EX_NEW: usize = 6140;
const IDC_OP_EX_DEL: usize = 6141;
const IDC_OP_EX_EDIT: usize = 6142;
const IDC_OP_LIM_CHK: usize = 6143;

// Tab 5: Proxy / Socks
const IDC_OP_PRX_GETSYS: usize = 6150;
const IDC_OP_PRX_RNONE: usize = 6151;
const IDC_OP_PRX_RSYS: usize = 6152;
const IDC_OP_PRX_RPAC: usize = 6153;
const IDC_OP_PRX_RMAN: usize = 6154;
const IDC_OP_PRX_ADV: usize = 6155;

// Tab 6: Sites Logins
const IDC_OP_LOG_NEW: usize = 6160;
const IDC_OP_LOG_EDIT: usize = 6161;
const IDC_OP_LOG_REM: usize = 6162;

// Tab 7: Dial Up / VPN
const IDC_OP_DU_ENABLE: usize = 6170;
const IDC_OP_DU_APPLY: usize = 6171;

// Tab 8: Sounds
const IDC_OP_SND_BROWSE: usize = 6180;
const IDC_OP_SND_PLAY: usize = 6181;

const TAB_TITLES: [&str; 9] = [
    "General",
    "File types",
    "Save to",
    "Downloads",
    "Connection",
    "Proxy / Socks",
    "Sites Logins",
    "Dial Up / VPN",
    "Sounds",
];

const HEADER_TITLES: [&str; 9] = [
    "Browser/System Integration",
    "Downloaded file types",
    "Categories, file types, folders",
    "Default download settings",
    "Connections and Limits",
    "Proxy / socks configuration",
    "User names and passwords for servers/sites",
    "Dial up / VPN settings",
    "Sound settings",
];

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

        let (font, font_bold, icon_sm, opt_icon0, draft) = APP.with(|c| {
            let opt = c.borrow();
            let a = opt.as_ref().unwrap();
            (
                a.font_opt,
                a.font_opt_bold,
                a.icons.app_icon_small,
                a.icons.opt_icons[0],
                a.settings.clone(),
            )
        });

        // Exact IDM 6.43 Configuration dimensions (452 x 560 frame)
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            to_wide("Velocity Configuration").as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            260,
            110,
            452,
            560,
            owner,
            null_mut(),
            hinst,
            null_mut(),
        );
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon_sm as isize);

        // Front row: General..Connection (indices 0..4), Back row: Proxy..Sounds (indices 5..8)
        let tab_cls = cstr_to_string(WC_TABCONTROLW);
        let tab_ctrl = create_child(
            0,
            &tab_cls,
            "",
            WS_CHILD | WS_VISIBLE | TCS_MULTILINE,
            8,
            8,
            420,
            474,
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
        SendMessageW(tab_ctrl, TCM_SETCURSEL, 0, 0);

        // Shared tab header matching all 9 IDM screenshots
        let header_icon = create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ICON, 22, 62, 32, 32, hwnd, 0, font);
        SendMessageW(header_icon, STM_SETICON, opt_icon0 as usize, 0);
        let header_title = create_child(
            0,
            "STATIC",
            HEADER_TITLES[0],
            WS_CHILD | WS_VISIBLE | SS_RIGHT,
            62,
            66,
            348,
            20,
            hwnd,
            0,
            font_bold,
        );
        create_child(0, "STATIC", "", WS_CHILD | WS_VISIBLE | SS_ETCHEDHORZ, 62, 88, 348, 2, hwnd, 0, font);

        let mut panels: [Vec<HWND>; 9] = Default::default();
        let lv_cls = cstr_to_string(WC_LISTVIEWW);
        let ex_grid = LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES;

        // ============ TAB 0: General (exact match to tab_0.png) ============
        let g_int = create_child(0, "STATIC", "Advanced browser integration is enabled", WS_CHILD | SS_RIGHT, 76, 108, 244, 18, hwnd, 0, font);
        let g_rst = create_child(0, "BUTTON", "Restart", WS_CHILD | BS_PUSHBUTTON as u32, 326, 104, 82, 24, hwnd, IDC_OP_GEN_RESTART, font);
        let gen_startup = create_child(0, "BUTTON", "Launch Velocity on startup", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 136, 280, 18, hwnd, 0, font);
        SendMessageW(gen_startup, BM_SETCHECK, if draft.general.launch_on_startup { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let gen_clip = create_child(0, "BUTTON", "Automatically start downloading of URLs placed to clipboard", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 158, 388, 18, hwnd, 0, font);
        SendMessageW(gen_clip, BM_SETCHECK, if draft.general.auto_clipboard_download { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        let g_grp = create_child(0, "BUTTON", "Capture downloads from the following browsers:", WS_CHILD | BS_GROUPBOX as u32, 20, 184, 392, 224, hwnd, 0, font);
        let gen_browsers_lv = create_child(
            0,
            &lv_cls,
            "",
            WS_CHILD | WS_BORDER | LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL,
            30,
            202,
            372,
            136,
            hwnd,
            0,
            font,
        );
        let ex_cb = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT;
        SendMessageW(gen_browsers_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_cb as usize, ex_cb as isize);
        lv_add_col(gen_browsers_lv, 0, "Browser", 340);
        for (i, (name, chk)) in draft.general.captured_browsers.iter().enumerate() {
            lv_insert_row(gen_browsers_lv, i as i32, name, -1);
            set_lv_checked(gen_browsers_lv, i, *chk);
        }
        let g_add_br = create_child(0, "BUTTON", "Add browser...", WS_CHILD | BS_PUSHBUTTON as u32, 298, 344, 104, 23, hwnd, IDC_OP_GEN_ADD_BR, font);
        let g_sep = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 30, 372, 372, 2, hwnd, 0, font);
        let g_kl = create_child(0, "STATIC", "Customize keys to prevent or force downloading:", WS_CHILD | SS_RIGHT, 26, 382, 294, 18, hwnd, 0, font);
        let g_kb = create_child(0, "BUTTON", "Keys...", WS_CHILD | BS_PUSHBUTTON as u32, 326, 378, 76, 23, hwnd, IDC_OP_GEN_KEYS, font);

        let g_ml = create_child(0, "STATIC", "Customize Velocity items in browser context menu", WS_CHILD | SS_RIGHT, 20, 420, 304, 18, hwnd, 0, font);
        let g_mb = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 330, 416, 78, 24, hwnd, IDC_OP_GEN_CTX, font);
        let g_pl = create_child(0, "STATIC", "Customize Velocity Download panels in browsers", WS_CHILD | SS_RIGHT, 20, 449, 304, 18, hwnd, 0, font);
        let g_pb = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 330, 445, 78, 24, hwnd, IDC_OP_GEN_PANEL, font);
        panels[0] = vec![
            g_int, g_rst, gen_startup, gen_clip, g_grp, gen_browsers_lv, g_add_br, g_sep,
            g_kl, g_kb, g_ml, g_mb, g_pl, g_pb,
        ];

        // ============ TAB 1: File types (exact match to tab_1.png) ============
        let ft_l1 = create_child(0, "STATIC", "Automatically start downloading the following file types:", WS_CHILD, 22, 102, 386, 18, hwnd, 0, font);
        let ft_ext_edit = create_child(
            0,
            "EDIT",
            &draft.file_types.capture_extensions,
            WS_CHILD | WS_BORDER | WS_VSCROLL | ES_MULTILINE as u32,
            22,
            122,
            388,
            82,
            hwnd,
            0,
            font,
        );
        let ft_def1 = create_child(0, "BUTTON", "Default", WS_CHILD | BS_PUSHBUTTON as u32, 328, 210, 82, 24, hwnd, IDC_OP_FT_DEF_EXT, font);

        let ft_l2 = create_child(0, "STATIC", "Don't start downloading automatically from the following sites:", WS_CHILD, 22, 248, 388, 18, hwnd, 0, font);
        let ft_excl_sites = create_child(
            0,
            "EDIT",
            &draft.file_types.excluded_sites,
            WS_CHILD | WS_BORDER | WS_VSCROLL | ES_MULTILINE as u32,
            22,
            268,
            388,
            72,
            hwnd,
            0,
            font,
        );
        let ft_hint = create_child(0, "STATIC", "(separate names by spaces)", WS_CHILD, 22, 348, 200, 18, hwnd, 0, font);
        let ft_def2 = create_child(0, "BUTTON", "Default", WS_CHILD | BS_PUSHBUTTON as u32, 328, 346, 82, 24, hwnd, IDC_OP_FT_DEF_SITES, font);

        let ft_l3 = create_child(0, "STATIC", "Don't start downloading automatically from the following addresses:", WS_CHILD, 22, 388, 388, 18, hwnd, 0, font);
        let ft_edit_addr = create_child(0, "BUTTON", "Edit list ...", WS_CHILD | BS_PUSHBUTTON as u32, 22, 412, 146, 26, hwnd, IDC_OP_FT_EDIT_ADDR, font);
        panels[1] = vec![ft_l1, ft_ext_edit, ft_def1, ft_l2, ft_excl_sites, ft_hint, ft_def2, ft_l3, ft_edit_addr];

        // ============ TAB 2: Save to (exact match to tab_2.png) ============
        let sv_grp1 = create_child(0, "BUTTON", "Save To...", WS_CHILD | BS_GROUPBOX as u32, 20, 96, 392, 202, hwnd, 0, font);
        let sv_new = create_child(0, "BUTTON", "New", WS_CHILD | BS_PUSHBUTTON as u32, 322, 114, 78, 24, hwnd, IDC_OP_SAV_NEW, font);
        let sv_cl = create_child(0, "STATIC", "Category", WS_CHILD, 32, 128, 100, 18, hwnd, 0, font);
        let sav_cat_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 32, 148, 226, 180, hwnd, IDC_OP_SAV_CAT, font);
        let init_cat = "General".to_string();
        let all_cats = draft.all_categories();
        let mut init_sel = 0usize;
        for (i, cn) in all_cats.iter().enumerate() {
            SendMessageW(sav_cat_combo, CB_ADDSTRING, 0, to_wide(cn).as_ptr() as isize);
            if cn == &init_cat {
                init_sel = i;
            }
        }
        SendMessageW(sav_cat_combo, CB_SETCURSEL, init_sel, 0);
        let sv_edit_btn = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 322, 146, 78, 24, hwnd, IDC_OP_SAV_EDIT, font);

        let sav_ext_lbl = create_child(0, "STATIC", "Automatically put in \"General\" category the following file types:", WS_CHILD, 32, 178, 368, 16, hwnd, 0, font);
        let sav_cat_exts = create_child(
            0,
            "EDIT",
            "The file types that are not listed in any other category",
            WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_READONLY as u32,
            32,
            196,
            368,
            22,
            hwnd,
            0,
            font,
        );
        let sav_dir_lbl = create_child(0, "STATIC", "Default download directory for \"General\" category", WS_CHILD, 32, 224, 340, 16, hwnd, 0, font);
        let sav_dir_edit = create_child(
            0,
            "EDIT",
            &draft.dir_for_category(&init_cat).to_string_lossy(),
            WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32,
            32,
            242,
            284,
            22,
            hwnd,
            0,
            font,
        );
        let sv_br = create_child(0, "BUTTON", "Browse", WS_CHILD | BS_PUSHBUTTON as u32, 322, 241, 78, 24, hwnd, IDC_OP_SAV_BROWSE, font);
        let sav_last_chk = create_child(0, "BUTTON", "Change folder for \"General\" category on last selected", WS_CHILD | BS_AUTOCHECKBOX as u32, 32, 272, 360, 18, hwnd, 0, font);
        let rem_init = *draft.save_to.remember_category_paths.get(&init_cat).unwrap_or(&true);
        SendMessageW(sav_last_chk, BM_SETCHECK, if rem_init { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        let sav_set_date = create_child(0, "BUTTON", "Set file creation date as provided by the server", WS_CHILD | BS_AUTOCHECKBOX as u32, 26, 306, 360, 18, hwnd, 0, font);
        SendMessageW(sav_set_date, BM_SETCHECK, if draft.save_to.set_server_file_date { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        let sv_grp2 = create_child(0, "BUTTON", "Temporary directory", WS_CHILD | BS_GROUPBOX as u32, 20, 330, 392, 128, hwnd, 0, font);
        let sav_tmp_edit = create_child(
            0,
            "EDIT",
            &draft.save_to.temp_dir.to_string_lossy(),
            WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32,
            32,
            352,
            284,
            22,
            hwnd,
            0,
            font,
        );
        let sv_tbr = create_child(0, "BUTTON", "Browse", WS_CHILD | BS_PUSHBUTTON as u32, 322, 351, 78, 24, hwnd, IDC_OP_TMP_BROWSE, font);
        let sv_note = create_child(
            0,
            "STATIC",
            "Temporary directory is required for storing file parts during download. If you have several physical drives on your computer, you should select different physical drives for temporary directory and \"Save To\" folders for faster assembling of downloaded files.",
            WS_CHILD,
            32,
            382,
            368,
            66,
            hwnd,
            0,
            font,
        );
        panels[2] = vec![
            sv_grp1, sv_new, sv_cl, sav_cat_combo, sv_edit_btn, sav_ext_lbl, sav_cat_exts,
            sav_dir_lbl, sav_dir_edit, sv_br, sav_last_chk, sav_set_date, sv_grp2, sav_tmp_edit,
            sv_tbr, sv_note,
        ];

        // ============ TAB 3: Downloads (exact match to tab_3.png) ============
        let dl_pl = create_child(0, "STATIC", "Customize \"Download progress\" dialog", WS_CHILD | SS_RIGHT, 82, 106, 240, 18, hwnd, 0, font);
        let dl_pb = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 328, 102, 80, 24, hwnd, IDC_OP_DL_PROG_EDIT, font);

        let dl_show_start = create_child(0, "BUTTON", "Show start download dialog", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 134, 300, 18, hwnd, IDC_OP_DL_SHOW_START, font);
        SendMessageW(dl_show_start, BM_SETCHECK, if draft.downloads.show_start_dialog { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_queue_only = create_child(0, "BUTTON", "Do not start downloading, only add files to the queue", WS_CHILD | BS_AUTOCHECKBOX as u32, 46, 156, 356, 18, hwnd, 0, font);
        SendMessageW(dl_queue_only, BM_SETCHECK, if draft.downloads.add_to_queue_only { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        EnableWindow(dl_queue_only, if draft.downloads.show_start_dialog { 0 } else { 1 });

        let dl_show_comp = create_child(0, "BUTTON", "Show download complete dialog", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 178, 300, 18, hwnd, 0, font);
        SendMessageW(dl_show_comp, BM_SETCHECK, if draft.downloads.show_complete_dialog { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_note = create_child(0, "STATIC", "Note: These settings don't relate to queue processing", WS_CHILD, 34, 198, 356, 16, hwnd, 0, font);
        let dl_sep1 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 218, 386, 2, hwnd, 0, font);

        let dl_start_while = create_child(0, "BUTTON", "Start downloading immediately while showing \"Download File Info\"", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 226, 386, 18, hwnd, 0, font);
        SendMessageW(dl_start_while, BM_SETCHECK, if draft.downloads.start_while_info_shown { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_q_later = create_child(0, "BUTTON", "Show queue selection panel on pressing \"Download Later\" button", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 248, 392, 18, hwnd, 0, font);
        SendMessageW(dl_q_later, BM_SETCHECK, if draft.downloads.show_queue_on_later { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_q_batch = create_child(0, "BUTTON", "Show queue selection panel on closing batch download dialogs", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 270, 392, 18, hwnd, 0, font);
        SendMessageW(dl_q_batch, BM_SETCHECK, if draft.downloads.show_queue_on_batch { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_ign_mod = create_child(0, "BUTTON", "Ignore file modification time changes when resuming a download", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 292, 392, 18, hwnd, 0, font);
        SendMessageW(dl_ign_mod, BM_SETCHECK, if draft.downloads.ignore_mod_time_on_resume { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let dl_sep2 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 316, 386, 2, hwnd, 0, font);

        let dl_dupl = create_child(0, "STATIC", "If a duplicate download link is added:", WS_CHILD, 22, 326, 300, 16, hwnd, 0, font);
        let dl_dup_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 22, 344, 386, 120, hwnd, 0, font);
        for txt in [
            "Show a dialog and ask what to do.",
            "Automatically rename the file (file (1).zip).",
            "Overwrite existing file.",
        ] {
            SendMessageW(dl_dup_combo, CB_ADDSTRING, 0, to_wide(txt).as_ptr() as isize);
        }
        let d_idx = match draft.downloads.duplicate_action {
            DuplicateAction::Ask => 0,
            DuplicateAction::AutoRename => 1,
            DuplicateAction::Overwrite => 2,
        };
        SendMessageW(dl_dup_combo, CB_SETCURSEL, d_idx, 0);

        let dl_ual = create_child(0, "STATIC", "User-Agent for manually added downloads:", WS_CHILD, 22, 376, 300, 16, hwnd, 0, font);
        let dl_ua_edit = create_child(0, "EDIT", &draft.downloads.manual_user_agent, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 22, 394, 386, 22, hwnd, 0, font);
        let dl_sep3 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 424, 386, 2, hwnd, 0, font);
        let dl_vl = create_child(0, "STATIC", "Virus checking settings", WS_CHILD | SS_RIGHT, 160, 438, 162, 18, hwnd, 0, font);
        let dl_vb = create_child(0, "BUTTON", "Edit...", WS_CHILD | BS_PUSHBUTTON as u32, 328, 434, 80, 24, hwnd, IDC_OP_DL_VIRUS_EDIT, font);

        panels[3] = vec![
            dl_pl, dl_pb, dl_show_start, dl_queue_only, dl_show_comp, dl_note, dl_sep1,
            dl_start_while, dl_q_later, dl_q_batch, dl_ign_mod, dl_sep2, dl_dupl, dl_dup_combo,
            dl_ual, dl_ua_edit, dl_sep3, dl_vl, dl_vb,
        ];

        // ============ TAB 4: Connection (exact match to tab_4.png) ============
        let cn_grp = create_child(0, "BUTTON", "Max. connections number", WS_CHILD | BS_GROUPBOX as u32, 20, 102, 392, 222, hwnd, 0, font);
        let cn_ml = create_child(0, "STATIC", "Default max. conn. number", WS_CHILD | SS_RIGHT, 100, 126, 166, 18, hwnd, 0, font);
        let conn_max_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 272, 122, 108, 180, hwnd, 0, font);
        let c_opts = [1u32, 2, 4, 8, 16, 24, 32];
        let mut csel = 4usize;
        for (i, n) in c_opts.iter().enumerate() {
            SendMessageW(conn_max_combo, CB_ADDSTRING, 0, to_wide(&n.to_string()).as_ptr() as isize);
            if *n == draft.connection.default_max_conn {
                csel = i;
            }
        }
        SendMessageW(conn_max_combo, CB_SETCURSEL, csel, 0);
        let cn_sep = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 32, 152, 368, 2, hwnd, 0, font);
        let cn_exl = create_child(0, "STATIC", "Exceptions:", WS_CHILD, 32, 160, 100, 18, hwnd, 0, font);
        let conn_ex_lv = create_child(0, &lv_cls, "", WS_CHILD | WS_BORDER | LVS_REPORT | LVS_SINGLESEL, 32, 180, 282, 130, hwnd, 0, font);
        SendMessageW(conn_ex_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_grid as usize, ex_grid as isize);
        lv_add_col(conn_ex_lv, 0, "Server", 198);
        lv_add_col(conn_ex_lv, 1, "Number", 60);
        for (i, ex) in draft.connection.exceptions.iter().enumerate() {
            lv_insert_row(conn_ex_lv, i as i32, &ex.server, -1);
            lv_set_subitem(conn_ex_lv, i as i32, 1, &ex.max_connections.to_string(), -2);
        }
        let cn_new = create_child(0, "BUTTON", "New", WS_CHILD | BS_PUSHBUTTON as u32, 324, 180, 78, 24, hwnd, IDC_OP_EX_NEW, font);
        let conn_ex_del = create_child(0, "BUTTON", "Delete", WS_CHILD | BS_PUSHBUTTON as u32, 324, 210, 78, 24, hwnd, IDC_OP_EX_DEL, font);
        let conn_ex_edit = create_child(0, "BUTTON", "Edit", WS_CHILD | BS_PUSHBUTTON as u32, 324, 240, 78, 24, hwnd, IDC_OP_EX_EDIT, font);

        let cn_lgrp = create_child(0, "BUTTON", "", WS_CHILD | BS_GROUPBOX as u32, 20, 344, 392, 108, hwnd, 0, font);
        let conn_lim_check = create_child(0, "BUTTON", "Download limits", WS_CHILD | BS_AUTOCHECKBOX as u32, 30, 340, 114, 18, hwnd, IDC_OP_LIM_CHK, font);
        SendMessageW(conn_lim_check, BM_SETCHECK, if draft.connection.download_limits_enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let cl_t1 = create_child(0, "STATIC", "Download no more than", WS_CHILD | SS_RIGHT, 36, 370, 152, 18, hwnd, 0, font);
        let conn_lim_mb = create_child(0, "EDIT", &draft.connection.limit_mb.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 194, 367, 46, 22, hwnd, 0, font);
        let cl_t2 = create_child(0, "STATIC", "MBytes", WS_CHILD, 246, 370, 56, 18, hwnd, 0, font);
        let cl_t3 = create_child(0, "STATIC", "every", WS_CHILD | SS_RIGHT, 136, 396, 52, 18, hwnd, 0, font);
        let conn_lim_hr = create_child(0, "EDIT", &draft.connection.limit_hours.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 194, 393, 46, 22, hwnd, 0, font);
        let cl_t4 = create_child(0, "STATIC", "hours", WS_CHILD, 246, 396, 56, 18, hwnd, 0, font);
        let conn_lim_warn = create_child(0, "BUTTON", "Show warning before stopping downloads", WS_CHILD | BS_AUTOCHECKBOX as u32, 34, 422, 280, 18, hwnd, 0, font);
        SendMessageW(conn_lim_warn, BM_SETCHECK, if draft.connection.show_limit_warning { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let lim_en = if draft.connection.download_limits_enabled { 1 } else { 0 };
        EnableWindow(conn_lim_mb, lim_en);
        EnableWindow(conn_lim_hr, lim_en);
        EnableWindow(conn_lim_warn, lim_en);
        panels[4] = vec![
            cn_grp, cn_ml, conn_max_combo, cn_sep, cn_exl, conn_ex_lv, cn_new, conn_ex_del,
            conn_ex_edit, cn_lgrp, conn_lim_check, cl_t1, conn_lim_mb, cl_t2, cl_t3, conn_lim_hr,
            cl_t4, conn_lim_warn,
        ];

        // ============ TAB 5: Proxy / Socks (exact match to tab_5.png) ============
        let prx_getsys = create_child(0, "BUTTON", "Get System", WS_CHILD | BS_PUSHBUTTON as u32, 314, 96, 94, 24, hwnd, IDC_OP_PRX_GETSYS, font);
        let prx_browser_err = create_child(
            0,
            "BUTTON",
            "Use proxy/socks from a browser's request if there are download errors for the downloads intercepted from the browser",
            WS_CHILD | BS_AUTOCHECKBOX as u32 | BS_MULTILINE,
            24,
            124,
            382,
            34,
            hwnd,
            0,
            font,
        );
        SendMessageW(prx_browser_err, BM_SETCHECK, if draft.proxy.use_browser_proxy_on_error { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let px_s1 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 160, 386, 2, hwnd, 0, font);

        let prx_r_none = create_child(0, "BUTTON", "No proxy/socks", WS_CHILD | WS_GROUP | BS_AUTORADIOBUTTON as u32, 22, 168, 220, 18, hwnd, IDC_OP_PRX_RNONE, font);
        let px_s2 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 192, 386, 2, hwnd, 0, font);
        let prx_r_sys = create_child(0, "BUTTON", "Use system settings", WS_CHILD | BS_AUTORADIOBUTTON as u32, 22, 200, 220, 18, hwnd, IDC_OP_PRX_RSYS, font);
        let px_s3 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 224, 386, 2, hwnd, 0, font);
        let prx_r_pac = create_child(0, "BUTTON", "Use automatic configuration script", WS_CHILD | BS_AUTORADIOBUTTON as u32, 22, 232, 280, 18, hwnd, IDC_OP_PRX_RPAC, font);
        let px_al = create_child(0, "STATIC", "Address", WS_CHILD, 34, 258, 54, 18, hwnd, 0, font);
        let prx_pac_edit = create_child(0, "EDIT", &draft.proxy.pac_url, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 92, 255, 316, 22, hwnd, 0, font);
        let px_s4 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 284, 386, 2, hwnd, 0, font);
        let prx_r_man = create_child(0, "BUTTON", "Manual proxy/socks configuration", WS_CHILD | BS_AUTORADIOBUTTON as u32, 22, 292, 280, 18, hwnd, IDC_OP_PRX_RMAN, font);

        let px_hl = create_child(0, "STATIC", "Proxy server address", WS_CHILD, 34, 316, 130, 16, hwnd, 0, font);
        let px_pl = create_child(0, "STATIC", "Port", WS_CHILD, 174, 316, 42, 16, hwnd, 0, font);
        let px_ul = create_child(0, "STATIC", "UserName", WS_CHILD, 234, 316, 76, 16, hwnd, 0, font);
        let px_pwl = create_child(0, "STATIC", "Password", WS_CHILD, 322, 316, 76, 16, hwnd, 0, font);

        let prx_host = create_child(0, "EDIT", &draft.proxy.host, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 34, 334, 134, 22, hwnd, 0, font);
        let prx_port = create_child(0, "EDIT", &draft.proxy.port, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 174, 334, 54, 22, hwnd, 0, font);
        let prx_user = create_child(0, "EDIT", &draft.proxy.username, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 234, 334, 82, 22, hwnd, 0, font);
        let prx_pass = create_child(0, "EDIT", &draft.proxy.password, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32, 322, 334, 86, 22, hwnd, 0, font);

        let px_prl = create_child(0, "STATIC", "Use this proxy for the following protocols:", WS_CHILD, 34, 364, 280, 16, hwnd, 0, font);
        let prx_http = create_child(0, "BUTTON", "http", WS_CHILD | BS_AUTOCHECKBOX as u32, 34, 384, 58, 18, hwnd, 0, font);
        let prx_https = create_child(0, "BUTTON", "https", WS_CHILD | BS_AUTOCHECKBOX as u32, 98, 384, 62, 18, hwnd, 0, font);
        let prx_ftp = create_child(0, "BUTTON", "ftp", WS_CHILD | BS_AUTOCHECKBOX as u32, 168, 384, 52, 18, hwnd, 0, font);
        let prx_adv_btn = create_child(0, "BUTTON", "Advanced / Socks...", WS_CHILD | BS_PUSHBUTTON as u32, 240, 382, 168, 24, hwnd, IDC_OP_PRX_ADV, font);
        SendMessageW(prx_http, BM_SETCHECK, if draft.proxy.use_http { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        SendMessageW(prx_https, BM_SETCHECK, if draft.proxy.use_https { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        SendMessageW(prx_ftp, BM_SETCHECK, if draft.proxy.use_ftp { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        let px_s5 = create_child(0, "STATIC", "", WS_CHILD | SS_ETCHEDHORZ, 22, 434, 386, 2, hwnd, 0, font);
        let prx_pasv = create_child(0, "BUTTON", "Use FTP in PASV mode", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 444, 200, 18, hwnd, 0, font);
        SendMessageW(prx_pasv, BM_SETCHECK, if draft.proxy.ftp_pasv { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        match draft.proxy.mode {
            ProxyMode::None => SendMessageW(prx_r_none, BM_SETCHECK, BST_CHECKED as usize, 0),
            ProxyMode::System => SendMessageW(prx_r_sys, BM_SETCHECK, BST_CHECKED as usize, 0),
            ProxyMode::AutoScript => SendMessageW(prx_r_pac, BM_SETCHECK, BST_CHECKED as usize, 0),
            ProxyMode::Manual => SendMessageW(prx_r_man, BM_SETCHECK, BST_CHECKED as usize, 0),
        };
        let is_pac = if draft.proxy.mode == ProxyMode::AutoScript { 1 } else { 0 };
        let is_man = if draft.proxy.mode == ProxyMode::Manual { 1 } else { 0 };
        EnableWindow(prx_pac_edit, is_pac);
        for h in [prx_host, prx_port, prx_user, prx_pass, prx_http, prx_https, prx_ftp, prx_adv_btn] {
            EnableWindow(h, is_man);
        }
        panels[5] = vec![
            prx_getsys, prx_browser_err, px_s1, prx_r_none, px_s2, prx_r_sys, px_s3, prx_r_pac,
            px_al, prx_pac_edit, px_s4, prx_r_man, px_hl, px_pl, px_ul, px_pwl, prx_host, prx_port,
            prx_user, prx_pass, px_prl, prx_http, prx_https, prx_ftp, prx_adv_btn, px_s5, prx_pasv,
        ];

        // ============ TAB 6: Sites Logins (exact match to tab_6.png) ============
        let log_lv = create_child(0, &lv_cls, "", WS_CHILD | WS_BORDER | LVS_REPORT | LVS_SINGLESEL, 22, 102, 388, 326, hwnd, 0, font);
        SendMessageW(log_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_grid as usize, ex_grid as isize);
        lv_add_col(log_lv, 0, "Site/path", 216);
        lv_add_col(log_lv, 1, "User", 80);
        lv_add_col(log_lv, 2, "Passw...", 68);
        for (i, lg) in draft.site_logins.iter().enumerate() {
            lv_insert_row(log_lv, i as i32, &lg.site, -1);
            lv_set_subitem(log_lv, i as i32, 1, &lg.username, -2);
            lv_set_subitem(log_lv, i as i32, 2, "********", -2);
        }
        let log_new_btn = create_child(0, "BUTTON", "New", WS_CHILD | BS_PUSHBUTTON as u32, 32, 438, 78, 24, hwnd, IDC_OP_LOG_NEW, font);
        let log_edit_btn = create_child(0, "BUTTON", "Edit", WS_CHILD | BS_PUSHBUTTON as u32, 128, 438, 78, 24, hwnd, IDC_OP_LOG_EDIT, font);
        let log_rem_btn = create_child(0, "BUTTON", "Remove", WS_CHILD | BS_PUSHBUTTON as u32, 224, 438, 82, 24, hwnd, IDC_OP_LOG_REM, font);
        panels[6] = vec![log_lv, log_new_btn, log_edit_btn, log_rem_btn];

        // ============ TAB 7: Dial Up / VPN (exact match to tab_7.png) ============
        let du_enable = create_child(0, "BUTTON", "Use Windows Dial Up / VPN Networking", WS_CHILD | BS_AUTOCHECKBOX as u32, 22, 102, 290, 18, hwnd, IDC_OP_DU_ENABLE, font);
        SendMessageW(du_enable, BM_SETCHECK, if draft.dial_up.enabled { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);

        let du_grp1 = create_child(0, "BUTTON", "Connection options", WS_CHILD | BS_GROUPBOX as u32, 20, 128, 392, 186, hwnd, 0, font);
        let du_cl = create_child(0, "STATIC", "Connection:", WS_CHILD | SS_RIGHT, 32, 160, 86, 18, hwnd, 0, font);
        let du_conn_combo = create_child(0, "COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST as u32, 126, 156, 260, 140, hwnd, 0, font);
        let vpns = list_windows_vpn_connections();
        for (i, v) in vpns.iter().enumerate() {
            SendMessageW(du_conn_combo, CB_ADDSTRING, 0, to_wide(v).as_ptr() as isize);
            if v == &draft.dial_up.connection_name {
                SendMessageW(du_conn_combo, CB_SETCURSEL, i, 0);
            }
        }
        let du_ul = create_child(0, "STATIC", "User name:", WS_CHILD | SS_RIGHT, 32, 196, 86, 18, hwnd, 0, font);
        let du_user = create_child(0, "EDIT", &draft.dial_up.username, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 126, 193, 186, 22, hwnd, 0, font);
        let du_pwl = create_child(0, "STATIC", "Password:", WS_CHILD | SS_RIGHT, 32, 230, 86, 18, hwnd, 0, font);
        let du_pass = create_child(0, "EDIT", &draft.dial_up.password, WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32, 126, 227, 186, 22, hwnd, 0, font);
        let du_save_pw = create_child(0, "BUTTON", "Save password", WS_CHILD | BS_AUTOCHECKBOX as u32, 126, 258, 150, 18, hwnd, 0, font);
        SendMessageW(du_save_pw, BM_SETCHECK, if draft.dial_up.save_password { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let du_apply = create_child(0, "BUTTON", "Apply", WS_CHILD | BS_PUSHBUTTON as u32, 316, 278, 78, 24, hwnd, IDC_OP_DU_APPLY, font);

        let du_grp2 = create_child(0, "BUTTON", "Redial options", WS_CHILD | BS_GROUPBOX as u32, 20, 328, 392, 92, hwnd, 0, font);
        let du_al = create_child(0, "STATIC", "Redial attempts (zero if endlessly):", WS_CHILD | SS_RIGHT, 32, 356, 204, 18, hwnd, 0, font);
        let du_attempts = create_child(0, "EDIT", &draft.dial_up.redial_attempts.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 244, 353, 46, 22, hwnd, 0, font);
        let du_at = create_child(0, "STATIC", "times", WS_CHILD, 298, 356, 60, 18, hwnd, 0, font);
        let du_dl = create_child(0, "STATIC", "Time between redial attempts:", WS_CHILD | SS_RIGHT, 32, 386, 204, 18, hwnd, 0, font);
        let du_delay = create_child(0, "EDIT", &draft.dial_up.redial_delay_secs.to_string(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32, 244, 383, 46, 22, hwnd, 0, font);
        let du_dt = create_child(0, "STATIC", "seconds", WS_CHILD, 298, 386, 70, 18, hwnd, 0, font);

        let du_en = if draft.dial_up.enabled { 1 } else { 0 };
        for h in [du_conn_combo, du_user, du_pass, du_save_pw, du_apply, du_attempts, du_delay] {
            EnableWindow(h, du_en);
        }
        panels[7] = vec![
            du_enable, du_grp1, du_cl, du_conn_combo, du_ul, du_user, du_pwl, du_pass,
            du_save_pw, du_apply, du_grp2, du_al, du_attempts, du_at, du_dl, du_delay, du_dt,
        ];

        // ============ TAB 8: Sounds (exact match to tab_8.png) ============
        let snd_grp = create_child(0, "BUTTON", "Select sounds for Velocity events", WS_CHILD | BS_GROUPBOX as u32, 20, 102, 392, 328, hwnd, 0, font);
        let snd_lv = create_child(0, &lv_cls, "", WS_CHILD | WS_BORDER | LVS_REPORT | LVS_SINGLESEL, 32, 124, 368, 254, hwnd, 0, font);
        let ex_snd = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES;
        SendMessageW(snd_lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_snd as usize, ex_snd as isize);
        lv_add_col(snd_lv, 0, "Event", 222);
        lv_add_col(snd_lv, 1, "Sound file", 140);
        let events = [
            ("Download complete", &draft.sounds.download_complete),
            ("Download failed", &draft.sounds.download_failed),
            ("Queue processing started", &draft.sounds.queue_started),
            ("Queue processing stopped/finished", &draft.sounds.queue_stopped),
        ];
        for (i, (label, cfg)) in events.iter().enumerate() {
            lv_insert_row(snd_lv, i as i32, label, -1);
            lv_set_subitem(snd_lv, i as i32, 1, &cfg.file_path, -2);
            set_lv_checked(snd_lv, i, cfg.enabled);
        }
        let snd_browse = create_child(0, "BUTTON", "Browse...", WS_CHILD | BS_PUSHBUTTON as u32, 106, 390, 82, 24, hwnd, IDC_OP_SND_BROWSE, font);
        let snd_play = create_child(0, "BUTTON", "Play", WS_CHILD | BS_PUSHBUTTON as u32, 248, 390, 82, 24, hwnd, IDC_OP_SND_PLAY, font);
        panels[8] = vec![snd_grp, snd_lv, snd_browse, snd_play];

        // Bottom OK / Help buttons (exact IDM placement)
        create_child(0, "BUTTON", "OK", WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 258, 490, 82, 26, hwnd, IDC_OP_OK, font);
        create_child(0, "BUTTON", "Help", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, 348, 490, 80, 26, hwnd, IDC_OP_HELP, font);

        // Show General (index 0) initially
        for h in &panels[0] {
            ShowWindow(*h, SW_SHOW);
        }

        APP.with(|c| {
            c.borrow_mut().as_mut().unwrap().options_win = Some(OptionsWinState {
                hwnd,
                tab_ctrl,
                header_icon,
                header_title,
                draft,
                current_tab: 0,
                panels,
                gen_startup,
                gen_clip,
                gen_browsers_lv,
                ft_ext_edit,
                ft_excl_sites,
                sav_cat_combo,
                sav_cat_exts,
                sav_dir_edit,
                sav_dir_lbl,
                sav_ext_lbl,
                sav_last_chk,
                sav_set_date,
                sav_tmp_edit,
                selected_save_cat: init_cat,
                dl_show_start,
                dl_queue_only,
                dl_show_comp,
                dl_start_while,
                dl_q_later,
                dl_q_batch,
                dl_ign_mod,
                dl_dup_combo,
                dl_ua_edit,
                conn_max_combo,
                conn_ex_lv,
                conn_ex_del,
                conn_ex_edit,
                conn_lim_check,
                conn_lim_mb,
                conn_lim_hr,
                conn_lim_warn,
                prx_browser_err,
                prx_r_none,
                prx_r_sys,
                prx_r_pac,
                prx_pac_edit,
                prx_r_man,
                prx_host,
                prx_port,
                prx_user,
                prx_pass,
                prx_http,
                prx_https,
                prx_ftp,
                prx_adv_btn,
                prx_pasv,
                log_lv,
                log_edit_btn,
                log_rem_btn,
                du_enable,
                du_conn_combo,
                du_user,
                du_pass,
                du_save_pw,
                du_apply,
                du_attempts,
                du_delay,
                snd_lv,
                snd_browse,
                snd_play,
            });
        });

        ShowWindow(hwnd, SW_SHOW);
    }
}

unsafe fn refresh_save_category_ui(ow: &mut OptionsWinState) {
    let cat = ow.selected_save_cat.clone();
    set_window_text(
        ow.sav_ext_lbl,
        &format!("Automatically put in \"{cat}\" category the following file types:"),
    );
    set_window_text(
        ow.sav_dir_lbl,
        &format!("Default download directory for \"{cat}\" category"),
    );
    set_window_text(
        ow.sav_last_chk,
        &format!("Change folder for \"{cat}\" category on last selected"),
    );
    if cat == "General" {
        set_window_text(ow.sav_cat_exts, "The file types that are not listed in any other category");
    } else if let Some(exts) = ow.draft.file_types.category_extensions.get(&cat) {
        set_window_text(ow.sav_cat_exts, &exts.join(" ").to_ascii_uppercase());
    } else {
        set_window_text(ow.sav_cat_exts, "");
    }
    set_window_text(ow.sav_dir_edit, &ow.draft.dir_for_category(&cat).to_string_lossy());
    let rem = *ow.draft.save_to.remember_category_paths.get(&cat).unwrap_or(&true);
    SendMessageW(
        ow.sav_last_chk,
        BM_SETCHECK,
        if rem { BST_CHECKED } else { BST_UNCHECKED } as usize,
        0,
    );
}

unsafe extern "system" fn options_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CTLCOLORSTATIC => {
            // Exact Windows 10/11 ComCtl32 v6 SysTabControl32 interior RGB(249,249,249)!
            // Uses lock-free thread-local TAB_BG_BRUSH so synchronous repaints NEVER double-borrow APP.
            let hdc = wparam as HDC;
            SetBkColor(hdc, rgb(249, 249, 249));
            SetTextColor(hdc, rgb(20, 20, 20));
            TAB_BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam as *const NMHDR);
            if hdr.idFrom == IDC_OP_TAB && hdr.code == TCN_SELCHANGE {
                // Extract all handles and update current_tab BEFORE calling ShowWindow/SetWindowTextW!
                let switch_data = APP.with(|c| {
                    let mut opt = c.borrow_mut();
                    let a = opt.as_mut()?;
                    let icons = a.icons.opt_icons;
                    let ow = a.options_win.as_mut()?;
                    let tab_ctrl = ow.tab_ctrl;
                    let old_tab = ow.current_tab as usize;
                    let old_panel = ow.panels[old_tab].clone();
                    let header_title = ow.header_title;
                    let header_icon = ow.header_icon;
                    Some((tab_ctrl, old_tab, old_panel, ow.panels.clone(), header_title, header_icon, icons))
                });
                if let Some((tab_ctrl, old_tab, old_panel, all_panels, header_title, header_icon, icons)) = switch_data {
                    let new_tab = (SendMessageW(tab_ctrl, TCM_GETCURSEL, 0, 0) as usize).min(8);
                    if new_tab != old_tab {
                        for h in &old_panel {
                            ShowWindow(*h, SW_HIDE);
                        }
                        for h in &all_panels[new_tab] {
                            ShowWindow(*h, SW_SHOW);
                        }
                        set_window_text(header_title, HEADER_TITLES[new_tab]);
                        SendMessageW(header_icon, STM_SETICON, icons[new_tab] as usize, 0);
                        APP.with(|c| {
                            if let Some(ow) = c.borrow_mut().as_mut().and_then(|a| a.options_win.as_mut()) {
                                ow.current_tab = new_tab as i32;
                            }
                        });
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let code = (wparam >> 16) & 0xFFFF;
            match id {
                // --- Tab 0: General ---
                IDC_OP_GEN_RESTART => {
                    let _ = sync_embedded_extension();
                    open_extension_setup_window(hwnd);
                }
                IDC_OP_GEN_ADD_BR => {
                    if let Some(name) = prompt_single_text(hwnd, "Add Browser", "Browser executable or name:", "") {
                        let trimmed = name.trim().to_string();
                        if !trimmed.is_empty() {
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    let idx = ow.draft.general.captured_browsers.len();
                                    ow.draft.general.captured_browsers.push((trimmed.clone(), true));
                                    lv_insert_row(ow.gen_browsers_lv, idx as i32, &trimmed, -1);
                                    set_lv_checked(ow.gen_browsers_lv, idx, true);
                                }
                            });
                        }
                    }
                }
                IDC_OP_GEN_KEYS => {
                    let (prev, force) = APP.with(|c| {
                        let opt = c.borrow();
                        let g = &opt.as_ref().unwrap().options_win.as_ref().unwrap().draft.general;
                        (g.prevent_keys.clone(), g.force_keys.clone())
                    });
                    if let Some(np) = prompt_single_text(hwnd, "Customize Keys", "Prevent downloading key (e.g. Alt, Ctrl, Shift):", &prev) {
                        if let Some(nf) = prompt_single_text(hwnd, "Customize Keys", "Force downloading key (e.g. Ins, Alt):", &force) {
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    ow.draft.general.prevent_keys = np.trim().to_string();
                                    ow.draft.general.force_keys = nf.trim().to_string();
                                }
                            });
                        }
                    }
                }
                IDC_OP_GEN_CTX => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Browser context menu items are active in Chrome & Edge:\n• Download with Velocity\n• Download all links with Velocity\n\nLive-synced via http://127.0.0.1:17420/config").as_ptr(),
                        to_wide("Browser Context Menu").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_OP_GEN_PANEL => {
                    let cur = APP.with(|c| {
                        c.borrow().as_ref().unwrap().options_win.as_ref().unwrap().draft.general.panel_min_kb.to_string()
                    });
                    if let Some(v) = prompt_single_text(hwnd, "Download Panels", "Minimum media size in KB (0 = disable floating panel):", &cur) {
                        if let Ok(kb) = v.trim().parse::<u32>() {
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    ow.draft.general.panel_enabled = kb > 0;
                                    ow.draft.general.panel_min_kb = if kb > 0 { kb } else { 100 };
                                }
                            });
                        }
                    }
                }

                // --- Tab 1: File types ---
                IDC_OP_FT_DEF_EXT => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            set_window_text(ow.ft_ext_edit, DEFAULT_CAPTURE_EXTENSIONS);
                        }
                    });
                }
                IDC_OP_FT_DEF_SITES => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            set_window_text(ow.ft_excl_sites, DEFAULT_EXCLUDED_SITES);
                        }
                    });
                }
                IDC_OP_FT_EDIT_ADDR => {
                    let cur = APP.with(|c| {
                        c.borrow().as_ref().unwrap().options_win.as_ref().unwrap().draft.file_types.excluded_addresses.join(" ")
                    });
                    if let Some(v) = prompt_single_text(hwnd, "Excluded Addresses", "URL prefixes separated by spaces:", &cur) {
                        APP.with(|c| {
                            if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                ow.draft.file_types.excluded_addresses = v
                                    .split_whitespace()
                                    .map(|s| s.to_string())
                                    .collect();
                            }
                        });
                    }
                }

                // --- Tab 2: Save to ---
                IDC_OP_SAV_CAT if code == CBN_SELCHANGE as usize => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            let old = ow.selected_save_cat.clone();
                            ow.draft.save_to.category_dirs.insert(old.clone(), PathBuf::from(get_window_text(ow.sav_dir_edit)));
                            ow.draft.save_to.remember_category_paths.insert(old, SendMessageW(ow.sav_last_chk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize);
                            let idx = SendMessageW(ow.sav_cat_combo, CB_GETCURSEL, 0, 0) as usize;
                            if let Some(cat) = ow.draft.all_categories().get(idx).cloned() {
                                ow.selected_save_cat = cat;
                                refresh_save_category_ui(ow);
                            }
                        }
                    });
                }
                IDC_OP_SAV_NEW => {
                    if let Some(name) = prompt_single_text(hwnd, "New Category", "Enter category name:", "") {
                        let t = name.trim().to_string();
                        if !t.is_empty() {
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    if !ow.draft.all_categories().iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                                        ow.draft.custom_categories.push(t.clone());
                                    }
                                    ow.selected_save_cat = t.clone();
                                    SendMessageW(ow.sav_cat_combo, CB_RESETCONTENT, 0, 0);
                                    let cats = ow.draft.all_categories();
                                    let mut sel = 0usize;
                                    for (i, cn) in cats.iter().enumerate() {
                                        SendMessageW(ow.sav_cat_combo, CB_ADDSTRING, 0, to_wide(cn).as_ptr() as isize);
                                        if cn == &t { sel = i; }
                                    }
                                    SendMessageW(ow.sav_cat_combo, CB_SETCURSEL, sel, 0);
                                    refresh_save_category_ui(ow);
                                }
                            });
                        }
                    }
                }
                IDC_OP_SAV_EDIT => {
                    let (cat, exts) = APP.with(|c| {
                        let opt = c.borrow();
                        let ow = opt.as_ref().unwrap().options_win.as_ref().unwrap();
                        let cat = ow.selected_save_cat.clone();
                        let ex = ow.draft.file_types.category_extensions.get(&cat).map(|v| v.join(" ")).unwrap_or_default();
                        (cat, ex)
                    });
                    if cat == "General" {
                        MessageBoxW(hwnd, to_wide("The 'General' category collects all extensions not listed in other categories.").as_ptr(), to_wide("Edit Category").as_ptr(), MB_OK | MB_ICONINFORMATION);
                    } else if let Some(new_exts) = prompt_single_text(hwnd, &format!("Edit {cat} Extensions"), "Extensions separated by spaces:", &exts) {
                        APP.with(|c| {
                            if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                let vec: Vec<String> = new_exts.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
                                ow.draft.file_types.category_extensions.insert(cat, vec);
                                refresh_save_category_ui(ow);
                            }
                        });
                    }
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

                // --- Tab 3: Downloads ---
                IDC_OP_DL_SHOW_START => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow().as_ref().and_then(|a| a.options_win.as_ref()) {
                            let show = SendMessageW(ow.dl_show_start, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            EnableWindow(ow.dl_queue_only, if show { 0 } else { 1 });
                        }
                    });
                }
                IDC_OP_DL_PROG_EDIT => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Download progress dialog shows:\n• Live URL & Status\n• File size, Downloaded %, Transfer rate, Time left\n• Resume capability\n• Multi-connection segment progress bar & table").as_ptr(),
                        to_wide("Customize Download Progress Dialog").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                IDC_OP_DL_VIRUS_EDIT => {
                    let cur_exe = APP.with(|c| {
                        c.borrow().as_ref().unwrap().options_win.as_ref().unwrap().draft.downloads.virus_scanner_path.clone()
                    });
                    if let Some(path) = rfd::FileDialog::new().set_file_name(&cur_exe).pick_file() {
                        if let Some(params) = prompt_single_text(hwnd, "Virus Scanner Parameters", "Command-line arguments (%1 = file path):", "%1") {
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    ow.draft.downloads.virus_check_enabled = true;
                                    ow.draft.downloads.virus_scanner_path = path.to_string_lossy().to_string();
                                    ow.draft.downloads.virus_scanner_params = params;
                                }
                            });
                        }
                    }
                }

                // --- Tab 4: Connection ---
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
                    if let Some(srv) = prompt_single_text(
                        hwnd,
                        if id == IDC_OP_EX_EDIT { "Edit Server Exception" } else { "New Server Exception" },
                        "Server domain (e.g. example.com):",
                        def_srv,
                    ) {
                        if let Some(num_s) = prompt_single_text(hwnd, "Max Connections", "Maximum connections (1-32):", &def_num) {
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

                // --- Tab 5: Proxy / Socks ---
                IDC_OP_PRX_GETSYS => {
                    let (en, host, port, pac) = read_windows_system_proxy();
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            set_window_text(ow.prx_host, &host);
                            set_window_text(ow.prx_port, &port);
                            set_window_text(ow.prx_pac_edit, &pac);
                        }
                    });
                    let msg = if en {
                        format!("Loaded Windows proxy: {host}:{port}")
                    } else if !pac.is_empty() {
                        format!("Loaded PAC script: {pac}")
                    } else {
                        "No system proxy is currently enabled in Windows.".to_string()
                    };
                    MessageBoxW(hwnd, to_wide(&msg).as_ptr(), to_wide("System Proxy").as_ptr(), MB_OK | MB_ICONINFORMATION);
                }
                IDC_OP_PRX_RNONE | IDC_OP_PRX_RSYS | IDC_OP_PRX_RPAC | IDC_OP_PRX_RMAN => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow().as_ref().and_then(|a| a.options_win.as_ref()) {
                            let is_pac = if id == IDC_OP_PRX_RPAC { 1 } else { 0 };
                            let is_man = if id == IDC_OP_PRX_RMAN { 1 } else { 0 };
                            EnableWindow(ow.prx_pac_edit, is_pac);
                            for h in [ow.prx_host, ow.prx_port, ow.prx_user, ow.prx_pass, ow.prx_http, ow.prx_https, ow.prx_ftp, ow.prx_adv_btn] {
                                EnableWindow(h, is_man);
                            }
                        }
                    });
                }
                IDC_OP_PRX_ADV => {
                    let (sh, sp, np) = APP.with(|c| {
                        let opt = c.borrow();
                        let p = &opt.as_ref().unwrap().options_win.as_ref().unwrap().draft.proxy;
                        (p.socks_host.clone(), p.socks_port.clone(), p.no_proxy_for.clone())
                    });
                    if let Some(nsh) = prompt_single_text(hwnd, "Advanced / Socks", "SOCKS5 host (leave empty to disable SOCKS):", &sh) {
                        if let Some(nsp) = prompt_single_text(hwnd, "SOCKS Port", "SOCKS5 port:", &sp) {
                            if let Some(nnp) = prompt_single_text(hwnd, "No Proxy For", "Bypass proxy for hosts (space separated):", &np) {
                                APP.with(|c| {
                                    if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                        ow.draft.proxy.use_socks = !nsh.trim().is_empty();
                                        ow.draft.proxy.socks_host = nsh.trim().to_string();
                                        ow.draft.proxy.socks_port = nsp.trim().to_string();
                                        ow.draft.proxy.no_proxy_for = nnp.trim().to_string();
                                    }
                                });
                            }
                        }
                    }
                }

                // --- Tab 6: Sites Logins ---
                IDC_OP_LOG_NEW | IDC_OP_LOG_EDIT => {
                    let existing = if id == IDC_OP_LOG_EDIT {
                        APP.with(|c| {
                            let opt = c.borrow();
                            let ow = opt.as_ref()?.options_win.as_ref()?;
                            let idx = SendMessageW(ow.log_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                            if idx >= 0 {
                                ow.draft.site_logins.get(idx as usize).map(|l| (idx as usize, l.site.clone(), l.username.clone(), l.password.clone()))
                            } else {
                                None
                            }
                        })
                    } else {
                        None
                    };
                    if id == IDC_OP_LOG_EDIT && existing.is_none() {
                        return 0;
                    }
                    let d_site = existing.as_ref().map(|x| x.1.as_str()).unwrap_or("");
                    let d_user = existing.as_ref().map(|x| x.2.as_str()).unwrap_or("");
                    let d_pass = existing.as_ref().map(|x| x.3.as_str()).unwrap_or("");
                    if let Some(site) = prompt_single_text(hwnd, if id == IDC_OP_LOG_EDIT { "Edit Site Login" } else { "New Site Login" }, "Site / path (e.g. https://example.com):", d_site) {
                        if !site.trim().is_empty() {
                            if let Some(user) = prompt_single_text(hwnd, "Site Login", "User name:", d_user) {
                                if let Some(pass) = prompt_single_text(hwnd, "Site Login", "Password:", d_pass) {
                                    let entry = SiteLogin { site: site.trim().to_string(), username: user, password: pass };
                                    APP.with(|c| {
                                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                            if let Some((idx, _, _, _)) = existing {
                                                if let Some(slot) = ow.draft.site_logins.get_mut(idx) { *slot = entry; }
                                            } else {
                                                ow.draft.site_logins.push(entry);
                                            }
                                            SendMessageW(ow.log_lv, LVM_DELETEALLITEMS, 0, 0);
                                            for (i, lg) in ow.draft.site_logins.iter().enumerate() {
                                                lv_insert_row(ow.log_lv, i as i32, &lg.site, -1);
                                                lv_set_subitem(ow.log_lv, i as i32, 1, &lg.username, -2);
                                                lv_set_subitem(ow.log_lv, i as i32, 2, "********", -2);
                                            }
                                        }
                                    });
                                }
                            }
                        }
                    }
                }
                IDC_OP_LOG_REM => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                            let idx = SendMessageW(ow.log_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                            if idx >= 0 && (idx as usize) < ow.draft.site_logins.len() {
                                ow.draft.site_logins.remove(idx as usize);
                                SendMessageW(ow.log_lv, LVM_DELETEALLITEMS, 0, 0);
                                for (i, lg) in ow.draft.site_logins.iter().enumerate() {
                                    lv_insert_row(ow.log_lv, i as i32, &lg.site, -1);
                                    lv_set_subitem(ow.log_lv, i as i32, 1, &lg.username, -2);
                                    lv_set_subitem(ow.log_lv, i as i32, 2, "********", -2);
                                }
                            }
                        }
                    });
                }

                // --- Tab 7: Dial Up / VPN ---
                IDC_OP_DU_ENABLE => {
                    APP.with(|c| {
                        if let Some(ow) = c.borrow().as_ref().and_then(|a| a.options_win.as_ref()) {
                            let en = if SendMessageW(ow.du_enable, BM_GETCHECK, 0, 0) == BST_CHECKED as isize { 1 } else { 0 };
                            for h in [ow.du_conn_combo, ow.du_user, ow.du_pass, ow.du_save_pw, ow.du_apply, ow.du_attempts, ow.du_delay] {
                                EnableWindow(h, en);
                            }
                        }
                    });
                }
                IDC_OP_DU_APPLY => {
                    MessageBoxW(hwnd, to_wide("Dial Up / VPN connection settings applied.").as_ptr(), to_wide("Dial Up / VPN").as_ptr(), MB_OK | MB_ICONINFORMATION);
                }

                // --- Tab 8: Sounds ---
                IDC_OP_SND_BROWSE => {
                    let sel = APP.with(|c| {
                        let opt = c.borrow();
                        let ow = opt.as_ref()?.options_win.as_ref()?;
                        let idx = SendMessageW(ow.snd_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                        if idx >= 0 { Some(idx as usize) } else { Some(0) }
                    });
                    if let Some(idx) = sel {
                        if let Some(file) = rfd::FileDialog::new().add_filter("WAV Audio", &["wav"]).pick_file() {
                            let p = file.to_string_lossy().to_string();
                            APP.with(|c| {
                                if let Some(ow) = c.borrow_mut().as_mut().unwrap().options_win.as_mut() {
                                    match idx {
                                        0 => ow.draft.sounds.download_complete.file_path = p.clone(),
                                        1 => ow.draft.sounds.download_failed.file_path = p.clone(),
                                        2 => ow.draft.sounds.queue_started.file_path = p.clone(),
                                        3 => ow.draft.sounds.queue_stopped.file_path = p.clone(),
                                        _ => {}
                                    }
                                    lv_set_subitem(ow.snd_lv, idx as i32, 1, &p, -2);
                                    set_lv_checked(ow.snd_lv, idx, true);
                                }
                            });
                        }
                    }
                }
                IDC_OP_SND_PLAY => {
                    let path = APP.with(|c| {
                        let opt = c.borrow();
                        let ow = opt.as_ref()?.options_win.as_ref()?;
                        let idx = SendMessageW(ow.snd_lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32;
                        let p = match idx {
                            1 => &ow.draft.sounds.download_failed.file_path,
                            2 => &ow.draft.sounds.queue_started.file_path,
                            3 => &ow.draft.sounds.queue_stopped.file_path,
                            _ => &ow.draft.sounds.download_complete.file_path,
                        };
                        Some(p.clone())
                    });
                    if let Some(p) = path {
                        play_wav_sound(&p);
                    }
                }

                IDC_OP_HELP => {
                    MessageBoxW(
                        hwnd,
                        to_wide("Velocity Configuration mirrors all 9 IDM settings tabs.\n\n• General: Startup, clipboard, browsers, keys\n• File types: Auto-capture extensions & exclusions\n• Save to: Category folders & temp directory\n• Downloads: Dialogs, duplicates, UA, virus scanner\n• Connection: 16 parallel connections & download limits\n• Proxy / Socks: System, PAC, manual HTTP/SOCKS5\n• Sites Logins: Per-site HTTP Basic Auth\n• Dial Up / VPN: Windows VPN & redial options\n• Sounds: WAV event notifications").as_ptr(),
                        to_wide("Velocity Help").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }

                IDC_OP_OK => {
                    APP.with(|c| {
                        let mut opt = c.borrow_mut();
                        let a = opt.as_mut().unwrap();
                        if let Some(mut ow) = a.options_win.take() {
                            // General
                            ow.draft.general.launch_on_startup = SendMessageW(ow.gen_startup, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.general.auto_clipboard_download = SendMessageW(ow.gen_clip, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            for i in 0..ow.draft.general.captured_browsers.len() {
                                ow.draft.general.captured_browsers[i].1 = is_lv_checked(ow.gen_browsers_lv, i);
                            }

                            // File types
                            ow.draft.file_types.capture_extensions = get_window_text(ow.ft_ext_edit);
                            ow.draft.file_types.excluded_sites = get_window_text(ow.ft_excl_sites);

                            // Save to
                            let cur_cat = ow.selected_save_cat.clone();
                            ow.draft.save_to.category_dirs.insert(cur_cat.clone(), PathBuf::from(get_window_text(ow.sav_dir_edit)));
                            ow.draft.save_to.remember_category_paths.insert(cur_cat, SendMessageW(ow.sav_last_chk, BM_GETCHECK, 0, 0) == BST_CHECKED as isize);
                            ow.draft.save_to.set_server_file_date = SendMessageW(ow.sav_set_date, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.save_to.temp_dir = PathBuf::from(get_window_text(ow.sav_tmp_edit));

                            // Downloads
                            ow.draft.downloads.show_start_dialog = SendMessageW(ow.dl_show_start, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.add_to_queue_only = SendMessageW(ow.dl_queue_only, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.show_complete_dialog = SendMessageW(ow.dl_show_comp, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.start_while_info_shown = SendMessageW(ow.dl_start_while, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.show_queue_on_later = SendMessageW(ow.dl_q_later, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.show_queue_on_batch = SendMessageW(ow.dl_q_batch, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.ignore_mod_time_on_resume = SendMessageW(ow.dl_ign_mod, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.downloads.duplicate_action = match SendMessageW(ow.dl_dup_combo, CB_GETCURSEL, 0, 0) {
                                1 => DuplicateAction::AutoRename,
                                2 => DuplicateAction::Overwrite,
                                _ => DuplicateAction::Ask,
                            };
                            ow.draft.downloads.manual_user_agent = get_window_text(ow.dl_ua_edit);

                            // Connection
                            let c_opts = [1u32, 2, 4, 8, 16, 24, 32];
                            let ci = SendMessageW(ow.conn_max_combo, CB_GETCURSEL, 0, 0) as usize;
                            ow.draft.connection.default_max_conn = *c_opts.get(ci).unwrap_or(&16);
                            ow.draft.connection.download_limits_enabled = SendMessageW(ow.conn_lim_check, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            if let Ok(v) = get_window_text(ow.conn_lim_mb).trim().parse::<u64>() {
                                ow.draft.connection.limit_mb = v.max(1);
                            }
                            if let Ok(v) = get_window_text(ow.conn_lim_hr).trim().parse::<u32>() {
                                ow.draft.connection.limit_hours = v.max(1);
                            }
                            ow.draft.connection.show_limit_warning = SendMessageW(ow.conn_lim_warn, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;

                            // Proxy / Socks
                            ow.draft.proxy.use_browser_proxy_on_error = SendMessageW(ow.prx_browser_err, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.proxy.mode = if SendMessageW(ow.prx_r_sys, BM_GETCHECK, 0, 0) == BST_CHECKED as isize {
                                ProxyMode::System
                            } else if SendMessageW(ow.prx_r_pac, BM_GETCHECK, 0, 0) == BST_CHECKED as isize {
                                ProxyMode::AutoScript
                            } else if SendMessageW(ow.prx_r_man, BM_GETCHECK, 0, 0) == BST_CHECKED as isize {
                                ProxyMode::Manual
                            } else {
                                ProxyMode::None
                            };
                            ow.draft.proxy.pac_url = get_window_text(ow.prx_pac_edit);
                            ow.draft.proxy.host = get_window_text(ow.prx_host);
                            ow.draft.proxy.port = get_window_text(ow.prx_port);
                            ow.draft.proxy.username = get_window_text(ow.prx_user);
                            ow.draft.proxy.password = get_window_text(ow.prx_pass);
                            ow.draft.proxy.use_http = SendMessageW(ow.prx_http, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.proxy.use_https = SendMessageW(ow.prx_https, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.proxy.use_ftp = SendMessageW(ow.prx_ftp, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            ow.draft.proxy.ftp_pasv = SendMessageW(ow.prx_pasv, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;

                            // Dial Up / VPN
                            ow.draft.dial_up.enabled = SendMessageW(ow.du_enable, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            let conn_name = get_window_text(ow.du_conn_combo);
                            if !conn_name.is_empty() {
                                ow.draft.dial_up.connection_name = conn_name;
                            }
                            ow.draft.dial_up.username = get_window_text(ow.du_user);
                            ow.draft.dial_up.password = get_window_text(ow.du_pass);
                            ow.draft.dial_up.save_password = SendMessageW(ow.du_save_pw, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                            if let Ok(v) = get_window_text(ow.du_attempts).trim().parse::<u32>() {
                                ow.draft.dial_up.redial_attempts = v;
                            }
                            if let Ok(v) = get_window_text(ow.du_delay).trim().parse::<u32>() {
                                ow.draft.dial_up.redial_delay_secs = v.max(1);
                            }

                            // Sounds
                            ow.draft.sounds.download_complete.enabled = is_lv_checked(ow.snd_lv, 0);
                            ow.draft.sounds.download_failed.enabled = is_lv_checked(ow.snd_lv, 1);
                            ow.draft.sounds.queue_started.enabled = is_lv_checked(ow.snd_lv, 2);
                            ow.draft.sounds.queue_stopped.enabled = is_lv_checked(ow.snd_lv, 3);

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
