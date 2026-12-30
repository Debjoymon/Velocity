use crate::model::{format_eta, format_rate, format_size, DownloadStatus, ShutdownMode};
use crate::storage::{
    is_extension_installed_in_browser, open_file, open_folder, play_wav_sound,
    run_completion_power_action, run_virus_scanner, set_prevent_system_sleep,
};
use crate::ui::download_info_win::{open_download_info_window, update_download_info_probe};
use crate::ui::extra_wins::{
    handle_browser_refresh_capture, handle_update_event, open_add_url_window,
    open_batch_links_window, open_complete_window, open_extension_setup_window,
    open_properties_window, open_refresh_address_window, open_scheduler_window,
    open_speed_limiter_window, open_updater_window,
};
use crate::ui::options_win::open_options_window;
use crate::ui::progress_win::{open_progress_window, refresh_progress_window};
use crate::ui::raster::win32::{
    FILE_ICON_QUEUE, TV_ICON_COMPRESSED, TV_ICON_DOCUMENTS, TV_ICON_FINISHED, TV_ICON_FOLDER,
    TV_ICON_GRABBER, TV_ICON_MUSIC, TV_ICON_PROGRAMS, TV_ICON_QUEUES, TV_ICON_UNFINISHED,
    TV_ICON_VIDEO,
};
use crate::ui::raster::{file_icon_kind_for, ALL_TOOLBAR_ICONS, ToolbarIcon};
use crate::ui::state::{SidebarFilter, SortColumn, APP, BG_BRUSH};
use crate::ui::win32_util::{
    bring_window_to_front, center_rect, create_child, draw_rect_border, fill_solid, get_hinstance,
    get_window_text, lv_add_col, lv_insert_row, lv_set_subitem, rgb, sanitize_filename_basename,
    set_window_text, to_wide, tv_insert,
};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use uuid::Uuid;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
    HDC, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::{
    HTREEITEM, LVITEMW, LVN_COLUMNCLICK, LVN_ITEMCHANGED, LVM_DELETEALLITEMS, LVM_GETITEMCOUNT,
    LVM_GETNEXTITEM, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST,
    LVM_SETITEMSTATE, LVNI_SELECTED, LVSIL_SMALL, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_EX_GRIDLINES, LVS_EX_SUBITEMIMAGES, LVS_REPORT, LVS_SHOWSELALWAYS, NMLISTVIEW, NMHDR,
    NMTREEVIEWW, NM_DBLCLK, NM_RCLICK, TVE_EXPAND, TVGN_CARET, TVM_EXPAND, TVM_SELECTITEM,
    TVM_SETIMAGELIST, TVM_SETITEMHEIGHT, TVN_SELCHANGEDW, TVSIL_NORMAL, TVS_HASBUTTONS,
    TVS_HASLINES, TVS_LINESATROOT, TVS_SHOWSELALWAYS, WC_LISTVIEWW, WC_TREEVIEWW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuItem, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DrawIconEx, GetClientRect, GetCursorPos, LoadCursorW, MessageBoxW, MoveWindow,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SendMessageW,
    SetForegroundWindow, SetMenu, SetTimer, ShowWindow, TrackPopupMenu, CS_HREDRAW, CS_VREDRAW,
    DI_NORMAL, HICON, ICON_BIG, ICON_SMALL, IDC_ARROW, MB_ICONINFORMATION, MB_OK, MF_BYCOMMAND,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MINMAXINFO, SW_HIDE, SW_SHOW,
    TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_CTLCOLORSTATIC,
    WM_DESTROY, WM_ENDSESSION, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NOTIFY, WM_NULL, WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONUP,
    WM_SETICON, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

#[link(name = "user32")]
extern "system" {
    fn IsIconic(hwnd: HWND) -> i32;
    fn IsWindowVisible(hwnd: HWND) -> i32;
    fn GetKeyState(n_virt_key: i32) -> i16;
    fn SetMenuDefaultItem(
        hmenu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
        u_item: u32,
        f_by_pos: u32,
    ) -> i32;
}

#[repr(C)]
struct NMLVKEYDOWN {
    hdr: NMHDR,
    w_vkey: u16,
    flags: u32,
}

const LVN_KEYDOWN: u32 = (-155i32) as u32;
const LVIS_SELECTED: u32 = 0x0002;
const EM_SETCUEBANNER: u32 = 0x1501;
const EN_CHANGE: usize = 0x0300;
const ES_AUTOHSCROLL: u32 = 0x0080;
const SS_RIGHT: u32 = 0x0002;
const SS_NOTIFY: u32 = 0x0100;
const BS_PUSHBUTTON: u32 = 0x0000;

thread_local! {
    static STATUS_BADGE_HWND: std::cell::Cell<HWND> = const { std::cell::Cell::new(null_mut()) };
}

pub const WM_TRAYICON: u32 = 0x8064; // WM_APP + 100
pub const WM_SHOW_EXISTING: u32 = 0x8065; // WM_APP + 101
const TRAY_ICON_ID: u32 = 1;
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_SETREDRAW: u32 = 0x000B;

#[inline]
fn get_x_lparam(lp: LPARAM) -> i32 {
    (lp & 0xFFFF) as u16 as i16 as i32
}

#[inline]
fn get_y_lparam(lp: LPARAM) -> i32 {
    ((lp >> 16) & 0xFFFF) as u16 as i16 as i32
}

// Menu & Control IDs
const ID_FILE_ADD_URL: usize = 1001;
const ID_FILE_EXPORT: usize = 1002;
const ID_FILE_EXIT: usize = 1003;
const ID_FILE_INSTALL_EXT: usize = 1004;
const ID_ITEM_RESUME: usize = 1010;
const ID_ITEM_STOP: usize = 1011;
const ID_ITEM_REMOVE: usize = 1012;
const ID_ITEM_REMOVE_FILE: usize = 1013;
const ID_ITEM_OPEN: usize = 1014;
const ID_ITEM_OPEN_FOLDER: usize = 1015;
const ID_ITEM_PROGRESS: usize = 1016;
const ID_ITEM_REDOWNLOAD: usize = 1017;
const ID_ITEM_COPY_URL: usize = 1018;
const ID_ITEM_REFRESH_ADDR: usize = 1019;
const ID_DL_STOP_ALL: usize = 1020;
const ID_DL_DEL_COMPLETED: usize = 1021;
const ID_DL_SCHEDULER: usize = 1022;
const ID_DL_START_MAIN_Q: usize = 1023;
const ID_DL_STOP_MAIN_Q: usize = 1024;
const ID_DL_START_SYNC_Q: usize = 1025;
const ID_DL_STOP_SYNC_Q: usize = 1026;
const ID_DL_OPTIONS: usize = 1027;
const ID_ITEM_PROPERTIES: usize = 1028;
const ID_DL_SL_TOGGLE: usize = 1029;
const ID_VIEW_TOGGLE_CAT: usize = 1030;
const ID_VIEW_SHOW_CAT: usize = 1031;
const ID_VIEW_SORT_NAME: usize = 1032;
const ID_VIEW_SORT_SIZE: usize = 1033;
const ID_VIEW_SORT_STATUS: usize = 1034;
const ID_DL_SL_SETTINGS: usize = 1035;
pub const ID_VIEW_SEARCH: usize = 1036;
const ID_HELP_ABOUT: usize = 1040;
const ID_HELP_TELL_FRIEND: usize = 1041;
const ID_HELP_CHECK_UPDATE: usize = 1042;
const ID_REG_INFO: usize = 1050;
const ID_TRAY_OPEN: usize = 1060;
const ID_TRAY_EXIT: usize = 1061;

const IDC_TOOLBAR: usize = 2001;
const IDC_CAT_CLOSE: usize = 2002;
const IDC_TREE: usize = 2003;
const IDC_LIST: usize = 2004;
const IDC_SEARCH_EDIT: usize = 2005;
const IDC_SEARCH_CLEAR: usize = 2006;
const IDC_STATUS_BADGE: usize = 2007;

const TIMER_TICK: usize = 1;

// Toolbar button specs matching Screenshot #1
struct TbBtn {
    icon: ToolbarIcon,
    label: &'static str,
    width: i32,
    has_dropdown: bool,
}

const TB_BTNS: [TbBtn; 11] = [
    TbBtn { icon: ToolbarIcon::AddUrl, label: "Add URL", width: 68, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::Resume, label: "Resume", width: 66, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::Stop, label: "Stop", width: 58, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::StopAll, label: "Stop All", width: 66, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::Delete, label: "Delete", width: 60, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::DeleteCompleted, label: "Delete Co...", width: 82, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::Options, label: "Options", width: 68, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::Scheduler, label: "Scheduler", width: 74, has_dropdown: false },
    TbBtn { icon: ToolbarIcon::StartQueue, label: "Start Qu...", width: 82, has_dropdown: true },
    TbBtn { icon: ToolbarIcon::StopQueue, label: "Stop Qu...", width: 82, has_dropdown: true },
    TbBtn { icon: ToolbarIcon::TellAFriend, label: "Tell a Friend", width: 88, has_dropdown: false },
];

fn tb_rect(idx: usize) -> RECT {
    let mut x = 6;
    for b in TB_BTNS.iter().take(idx) {
        x += b.width + 2;
    }
    RECT {
        left: x,
        top: 3,
        right: x + TB_BTNS[idx].width,
        bottom: 75,
    }
}

fn tb_hit(px: i32, py: i32) -> i32 {
    for i in 0..TB_BTNS.len() {
        let r = tb_rect(i);
        if px >= r.left && px < r.right && py >= r.top && py < r.bottom {
            return i as i32;
        }
    }
    -1
}

// Tree item filter mapping via lParam
fn param_to_filter(param: isize) -> SidebarFilter {
    match param {
        0 => SidebarFilter::All,
        1 => SidebarFilter::Category("Compressed".into()),
        2 => SidebarFilter::Category("Documents".into()),
        3 => SidebarFilter::Category("Music".into()),
        4 => SidebarFilter::Category("Programs".into()),
        5 => SidebarFilter::Category("Video".into()),
        10 => SidebarFilter::Unfinished,
        11 => SidebarFilter::UnfinishedCategory("Compressed".into()),
        12 => SidebarFilter::UnfinishedCategory("Documents".into()),
        13 => SidebarFilter::UnfinishedCategory("Music".into()),
        14 => SidebarFilter::UnfinishedCategory("Programs".into()),
        15 => SidebarFilter::UnfinishedCategory("Video".into()),
        20 => SidebarFilter::Finished,
        21 => SidebarFilter::FinishedCategory("Compressed".into()),
        22 => SidebarFilter::FinishedCategory("Documents".into()),
        23 => SidebarFilter::FinishedCategory("Music".into()),
        24 => SidebarFilter::FinishedCategory("Programs".into()),
        25 => SidebarFilter::FinishedCategory("Video".into()),
        30 => SidebarFilter::Grabber,
        40 => SidebarFilter::Queue("Main Download Queue".into()),
        41 => SidebarFilter::Queue("Synchronization Queue".into()),
        _ => SidebarFilter::All,
    }
}

fn write_wide_buf(dst: &mut [u16], text: &str) {
    for slot in dst.iter_mut() {
        *slot = 0;
    }
    if dst.is_empty() {
        return;
    }
    let max_len = dst.len() - 1;
    for (i, ch) in text.encode_utf16().take(max_len).enumerate() {
        dst[i] = ch;
    }
}

unsafe fn add_tray_icon(hwnd: HWND, hicon: HICON, tip: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = hicon;
    write_wide_buf(&mut nid.szTip, tip);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn update_tray_tip(hwnd: HWND, tip: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_TIP;
    write_wide_buf(&mut nid.szTip, tip);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn show_tray_balloon(hwnd: HWND, title: &str, body: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO;
    write_wide_buf(&mut nid.szInfoTitle, title);
    write_wide_buf(&mut nid.szInfo, body);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

pub fn notify_update_available(hwnd: HWND, msg: &str) {
    unsafe {
        show_tray_balloon(hwnd, "Velocity Update Available", msg);
    }
}

pub fn create_main_window(start_minimized: bool) -> HWND {
    let hinst = get_hinstance();
    let cls_main = to_wide("VelocityMainWnd");
    let cls_tb = to_wide("VelocityToolbar");
    let cls_x = to_wide("VelocityFlatClose");

    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(flat_close_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_x.as_ptr(),
            hIconSm: null_mut(),
        });

        let wc_tb = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(toolbar_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_tb.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc_tb);

        let bg_brush = CreateSolidBrush(rgb(240, 240, 240));
        let wc_main = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: bg_brush,
            lpszMenuName: null(),
            lpszClassName: cls_main.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc_main);

        let (win_w, win_h) = APP.with(|cell| {
            let opt = cell.borrow();
            let app = opt.as_ref().unwrap();
            (
                app.settings.general.main_win_w.clamp(900, 1800),
                app.settings.general.main_win_h.clamp(480, 1000),
            )
        });
        let (wx, wy) = center_rect(win_w, win_h);
        let title = to_wide("Velocity 1.0");
        let hwnd = CreateWindowExW(
            0,
            cls_main.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            wx,
            wy,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );

        let menu = build_main_menu();
        SetMenu(hwnd, menu);

        let (font_ui, font_small, app_big, app_small, tree_iml, file_iml) = APP.with(|cell| {
            let mut opt = cell.borrow_mut();
            let app = opt.as_mut().unwrap();
            app.main_hwnd = hwnd;
            app.main_menu_hwnd = menu;
            (
                app.font_ui,
                app.font_small,
                app.icons.app_icon_big,
                app.icons.app_icon_small,
                app.icons.tree_iml,
                app.icons.file_iml,
            )
        });

        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, app_big as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, app_small as isize);

        // Double-buffered crisp toolbar
        let tb = CreateWindowExW(
            0,
            cls_tb.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            win_w,
            78,
            hwnd,
            IDC_TOOLBAR as _,
            hinst,
            null_mut(),
        );

        // Categories header label + borderless flat 'x' close button matching IDM 6.43!
        let cat_lbl = create_child(
            0,
            "STATIC",
            "Categories",
            WS_CHILD | WS_VISIBLE,
            8,
            80,
            120,
            17,
            hwnd,
            0,
            font_ui,
        );
        let cat_close = CreateWindowExW(
            0,
            cls_x.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE,
            142,
            79,
            16,
            16,
            hwnd,
            IDC_CAT_CLOSE as _,
            hinst,
            null_mut(),
        );

        // Native Win32 SysTreeView32 with classic soft sunken border & compact item height!
        let tree_cls = String::from_utf16_lossy(&slice_from_cstr(WC_TREEVIEWW));
        let tree = create_child(
            WS_EX_CLIENTEDGE,
            &tree_cls,
            "",
            WS_CHILD
                | WS_VISIBLE
                | TVS_HASBUTTONS
                | TVS_HASLINES
                | TVS_LINESATROOT
                | TVS_SHOWSELALWAYS,
            6,
            100,
            154,
            340,
            hwnd,
            IDC_TREE,
            font_ui,
        );
        SendMessageW(tree, TVM_SETIMAGELIST, TVSIL_NORMAL as usize, tree_iml as isize);
        SendMessageW(tree, TVM_SETITEMHEIGHT, 21, 0);
        populate_tree(tree);

        // Search bar + Global Speed Limiter badge above ListView
        let search_lbl = create_child(0, "STATIC", "Search:", WS_CHILD | WS_VISIBLE, 198, 84, 52, 20, hwnd, 0, font_ui);
        let search_edit = create_child(
            0,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
            252,
            82,
            240,
            22,
            hwnd,
            IDC_SEARCH_EDIT,
            font_small,
        );
        let cue = to_wide("Filter by name, URL, or description...");
        SendMessageW(search_edit, EM_SETCUEBANNER, 1, cue.as_ptr() as isize);
        let search_clear = create_child(
            0,
            "BUTTON",
            "×",
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
            496,
            82,
            22,
            22,
            hwnd,
            IDC_SEARCH_CLEAR,
            font_small,
        );
        let status_badge = create_child(
            0,
            "STATIC",
            "",
            WS_CHILD | WS_VISIBLE | SS_RIGHT | SS_NOTIFY,
            600,
            84,
            260,
            20,
            hwnd,
            IDC_STATUS_BADGE,
            font_small,
        );
        STATUS_BADGE_HWND.with(|c| c.set(status_badge));

        // Native Win32 SysListView32 (multi-select enabled + 8 IDM columns!)
        let lv_cls = String::from_utf16_lossy(&slice_from_cstr(WC_LISTVIEWW));
        let lv = create_child(
            WS_EX_CLIENTEDGE,
            &lv_cls,
            "",
            WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_SHOWSELALWAYS,
            198,
            108,
            980,
            440,
            hwnd,
            IDC_LIST,
            font_ui,
        );
        let ex_style = LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES | LVS_EX_DOUBLEBUFFER | LVS_EX_SUBITEMIMAGES;
        SendMessageW(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex_style as usize, ex_style as isize);
        SendMessageW(lv, LVM_SETIMAGELIST, LVSIL_SMALL as usize, file_iml as isize);

        lv_add_col(lv, 0, "File Name", 300);
        lv_add_col(lv, 1, "Q", 28);
        lv_add_col(lv, 2, "Size", 92);
        lv_add_col(lv, 3, "Status", 95);
        lv_add_col(lv, 4, "Time left", 96);
        lv_add_col(lv, 5, "Transfer rate", 110);
        lv_add_col(lv, 6, "Last Try...", 108);
        lv_add_col(lv, 7, "Description", 160);

        APP.with(|cell| {
            let mut opt = cell.borrow_mut();
            let app = opt.as_mut().unwrap();
            app.toolbar_hwnd = tb;
            app.cat_label_hwnd = cat_lbl;
            app.cat_close_hwnd = cat_close;
            app.search_lbl_hwnd = search_lbl;
            app.search_edit_hwnd = search_edit;
            app.search_clear_hwnd = search_clear;
            app.status_badge_hwnd = status_badge;
            app.tree_hwnd = tree;
            app.list_hwnd = lv;
        });

        layout_main_children(hwnd);
        refresh_main_list();
        SetTimer(hwnd, TIMER_TICK, 80, None);

        let tc_msg = RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr());
        TASKBAR_CREATED_MSG.store(tc_msg, Ordering::Relaxed);
        add_tray_icon(hwnd, app_small, "Velocity 1.0");
        APP.with(|c| {
            if let Some(a) = c.borrow_mut().as_mut() {
                a.last_tray_tip = "Velocity 1.0".to_string();
            }
        });
        refresh_speed_limiter_ui();

        if start_minimized {
            ShowWindow(hwnd, SW_HIDE);
        } else {
            ShowWindow(hwnd, SW_SHOW);

            let show_ext_prompt = APP.with(|c| {
                c.borrow()
                    .as_ref()
                    .map(|a| !a.settings.general.hide_ext_setup_on_startup)
                    .unwrap_or(false)
            });
            if show_ext_prompt
                && !is_extension_installed_in_browser("chrome")
                && !is_extension_installed_in_browser("edge")
            {
                PostMessageW(hwnd, WM_COMMAND, ID_FILE_INSTALL_EXT, 0);
            }
        }

        hwnd
    }
}

unsafe fn slice_from_cstr(ptr: *const u16) -> Vec<u16> {
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    std::slice::from_raw_parts(ptr, len).to_vec()
}

unsafe fn populate_tree(tree: HWND) {
    let root: HTREEITEM = 0;
    let h_all = tv_insert(tree, root, "All Downloads", TV_ICON_FOLDER, 0);
    tv_insert(tree, h_all, "Compressed", TV_ICON_COMPRESSED, 1);
    tv_insert(tree, h_all, "Documents", TV_ICON_DOCUMENTS, 2);
    tv_insert(tree, h_all, "Music", TV_ICON_MUSIC, 3);
    tv_insert(tree, h_all, "Programs", TV_ICON_PROGRAMS, 4);
    tv_insert(tree, h_all, "Video", TV_ICON_VIDEO, 5);

    let h_unf = tv_insert(tree, root, "Unfinished", TV_ICON_UNFINISHED, 10);
    tv_insert(tree, h_unf, "Compressed", TV_ICON_FOLDER, 11);
    tv_insert(tree, h_unf, "Documents", TV_ICON_FOLDER, 12);
    tv_insert(tree, h_unf, "Music", TV_ICON_FOLDER, 13);
    tv_insert(tree, h_unf, "Programs", TV_ICON_FOLDER, 14);
    tv_insert(tree, h_unf, "Video", TV_ICON_FOLDER, 15);

    let h_fin = tv_insert(tree, root, "Finished", TV_ICON_FINISHED, 20);
    tv_insert(tree, h_fin, "Compressed", TV_ICON_FOLDER, 21);
    tv_insert(tree, h_fin, "Documents", TV_ICON_FOLDER, 22);
    tv_insert(tree, h_fin, "Music", TV_ICON_FOLDER, 23);
    tv_insert(tree, h_fin, "Programs", TV_ICON_FOLDER, 24);
    tv_insert(tree, h_fin, "Video", TV_ICON_FOLDER, 25);

    tv_insert(tree, root, "Grabber projects", TV_ICON_GRABBER, 30);

    let h_q = tv_insert(tree, root, "Queues", TV_ICON_QUEUES, 40);
    tv_insert(tree, h_q, "Main Download Queue", TV_ICON_FOLDER, 40);
    tv_insert(tree, h_q, "Synchronization Queue", TV_ICON_FOLDER, 41);

    SendMessageW(tree, TVM_EXPAND, TVE_EXPAND as usize, h_all as isize);
    SendMessageW(tree, TVM_SELECTITEM, TVGN_CARET as usize, h_all as isize);
}

unsafe fn build_main_menu() -> windows_sys::Win32::UI::WindowsAndMessaging::HMENU {
    let menubar = CreateMenu();

    let m_tasks = CreatePopupMenu();
    AppendMenuW(m_tasks, MF_STRING, ID_FILE_ADD_URL, to_wide("Add new download...").as_ptr());
    AppendMenuW(m_tasks, MF_STRING, ID_FILE_INSTALL_EXT, to_wide("Install Browser Extension (Chrome / Edge)...").as_ptr());
    AppendMenuW(m_tasks, MF_STRING, ID_FILE_EXPORT, to_wide("Export download list...").as_ptr());
    AppendMenuW(m_tasks, MF_SEPARATOR, 0, null());
    AppendMenuW(m_tasks, MF_STRING, ID_FILE_EXIT, to_wide("Exit").as_ptr());
    AppendMenuW(menubar, MF_POPUP, m_tasks as usize, to_wide("Tasks").as_ptr());

    let m_file = CreatePopupMenu();
    AppendMenuW(m_file, MF_STRING, ID_ITEM_RESUME, to_wide("Resume").as_ptr());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_STOP, to_wide("Stop").as_ptr());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_REFRESH_ADDR, to_wide("Refresh Download Address...").as_ptr());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_REMOVE, to_wide("Remove").as_ptr());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_REMOVE_FILE, to_wide("Remove with file").as_ptr());
    AppendMenuW(m_file, MF_SEPARATOR, 0, null());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_OPEN, to_wide("Open file").as_ptr());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_OPEN_FOLDER, to_wide("Open folder").as_ptr());
    AppendMenuW(m_file, MF_SEPARATOR, 0, null());
    AppendMenuW(m_file, MF_STRING, ID_ITEM_PROPERTIES, to_wide("Properties...").as_ptr());
    AppendMenuW(menubar, MF_POPUP, m_file as usize, to_wide("File").as_ptr());

    let m_sl = CreatePopupMenu();
    AppendMenuW(m_sl, MF_STRING, ID_DL_SL_TOGGLE, to_wide("Turn On").as_ptr());
    AppendMenuW(m_sl, MF_STRING, ID_DL_SL_SETTINGS, to_wide("Settings...").as_ptr());

    let m_dl = CreatePopupMenu();
    AppendMenuW(m_dl, MF_STRING, ID_DL_STOP_ALL, to_wide("Stop All").as_ptr());
    AppendMenuW(m_dl, MF_STRING, ID_DL_DEL_COMPLETED, to_wide("Delete All Completed").as_ptr());
    AppendMenuW(m_dl, MF_SEPARATOR, 0, null());
    AppendMenuW(m_dl, MF_POPUP, m_sl as usize, to_wide("Speed Limiter").as_ptr());
    AppendMenuW(m_dl, MF_STRING, ID_DL_SCHEDULER, to_wide("Scheduler...").as_ptr());
    AppendMenuW(m_dl, MF_STRING, ID_DL_START_MAIN_Q, to_wide("Start Main Queue").as_ptr());
    AppendMenuW(m_dl, MF_STRING, ID_DL_STOP_MAIN_Q, to_wide("Stop Main Queue").as_ptr());
    AppendMenuW(m_dl, MF_SEPARATOR, 0, null());
    AppendMenuW(m_dl, MF_STRING, ID_DL_OPTIONS, to_wide("Options...").as_ptr());
    AppendMenuW(menubar, MF_POPUP, m_dl as usize, to_wide("Downloads").as_ptr());

    let m_view = CreatePopupMenu();
    AppendMenuW(m_view, MF_STRING, ID_VIEW_SEARCH, to_wide("Search downloads\tCtrl+F").as_ptr());
    AppendMenuW(m_view, MF_SEPARATOR, 0, null());
    AppendMenuW(m_view, MF_STRING, ID_VIEW_TOGGLE_CAT, to_wide("Toggle Categories panel").as_ptr());
    AppendMenuW(m_view, MF_STRING, ID_VIEW_SHOW_CAT, to_wide("Show Categories panel").as_ptr());
    AppendMenuW(m_view, MF_SEPARATOR, 0, null());
    AppendMenuW(m_view, MF_STRING, ID_VIEW_SORT_NAME, to_wide("Arrange by File Name").as_ptr());
    AppendMenuW(m_view, MF_STRING, ID_VIEW_SORT_SIZE, to_wide("Arrange by Size").as_ptr());
    AppendMenuW(m_view, MF_STRING, ID_VIEW_SORT_STATUS, to_wide("Arrange by Status").as_ptr());
    AppendMenuW(menubar, MF_POPUP, m_view as usize, to_wide("View").as_ptr());

    let m_help = CreatePopupMenu();
    AppendMenuW(m_help, MF_STRING, ID_FILE_INSTALL_EXT, to_wide("Install Browser Extension...").as_ptr());
    AppendMenuW(m_help, MF_STRING, ID_HELP_CHECK_UPDATE, to_wide("Check for updates...").as_ptr());
    AppendMenuW(m_help, MF_SEPARATOR, 0, null());
    AppendMenuW(m_help, MF_STRING, ID_HELP_ABOUT, to_wide("About Velocity...").as_ptr());
    AppendMenuW(m_help, MF_STRING, ID_HELP_TELL_FRIEND, to_wide("Tell a Friend...").as_ptr());
    AppendMenuW(menubar, MF_POPUP, m_help as usize, to_wide("Help").as_ptr());

    let m_reg = CreatePopupMenu();
    AppendMenuW(m_reg, MF_STRING, ID_REG_INFO, to_wide("License info...").as_ptr());
    AppendMenuW(menubar, MF_POPUP, m_reg as usize, to_wide("Registration").as_ptr());

    menubar
}

pub fn layout_main_children(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        let tb_h = 78;

        let (tb, cat_lbl, cat_close, s_lbl, s_edit, s_clr, badge, tree, lv, show_cat) = APP.with(|cell| {
            let opt = cell.borrow();
            let app = opt.as_ref().unwrap();
            (
                app.toolbar_hwnd,
                app.cat_label_hwnd,
                app.cat_close_hwnd,
                app.search_lbl_hwnd,
                app.search_edit_hwnd,
                app.search_clear_hwnd,
                app.status_badge_hwnd,
                app.tree_hwnd,
                app.list_hwnd,
                app.show_categories,
            )
        });

        MoveWindow(tb, 0, 0, cw, tb_h, 1);

        let (lv_x, lv_w) = if show_cat {
            let cat_w = 186;
            ShowWindow(cat_lbl, SW_SHOW);
            ShowWindow(cat_close, SW_SHOW);
            ShowWindow(tree, SW_SHOW);
            MoveWindow(cat_lbl, 8, tb_h + 7, cat_w - 26, 20, 1);
            MoveWindow(cat_close, 6 + cat_w - 18, tb_h + 7, 17, 17, 1);
            MoveWindow(tree, 6, tb_h + 29, cat_w, (ch - tb_h - 35).max(40), 1);
            let lx = 6 + cat_w + 6;
            let lw = (cw - cat_w - 18).max(80);
            (lx, lw)
        } else {
            ShowWindow(cat_lbl, SW_HIDE);
            ShowWindow(cat_close, SW_HIDE);
            ShowWindow(tree, SW_HIDE);
            (6, (cw - 12).max(80))
        };

        // Search strip aligned horizontally with Categories label; ListView top aligns with TreeView!
        let edit_w = (lv_w - 310).clamp(160, 320);
        MoveWindow(s_lbl, lv_x, tb_h + 7, 52, 20, 1);
        MoveWindow(s_edit, lv_x + 54, tb_h + 4, edit_w, 22, 1);
        MoveWindow(s_clr, lv_x + 58 + edit_w, tb_h + 4, 22, 22, 1);
        let badge_x = lv_x + 88 + edit_w;
        let badge_w = (lv_x + lv_w - badge_x).max(0);
        MoveWindow(badge, badge_x, tb_h + 7, badge_w, 20, 1);
        MoveWindow(lv, lv_x, tb_h + 29, lv_w, (ch - tb_h - 35).max(40), 1);

        // Auto-fit Description column so it NEVER clips or spawns a stray horizontal scrollbar!
        let desc_w = (lv_w - 835).max(140);
        SendMessageW(lv, LVM_SETCOLUMNWIDTH, 7, desc_w as isize);
    }
}

pub fn refresh_speed_limiter_ui() {
    let info = APP.with(|cell| {
        let mut opt = cell.borrow_mut();
        let app = opt.as_mut()?;
        let en = app.settings.speed_limiter.enabled;
        let kbps = app.settings.speed_limiter.max_kb_per_sec;
        let active_cnt = app.downloads.iter().filter(|d| d.status.is_active()).count();
        let mut tip = if active_cnt == 0 {
            "Velocity 1.0".to_string()
        } else {
            format!("Velocity 1.0 - {active_cnt} active")
        };
        if en {
            tip.push_str(&format!(" | Limit: {kbps} KB/s"));
        }
        let tip_changed = if tip != app.last_tray_tip {
            app.last_tray_tip = tip.clone();
            Some(tip)
        } else {
            None
        };
        Some((
            app.main_hwnd,
            app.main_menu_hwnd,
            app.status_badge_hwnd,
            en,
            kbps,
            tip_changed,
        ))
    });
    let Some((main_hwnd, menu, badge, en, kbps, tip_opt)) = info else {
        return;
    };
    unsafe {
        if !menu.is_null() {
            let flags = MF_BYCOMMAND | if en { MF_CHECKED } else { MF_UNCHECKED };
            CheckMenuItem(menu, ID_DL_SL_TOGGLE as u32, flags);
        }
        if !badge.is_null() {
            let txt = if en {
                format!("Speed Limit: {kbps} KB/s [ON]")
            } else {
                String::new()
            };
            set_window_text(badge, &txt);
            InvalidateRect(badge, null(), 1);
        }
        if let Some(tip) = tip_opt {
            update_tray_tip(main_hwnd, &tip);
        }
    }
}

fn sync_list_selection(lv: HWND) {
    let mut indices = Vec::new();
    let mut pos: isize = -1;
    loop {
        let next = unsafe { SendMessageW(lv, LVM_GETNEXTITEM, pos as usize, LVNI_SELECTED as isize) };
        if next < 0 {
            break;
        }
        indices.push(next as usize);
        pos = next;
    }
    APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            let ids: Vec<Uuid> = indices
                .into_iter()
                .filter_map(|i| app.displayed_ids.get(i).copied())
                .collect();
            app.selected_id = ids.first().copied();
            app.selected_ids = ids;
        }
    });
}

unsafe extern "system" fn flat_close_proc(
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
            fill_solid(hdc, &rc, rgb(240, 240, 240));
            let cx = (rc.right - rc.left) / 2;
            let cy = (rc.bottom - rc.top) / 2;
            let col = rgb(24, 24, 24);
            for i in -3..=3 {
                fill_solid(hdc, &RECT { left: cx + i, top: cy + i, right: cx + i + 2, bottom: cy + i + 1 }, col);
                fill_solid(hdc, &RECT { left: cx + i, top: cy - i, right: cx + i + 2, bottom: cy - i + 1 }, col);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            let main_hwnd = APP.with(|c| c.borrow().as_ref().map(|a| a.main_hwnd).unwrap_or(null_mut()));
            if !main_hwnd.is_null() {
                dispatch_command(main_hwnd, IDC_CAT_CLOSE);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn refresh_main_list() {
    let payload = APP.with(|cell| {
        let mut opt = cell.borrow_mut();
        let app = opt.as_mut()?;
        if app.list_hwnd.is_null() {
            return None;
        }
        let ids = app.sorted_filtered_ids();
        let mut rows: Vec<(Uuid, [String; 8], i32, i32)> = Vec::with_capacity(ids.len());
        for id in &ids {
            if let Some(d) = app.downloads.iter().find(|x| x.id == *id) {
                let ficon = file_icon_kind_for(&d.file_name) as i32;
                let qicon = if d.queue_name.is_some() { FILE_ICON_QUEUE } else { -1 };
                let size_txt = d.total_size.map(format_size).unwrap_or_default();
                let status_txt = d.status.display_text(d.downloaded, d.total_size);
                let eta_txt = if d.status.is_active() {
                    d.eta_secs.map(format_eta).unwrap_or_default()
                } else {
                    String::new()
                };
                let rate_txt = if d.status.is_active() {
                    format_rate(d.transfer_rate_bps)
                } else {
                    String::new()
                };
                rows.push((
                    *id,
                    [
                        d.file_name.clone(),
                        String::new(),
                        size_txt,
                        status_txt,
                        eta_txt,
                        rate_txt,
                        d.last_try_short(),
                        d.description.clone(),
                    ],
                    ficon,
                    qicon,
                ));
            }
        }
        let prev = std::mem::replace(&mut app.last_list_rows, rows.clone());
        app.displayed_ids = ids;
        Some((app.list_hwnd, app.toolbar_hwnd, rows, prev))
    });
    let Some((lv, tb, new_rows, prev_rows)) = payload else {
        return;
    };

    unsafe {
        let actual_count = SendMessageW(lv, LVM_GETITEMCOUNT, 0, 0).max(0) as usize;
        let same_shape = actual_count == prev_rows.len()
            && prev_rows.len() == new_rows.len()
            && prev_rows
                .iter()
                .zip(new_rows.iter())
                .all(|(a, b)| a.0 == b.0);

        if same_shape {
            // Zero-flicker in-place cell diffing: never deletes rows on progress ticks!
            for (idx, (old, new)) in prev_rows.iter().zip(new_rows.iter()).enumerate() {
                let r = idx as i32;
                for col in 0..8usize {
                    let img_changed = (col == 0 && old.2 != new.2) || (col == 1 && old.3 != new.3);
                    if old.1[col] != new.1[col] || img_changed {
                        let img = match col {
                            0 => new.2,
                            1 => new.3,
                            _ => -2,
                        };
                        lv_set_subitem(lv, r, col as i32, &new.1[col], img);
                    }
                }
            }
        } else {
            SendMessageW(lv, WM_SETREDRAW, 0, 0);
            SendMessageW(lv, LVM_DELETEALLITEMS, 0, 0);
            for (idx, (_id, cols, ficon, qicon)) in new_rows.iter().enumerate() {
                let r = idx as i32;
                lv_insert_row(lv, r, &cols[0], *ficon);
                lv_set_subitem(lv, r, 1, &cols[1], *qicon);
                for col in 2..8usize {
                    lv_set_subitem(lv, r, col as i32, &cols[col], -2);
                }
            }
            SendMessageW(lv, WM_SETREDRAW, 1, 0);
            InvalidateRect(lv, null(), 0);
            InvalidateRect(tb, null(), 0);
        }
    }
}

unsafe extern "system" fn toolbar_proc(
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

            // Double-buffer for flicker-free crisp rendering
            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bm = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
            let old_bm = SelectObject(mem_dc, mem_bm);

            let bg = CreateSolidBrush(rgb(240, 240, 240));
            FillRect(mem_dc, &rc, bg);
            DeleteObject(bg);

            // Crisp 1px top & bottom dividers matching IDM 6.43
            let top_line = RECT { left: 0, top: 0, right: w, bottom: 1 };
            fill_solid(mem_dc, &top_line, rgb(220, 220, 220));
            let bot_line = RECT { left: 0, top: h - 1, right: w, bottom: h };
            fill_solid(mem_dc, &bot_line, rgb(189, 189, 189));

            APP.with(|cell| {
                let opt = cell.borrow();
                let Some(app) = opt.as_ref() else { return };
                let (can_resume, can_stop, any_active, can_delete, any_completed) =
                    app.selected_capabilities();
                let enabled_flags = [
                    true,          // Add URL
                    can_resume,    // Resume
                    can_stop,      // Stop
                    any_active,    // Stop All
                    can_delete,    // Delete
                    any_completed, // Delete Completed
                    true,          // Options
                    true,          // Scheduler
                    true,          // Start Queue
                    true,          // Stop Queue
                    true,          // Tell a Friend
                ];

                let old_font = SelectObject(mem_dc, app.font_ui);
                SetBkMode(mem_dc, TRANSPARENT as i32);

                for (i, spec) in TB_BTNS.iter().enumerate() {
                    let en = enabled_flags[i];
                    let br = tb_rect(i);
                    if en && app.hover_tb_idx == i as i32 {
                        fill_solid(mem_dc, &br, rgb(229, 241, 251));
                        draw_rect_border(mem_dc, &br, rgb(154, 198, 240));
                    }

                    let shift_x = if spec.has_dropdown { -4 } else { 0 };
                    let ix = br.left + (br.right - br.left - 36) / 2 + shift_x;
                    let iy = br.top + 5;
                    let hicon = app.icons.toolbar(spec.icon, en);
                    DrawIconEx(mem_dc, ix, iy, hicon, 36, 36, 0, null_mut(), DI_NORMAL);

                    // True hardware Windows ClearType label!
                    SetTextColor(
                        mem_dc,
                        if en { rgb(20, 20, 20) } else { rgb(140, 140, 140) },
                    );
                    let mut tr = RECT {
                        left: br.left,
                        top: br.bottom - 22,
                        right: br.right + if spec.has_dropdown { -8 } else { 0 },
                        bottom: br.bottom - 2,
                    };
                    let txt = to_wide(spec.label);
                    DrawTextW(
                        mem_dc,
                        txt.as_ptr(),
                        -1,
                        &mut tr,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );

                    // Crisp dropdown chevron on Start Queue / Stop Queue
                    if spec.has_dropdown {
                        let tx = br.right - 9;
                        let ty = br.top + 31;
                        let tri_col = if en { rgb(42, 42, 42) } else { rgb(150, 150, 150) };
                        fill_solid(mem_dc, &RECT { left: tx - 3, top: ty, right: tx + 4, bottom: ty + 1 }, tri_col);
                        fill_solid(mem_dc, &RECT { left: tx - 2, top: ty + 1, right: tx + 3, bottom: ty + 2 }, tri_col);
                        fill_solid(mem_dc, &RECT { left: tx - 1, top: ty + 2, right: tx + 2, bottom: ty + 3 }, tri_col);
                        fill_solid(mem_dc, &RECT { left: tx, top: ty + 3, right: tx + 1, bottom: ty + 4 }, tri_col);
                    }
                }
                SelectObject(mem_dc, old_font);
            });

            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bm);
            DeleteObject(mem_bm);
            DeleteDC(mem_dc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);
            let hit = tb_hit(x, y);
            let changed = APP.with(|cell| {
                let mut opt = cell.borrow_mut();
                if let Some(app) = opt.as_mut() {
                    if app.hover_tb_idx != hit {
                        app.hover_tb_idx = hit;
                        return true;
                    }
                }
                false
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut tme);
            0
        }
        WM_MOUSELEAVE => {
            APP.with(|cell| {
                if let Some(app) = cell.borrow_mut().as_mut() {
                    app.hover_tb_idx = -1;
                }
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);
            let hit = tb_hit(x, y);
            if hit >= 0 {
                let spec = &TB_BTNS[hit as usize];
                let (main_hwnd, can_resume, can_stop, any_active, can_delete, any_completed) =
                    APP.with(|cell| {
                        let opt = cell.borrow();
                        let app = opt.as_ref().unwrap();
                        let caps = app.selected_capabilities();
                        (app.main_hwnd, caps.0, caps.1, caps.2, caps.3, caps.4)
                    });
                match spec.icon {
                    ToolbarIcon::AddUrl => dispatch_command(main_hwnd, ID_FILE_ADD_URL),
                    ToolbarIcon::Resume if can_resume => dispatch_command(main_hwnd, ID_ITEM_RESUME),
                    ToolbarIcon::Stop if can_stop => dispatch_command(main_hwnd, ID_ITEM_STOP),
                    ToolbarIcon::StopAll if any_active => dispatch_command(main_hwnd, ID_DL_STOP_ALL),
                    ToolbarIcon::Delete if can_delete => dispatch_command(main_hwnd, ID_ITEM_REMOVE),
                    ToolbarIcon::DeleteCompleted if any_completed => {
                        dispatch_command(main_hwnd, ID_DL_DEL_COMPLETED)
                    }
                    ToolbarIcon::Options => dispatch_command(main_hwnd, ID_DL_OPTIONS),
                    ToolbarIcon::Scheduler => dispatch_command(main_hwnd, ID_DL_SCHEDULER),
                    ToolbarIcon::StartQueue => {
                        let r = tb_rect(hit as usize);
                        let mut pt = POINT { x: r.left, y: r.bottom };
                        ClientToScreen(hwnd, &mut pt);
                        let menu = CreatePopupMenu();
                        AppendMenuW(menu, MF_STRING, ID_DL_START_MAIN_Q, to_wide("Main Download Queue").as_ptr());
                        AppendMenuW(menu, MF_STRING, ID_DL_START_SYNC_Q, to_wide("Synchronization Queue").as_ptr());
                        TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, main_hwnd, null());
                        DestroyMenu(menu);
                    }
                    ToolbarIcon::StopQueue => {
                        let r = tb_rect(hit as usize);
                        let mut pt = POINT { x: r.left, y: r.bottom };
                        ClientToScreen(hwnd, &mut pt);
                        let menu = CreatePopupMenu();
                        AppendMenuW(menu, MF_STRING, ID_DL_STOP_MAIN_Q, to_wide("Main Download Queue").as_ptr());
                        AppendMenuW(menu, MF_STRING, ID_DL_STOP_SYNC_Q, to_wide("Synchronization Queue").as_ptr());
                        TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, main_hwnd, null());
                        DestroyMenu(menu);
                    }
                    ToolbarIcon::TellAFriend => dispatch_command(main_hwnd, ID_HELP_TELL_FRIEND),
                    _ => {}
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn dispatch_command(hwnd: HWND, cmd_id: usize) {
    let _ = ALL_TOOLBAR_ICONS;
    unsafe {
        match cmd_id {
            ID_FILE_ADD_URL => open_add_url_window(hwnd),
            ID_FILE_INSTALL_EXT => open_extension_setup_window(hwnd),
            ID_FILE_EXPORT => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("velocity_urls.txt")
                    .save_file()
                {
                    let txt = APP.with(|cell| {
                        let opt = cell.borrow();
                        opt.as_ref()
                            .map(|app| {
                                app.downloads
                                    .iter()
                                    .map(|d| d.url.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            })
                            .unwrap_or_default()
                    });
                    let _ = std::fs::write(path, txt);
                }
            }
            ID_TRAY_OPEN => {
                bring_window_to_front(hwnd);
            }
            ID_FILE_EXIT | ID_TRAY_EXIT => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        app.force_exit = true;
                    }
                });
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            ID_ITEM_RESUME => {
                let ids = APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    let sel = app.effective_selected_ids();
                    let mut started = Vec::new();
                    for id in sel {
                        if let Some(d) = app.downloads.iter().find(|x| x.id == id) {
                            if matches!(d.status, DownloadStatus::Paused | DownloadStatus::Queued | DownloadStatus::Error(_)) {
                                app.start_or_resume_id(id, false);
                                started.push(id);
                            }
                        }
                    }
                    started
                });
                if ids.len() == 1 {
                    open_progress_window(ids[0]);
                }
                if !ids.is_empty() {
                    refresh_main_list();
                }
            }
            ID_ITEM_STOP => {
                APP.with(|cell| {
                    let opt = cell.borrow();
                    if let Some(app) = opt.as_ref() {
                        for id in app.effective_selected_ids() {
                            app.manager.pause(id);
                        }
                    }
                });
            }
            ID_ITEM_REMOVE | ID_ITEM_REMOVE_FILE => {
                let del_file = cmd_id == ID_ITEM_REMOVE_FILE;
                let closed_hwnds: Vec<HWND> = APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    let ids = app.effective_selected_ids();
                    let mut to_destroy = Vec::new();
                    for id in ids {
                        app.manager.cancel(id);
                        if let Some(pw) = app.progress_wins.remove(&id) {
                            to_destroy.push(pw.hwnd);
                        }
                        if let Some(pos) = app.downloads.iter().position(|d| d.id == id) {
                            let item = app.downloads.remove(pos);
                            let _ = std::fs::remove_file(item.part_path());
                            if del_file {
                                let _ = std::fs::remove_file(&item.save_path);
                            }
                        }
                    }
                    app.selected_id = None;
                    app.selected_ids.clear();
                    app.dirty = true;
                    to_destroy
                });
                for h in closed_hwnds {
                    windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(h);
                }
                refresh_main_list();
            }
            ID_ITEM_OPEN => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        if let Some(id) = app.selected_id {
                            if let Some(d) = app.downloads.iter().find(|x| x.id == id) {
                                open_file(&d.save_path);
                            }
                        }
                    }
                });
            }
            ID_ITEM_OPEN_FOLDER => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        if let Some(id) = app.selected_id {
                            if let Some(d) = app.downloads.iter().find(|x| x.id == id) {
                                open_folder(&d.save_path);
                            }
                        }
                    }
                });
            }
            ID_ITEM_PROGRESS => {
                let id_opt = APP.with(|c| c.borrow().as_ref().and_then(|a| a.selected_id));
                if let Some(id) = id_opt {
                    open_progress_window(id);
                }
            }
            ID_ITEM_REDOWNLOAD => {
                let ids = APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    let sel = app.effective_selected_ids();
                    let mut started = Vec::new();
                    for id in sel {
                        if let Some(item) = app.downloads.iter_mut().find(|d| d.id == id) {
                            item.downloaded = 0;
                            item.segments.clear();
                            item.status = DownloadStatus::Connecting;
                            item.last_try = chrono::Local::now();
                            let clone = item.clone();
                            app.manager.restart_or_resume(clone, app.settings.clone(), true);
                            started.push(id);
                        }
                    }
                    if !started.is_empty() {
                        app.dirty = true;
                    }
                    started
                });
                if ids.len() == 1 {
                    open_progress_window(ids[0]);
                }
                if !ids.is_empty() {
                    refresh_main_list();
                }
            }
            ID_ITEM_COPY_URL => {
                let urls = APP.with(|cell| {
                    let opt = cell.borrow();
                    let Some(app) = opt.as_ref() else { return String::new() };
                    app.effective_selected_ids()
                        .into_iter()
                        .filter_map(|id| app.downloads.iter().find(|x| x.id == id).map(|d| d.url.as_str()))
                        .collect::<Vec<_>>()
                        .join("\r\n")
                });
                if !urls.is_empty() {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(urls);
                    }
                }
            }
            ID_ITEM_REFRESH_ADDR => {
                let id_opt = APP.with(|c| c.borrow().as_ref().and_then(|a| a.selected_id));
                if let Some(id) = id_opt {
                    open_refresh_address_window(hwnd, id);
                }
            }
            ID_ITEM_PROPERTIES => {
                let id_opt = APP.with(|c| c.borrow().as_ref().and_then(|a| a.selected_id));
                if let Some(id) = id_opt {
                    open_properties_window(hwnd, id);
                }
            }
            ID_DL_SL_TOGGLE => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        app.settings.speed_limiter.enabled = !app.settings.speed_limiter.enabled;
                        app.sync_settings();
                    }
                });
                refresh_speed_limiter_ui();
            }
            ID_DL_SL_SETTINGS => {
                open_speed_limiter_window(hwnd);
            }
            ID_VIEW_SEARCH => {
                let se = APP.with(|c| c.borrow().as_ref().map(|a| a.search_edit_hwnd).unwrap_or(null_mut()));
                if !se.is_null() {
                    #[link(name = "user32")]
                    extern "system" {
                        fn SetFocus(hwnd: HWND) -> HWND;
                    }
                    SetFocus(se);
                }
            }
            IDC_SEARCH_CLEAR => {
                let se = APP.with(|c| c.borrow().as_ref().map(|a| a.search_edit_hwnd).unwrap_or(null_mut()));
                if !se.is_null() {
                    set_window_text(se, "");
                }
            }
            ID_DL_STOP_ALL => {
                APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    let ids: Vec<Uuid> = app
                        .downloads
                        .iter()
                        .filter(|d| d.status.is_active())
                        .map(|d| d.id)
                        .collect();
                    for id in ids {
                        app.manager.pause(id);
                    }
                    app.active_queues.clear();
                });
            }
            ID_DL_DEL_COMPLETED => {
                APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    app.downloads.retain(|d| d.status != DownloadStatus::Complete);
                    app.dirty = true;
                });
                refresh_main_list();
            }
            ID_DL_SCHEDULER => open_scheduler_window(hwnd),
            ID_DL_START_MAIN_Q | ID_DL_START_SYNC_Q => {
                let q = if cmd_id == ID_DL_START_MAIN_Q {
                    "Main Download Queue"
                } else {
                    "Synchronization Queue"
                };
                APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    app.active_queues.insert(q.to_string());
                    if app.settings.sounds.queue_started.enabled {
                        play_wav_sound(&app.settings.sounds.queue_started.file_path);
                    }
                    app.pump_queues();
                });
            }
            ID_DL_STOP_MAIN_Q | ID_DL_STOP_SYNC_Q => {
                let q = if cmd_id == ID_DL_STOP_MAIN_Q {
                    "Main Download Queue"
                } else {
                    "Synchronization Queue"
                };
                APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    app.active_queues.remove(q);
                    if app.settings.sounds.queue_stopped.enabled {
                        play_wav_sound(&app.settings.sounds.queue_stopped.file_path);
                    }
                    let ids: Vec<Uuid> = app
                        .downloads
                        .iter()
                        .filter(|d| d.queue_name.as_deref() == Some(q) && d.status.is_active())
                        .map(|d| d.id)
                        .collect();
                    for id in ids {
                        app.manager.pause(id);
                    }
                });
            }
            ID_DL_OPTIONS => open_options_window(hwnd),
            ID_VIEW_TOGGLE_CAT | IDC_CAT_CLOSE => {
                APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    app.show_categories = if cmd_id == IDC_CAT_CLOSE {
                        false
                    } else {
                        !app.show_categories
                    };
                });
                layout_main_children(hwnd);
            }
            ID_VIEW_SHOW_CAT => {
                APP.with(|cell| {
                    cell.borrow_mut().as_mut().unwrap().show_categories = true;
                });
                layout_main_children(hwnd);
            }
            ID_VIEW_SORT_NAME | ID_VIEW_SORT_SIZE | ID_VIEW_SORT_STATUS => {
                APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    app.sort_col = match cmd_id {
                        ID_VIEW_SORT_NAME => SortColumn::FileName,
                        ID_VIEW_SORT_SIZE => SortColumn::Size,
                        _ => SortColumn::Status,
                    };
                });
                refresh_main_list();
            }
            ID_HELP_CHECK_UPDATE => {
                MessageBoxW(
                    hwnd,
                    to_wide("Updates for Velocity (Microsoft Store Edition) are managed automatically by Microsoft Store.").as_ptr(),
                    to_wide("Velocity Updates").as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            ID_HELP_ABOUT => {
                let about_txt = format!(
                    "Velocity {} — Microsoft Store Edition\nBuild: {} ({})\n\n• Built in pure Rust + native Win32 ComCtl32 v6\n• 16-connection (up to 32) HTTP Range parallel engine\n• Dynamic midpoint chunk splitting & Auto-Retry\n• Live Speed Limiter, Search & Queue Scheduler\n• Browser capture bridge (127.0.0.1:17420)\n• Updates managed automatically by Microsoft Store\n• Native Windows ClearType & Bengali shaping",
                    crate::updater::BUILD_VERSION,
                    crate::updater::BUILD_SHA,
                    crate::updater::BUILD_DATE,
                );
                MessageBoxW(
                    hwnd,
                    to_wide(&about_txt).as_ptr(),
                    to_wide("About Velocity").as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            ID_HELP_TELL_FRIEND => {
                MessageBoxW(
                    hwnd,
                    to_wide("Share Velocity Download Manager with friends for fast 16-thread parallel downloads, pause/resume support, and a razor-sharp native Windows interface!").as_ptr(),
                    to_wide("Tell a Friend").as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            ID_REG_INFO => {
                MessageBoxW(
                    hwnd,
                    to_wide("Velocity Personal Edition (Licensed)\nFree for personal use.").as_ptr(),
                    to_wide("Registration").as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let mmi = lparam as *mut MINMAXINFO;
            (*mmi).ptMinTrackSize.x = 860;
            (*mmi).ptMinTrackSize.y = 440;
            0
        }
        WM_SIZE => {
            layout_main_children(hwnd);
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctrl = lparam as HWND;
            SetBkColor(hdc, rgb(240, 240, 240));
            let badge = STATUS_BADGE_HWND.with(|c| c.get());
            if !badge.is_null() && ctrl == badge {
                SetTextColor(hdc, rgb(0, 102, 204));
            } else {
                SetTextColor(hdc, rgb(20, 20, 20));
            }
            BG_BRUSH.with(|b| b.get() as LRESULT)
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let notif = (wparam >> 16) & 0xFFFF;
            if id == IDC_SEARCH_EDIT && notif == EN_CHANGE {
                let se = lparam as HWND;
                let q = get_window_text(se);
                APP.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        a.search_query = q;
                    }
                });
                refresh_main_list();
                return 0;
            }
            if id == IDC_STATUS_BADGE && notif == 0 {
                open_speed_limiter_window(hwnd);
                return 0;
            }
            dispatch_command(hwnd, id);
            0
        }
        WM_NOTIFY => {
            let hdr = &*(lparam as *const NMHDR);
            if hdr.idFrom == IDC_TREE && hdr.code == TVN_SELCHANGEDW {
                let nmtv = &*(lparam as *const NMTREEVIEWW);
                let new_filter = param_to_filter(nmtv.itemNew.lParam);
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        app.filter = new_filter;
                    }
                });
                refresh_main_list();
            } else if hdr.idFrom == IDC_LIST {
                match hdr.code {
                    LVN_ITEMCHANGED => {
                        let nmlv = &*(lparam as *const NMLISTVIEW);
                        if ((nmlv.uOldState ^ nmlv.uNewState) & 0x0002) != 0 {
                            sync_list_selection(hdr.hwndFrom);
                            let tb = APP.with(|c| c.borrow().as_ref().unwrap().toolbar_hwnd);
                            InvalidateRect(tb, null(), 0);
                        }
                    }
                    LVN_KEYDOWN => {
                        let kd = &*(lparam as *const NMLVKEYDOWN);
                        if kd.w_vkey == 0x2E {
                            dispatch_command(hwnd, ID_ITEM_REMOVE);
                        } else if kd.w_vkey == b'A' as u16 && GetKeyState(0x11) < 0 {
                            let count = SendMessageW(hdr.hwndFrom, LVM_GETITEMCOUNT, 0, 0);
                            let mut item: LVITEMW = std::mem::zeroed();
                            item.state = LVIS_SELECTED;
                            item.stateMask = LVIS_SELECTED;
                            for i in 0..count {
                                SendMessageW(
                                    hdr.hwndFrom,
                                    LVM_SETITEMSTATE,
                                    i as usize,
                                    &item as *const _ as isize,
                                );
                            }
                            sync_list_selection(hdr.hwndFrom);
                        }
                    }
                    LVN_COLUMNCLICK => {
                        let nmlv = &*(lparam as *const NMLISTVIEW);
                        APP.with(|cell| {
                            if let Some(app) = cell.borrow_mut().as_mut() {
                                let sc = match nmlv.iSubItem {
                                    0 => Some(SortColumn::FileName),
                                    2 => Some(SortColumn::Size),
                                    3 => Some(SortColumn::Status),
                                    4 => Some(SortColumn::TimeLeft),
                                    5 => Some(SortColumn::Rate),
                                    6 => Some(SortColumn::LastTry),
                                    7 => Some(SortColumn::Description),
                                    _ => None,
                                };
                                if let Some(col) = sc {
                                    if app.sort_col == col {
                                        app.sort_asc = !app.sort_asc;
                                    } else {
                                        app.sort_col = col;
                                        app.sort_asc = true;
                                    }
                                }
                            }
                        });
                        refresh_main_list();
                    }
                    NM_DBLCLK => {
                        let act = APP.with(|cell| {
                            let opt = cell.borrow();
                            let app = opt.as_ref()?;
                            let id = app.selected_id?;
                            let d = app.downloads.iter().find(|x| x.id == id)?;
                            if d.status == DownloadStatus::Complete {
                                Some((true, id, d.save_path.clone()))
                            } else {
                                Some((false, id, d.save_path.clone()))
                            }
                        });
                        if let Some((is_done, id, path)) = act {
                            if is_done {
                                open_file(&path);
                            } else {
                                open_progress_window(id);
                            }
                        }
                    }
                    NM_RCLICK => {
                        let mut pt = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut pt);
                        sync_list_selection(hdr.hwndFrom);
                        let sel_info = APP.with(|cell| {
                            let opt = cell.borrow();
                            let app = opt.as_ref()?;
                            let ids = app.effective_selected_ids();
                            if ids.is_empty() {
                                return None;
                            }
                            if ids.len() > 1 {
                                return Some((ids.len(), false, false));
                            }
                            let d = app.downloads.iter().find(|x| x.id == ids[0])?;
                            Some((1, d.status == DownloadStatus::Complete, d.status.is_active()))
                        });
                        if let Some((count, is_done, is_act)) = sel_info {
                            let menu = CreatePopupMenu();
                            if count > 1 {
                                AppendMenuW(menu, MF_STRING, ID_ITEM_RESUME, to_wide(&format!("Resume Selected ({count})")).as_ptr());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_STOP, to_wide(&format!("Stop Selected ({count})")).as_ptr());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_COPY_URL, to_wide(&format!("Copy URLs ({count})")).as_ptr());
                                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_REMOVE, to_wide(&format!("Remove Selected ({count})")).as_ptr());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_REMOVE_FILE, to_wide(&format!("Remove & Delete Files ({count})")).as_ptr());
                            } else {
                                if is_done {
                                    AppendMenuW(menu, MF_STRING, ID_ITEM_OPEN, to_wide("Open").as_ptr());
                                    AppendMenuW(menu, MF_STRING, ID_ITEM_OPEN_FOLDER, to_wide("Open Folder").as_ptr());
                                } else {
                                    AppendMenuW(menu, MF_STRING, ID_ITEM_PROGRESS, to_wide("Show Progress Window").as_ptr());
                                    if is_act {
                                        AppendMenuW(menu, MF_STRING, ID_ITEM_STOP, to_wide("Stop Download").as_ptr());
                                    } else {
                                        AppendMenuW(menu, MF_STRING, ID_ITEM_RESUME, to_wide("Resume Download").as_ptr());
                                    }
                                    AppendMenuW(menu, MF_STRING, ID_ITEM_REFRESH_ADDR, to_wide("Refresh Download Address...").as_ptr());
                                }
                                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_REDOWNLOAD, to_wide("Redownload").as_ptr());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_COPY_URL, to_wide("Copy URL").as_ptr());
                                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_PROPERTIES, to_wide("Properties...").as_ptr());
                                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_REMOVE, to_wide("Remove from List").as_ptr());
                                AppendMenuW(menu, MF_STRING, ID_ITEM_REMOVE_FILE, to_wide("Remove and Delete File").as_ptr());
                            }
                            TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
                            DestroyMenu(menu);
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_TIMER if wparam == TIMER_TICK => {
            let (captures, batch_reqs, probes, completed, changed) = APP.with(|cell| {
                let mut opt = cell.borrow_mut();
                let Some(app) = opt.as_mut() else {
                    return (vec![], vec![], vec![], vec![], false);
                };
                app.poll_snapshots()
            });

            let upd_events = APP.with(|cell| {
                cell.borrow_mut()
                    .as_mut()
                    .map(|a| a.poll_update_events())
                    .unwrap_or_default()
            });
            for ev in upd_events {
                handle_update_event(hwnd, ev);
            }

            for breq in batch_reqs {
                open_batch_links_window(hwnd, breq);
            }

            for req in captures {
                if handle_browser_refresh_capture(req.clone()) {
                    continue;
                }
                let clean_name = req.filename.as_deref().and_then(sanitize_filename_basename);
                let show_dlg = APP.with(|c| {
                    c.borrow().as_ref().map(|a| a.settings.downloads.show_start_dialog).unwrap_or(true)
                });
                if show_dlg {
                    open_download_info_window(
                        hwnd,
                        req.url,
                        clean_name,
                        req.referer,
                        req.user_agent,
                        req.cookies,
                        None,
                        None,
                        req.yt_watch_url,
                        req.yt_height,
                        req.yt_audio_only,
                        req.yt_itag,
                        req.content_length,
                    );
                } else {
                    let id_opt = APP.with(|cell| {
                        let mut opt = cell.borrow_mut();
                        let app = opt.as_mut().unwrap();
                        let fname = clean_name.unwrap_or_else(|| crate::engine::extract_filename(None, &req.url));
                        let cat = if req.yt_watch_url.is_some() {
                            if req.yt_audio_only { "Music".to_string() } else { "Video".to_string() }
                        } else {
                            crate::model::detect_category(&fname, &app.settings)
                        };
                        let path = app.settings.dir_for_category(&cat).join(&fname);
                        let item = app.create_download_item(
                            req.url, None, fname, path, cat, String::new(), req.content_length, false,
                            req.referer, req.user_agent, req.cookies, None, None,
                            req.yt_watch_url, req.yt_height, req.yt_audio_only, req.yt_itag, true,
                        );
                        Some(item.id)
                    });
                    if let Some(id) = id_opt {
                        open_progress_window(id);
                    }
                }
            }

            for (url, res) in probes {
                update_download_info_probe(&url, res);
            }

            for (id, opts, path) in completed {
                let (closed_pw, show_comp) = APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut().unwrap();
                    let pw_h = app.progress_wins.remove(&id).map(|pw| pw.hwnd);
                    if app.settings.sounds.download_complete.enabled {
                        play_wav_sound(&app.settings.sounds.download_complete.file_path);
                    }
                    run_virus_scanner(&app.settings, &path);
                    app.save_all();
                    if opts.shutdown_mode != ShutdownMode::None {
                        app.prevent_sleep_active = false;
                    }
                    (
                        pw_h,
                        opts.show_complete_dialog && app.settings.downloads.show_complete_dialog,
                    )
                });
                if let Some(h) = closed_pw {
                    windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(h);
                }
                if opts.open_file {
                    open_file(&path);
                }
                if opts.open_folder {
                    open_folder(&path);
                }
                if show_comp && opts.shutdown_mode == ShutdownMode::None {
                    open_complete_window(hwnd, id);
                }
                if opts.shutdown_mode != ShutdownMode::None {
                    set_prevent_system_sleep(false);
                    run_completion_power_action(opts.shutdown_mode);
                }
                if opts.exit_app {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow_mut().as_mut() {
                            app.force_exit = true;
                        }
                    });
                    SendMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }

            if changed {
                refresh_main_list();
                let open_ids: Vec<Uuid> = APP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|a| a.progress_wins.keys().copied().collect())
                        .unwrap_or_default()
                });
                for id in open_ids {
                    refresh_progress_window(id);
                }
                let new_tip = APP.with(|cell| {
                    let mut opt = cell.borrow_mut();
                    let app = opt.as_mut()?;
                    let active_cnt = app.downloads.iter().filter(|d| d.status.is_active()).count();
                    let mut tip = if active_cnt == 0 {
                        "Velocity 1.0".to_string()
                    } else {
                        format!("Velocity 1.0 - {active_cnt} active")
                    };
                    if app.settings.speed_limiter.enabled {
                        tip.push_str(&format!(" | Limit: {} KB/s", app.settings.speed_limiter.max_kb_per_sec));
                    }
                    if tip != app.last_tray_tip {
                        app.last_tray_tip = tip.clone();
                        Some(tip)
                    } else {
                        None
                    }
                });
                if let Some(tip) = new_tip {
                    update_tray_tip(hwnd, &tip);
                }
            }
            let sleep_toggle = APP.with(|cell| {
                let mut opt = cell.borrow_mut();
                let app = opt.as_mut()?;
                let any_active = app.downloads.iter().any(|d| d.status.is_active());
                if any_active != app.prevent_sleep_active {
                    app.prevent_sleep_active = any_active;
                    Some(any_active)
                } else {
                    None
                }
            });
            if let Some(active) = sleep_toggle {
                set_prevent_system_sleep(active);
            }
            0
        }
        WM_SHOW_EXISTING => {
            bring_window_to_front(hwnd);
            0
        }
        WM_TRAYICON => {
            let evt = (lparam & 0xFFFF) as u32;
            match evt {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    bring_window_to_front(hwnd);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let (sl_en, sl_kbps) = APP.with(|c| {
                        c.borrow()
                            .as_ref()
                            .map(|a| (a.settings.speed_limiter.enabled, a.settings.speed_limiter.max_kb_per_sec))
                            .unwrap_or((false, 512))
                    });
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    let menu = CreatePopupMenu();
                    AppendMenuW(menu, MF_STRING, ID_TRAY_OPEN, to_wide("Open Velocity").as_ptr());
                    SetMenuDefaultItem(menu, 0, 1);
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(menu, MF_STRING, ID_FILE_ADD_URL, to_wide("Add new download...").as_ptr());
                    AppendMenuW(menu, MF_STRING, ID_DL_START_MAIN_Q, to_wide("Start Main Queue").as_ptr());
                    AppendMenuW(menu, MF_STRING, ID_DL_STOP_ALL, to_wide("Stop All Downloads").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    let sl_flag = MF_STRING | if sl_en { MF_CHECKED } else { MF_UNCHECKED };
                    AppendMenuW(
                        menu,
                        sl_flag,
                        ID_DL_SL_TOGGLE,
                        to_wide(&format!("Speed Limiter ({sl_kbps} KB/s)")).as_ptr(),
                    );
                    AppendMenuW(menu, MF_STRING, ID_DL_SL_SETTINGS, to_wide("Speed Limiter Settings...").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(menu, MF_STRING, ID_DL_OPTIONS, to_wide("Options...").as_ptr());
                    AppendMenuW(menu, MF_STRING, ID_DL_SCHEDULER, to_wide("Scheduler...").as_ptr());
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        ID_FILE_INSTALL_EXT,
                        to_wide("Install Browser Extension...").as_ptr(),
                    );
                    AppendMenuW(menu, MF_STRING, ID_HELP_CHECK_UPDATE, to_wide("Check for updates...").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, to_wide("Exit").as_ptr());
                    SetForegroundWindow(hwnd);
                    TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
                    DestroyMenu(menu);
                    PostMessageW(hwnd, WM_NULL, 0, 0);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            let visible = IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0;
            let (cur_w, cur_h) = if visible {
                let mut wr: RECT = std::mem::zeroed();
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr);
                (wr.right - wr.left, wr.bottom - wr.top)
            } else {
                (0, 0)
            };
            let (should_exit, show_balloon) = APP.with(|cell| {
                if let Some(app) = cell.borrow_mut().as_mut() {
                    if visible && cur_w >= 860 && cur_h >= 440 {
                        app.settings.general.main_win_w = cur_w;
                        app.settings.general.main_win_h = cur_h;
                    }
                    app.save_all();
                    let exit = app.force_exit || !app.settings.general.close_to_tray;
                    let mut balloon = false;
                    if !exit && !app.tray_notified_close {
                        app.tray_notified_close = true;
                        balloon = true;
                    }
                    (exit, balloon)
                } else {
                    (true, false)
                }
            });
            if should_exit {
                let had_active = APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        let any = app.downloads.iter().any(|d| d.status.is_active());
                        if any {
                            app.manager.pause_all();
                        }
                        any
                    } else {
                        false
                    }
                });
                if had_active {
                    for _ in 0..3 {
                        std::thread::sleep(std::time::Duration::from_millis(160));
                        let still_active = APP.with(|cell| {
                            if let Some(app) = cell.borrow_mut().as_mut() {
                                let _ = app.poll_snapshots();
                                app.downloads.iter().any(|d| d.status.is_active())
                            } else {
                                false
                            }
                        });
                        if !still_active {
                            break;
                        }
                    }
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow().as_ref() {
                            app.save_all();
                        }
                    });
                }
                set_prevent_system_sleep(false);
                remove_tray_icon(hwnd);
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            } else {
                ShowWindow(hwnd, SW_HIDE);
                if show_balloon {
                    show_tray_balloon(
                        hwnd,
                        "Velocity",
                        "Velocity is still running in the system tray to catch browser downloads. Right-click the tray icon and click Exit to quit.",
                    );
                }
            }
            0
        }
        WM_QUERYENDSESSION => {
            APP.with(|cell| {
                if let Some(app) = cell.borrow().as_ref() {
                    app.save_all();
                }
            });
            1
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        app.save_all();
                    }
                });
                remove_tray_icon(hwnd);
            }
            0
        }
        WM_DESTROY => {
            set_prevent_system_sleep(false);
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            0
        }
        _ => {
            let tc = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
            if tc != 0 && msg == tc {
                let icon_tip = APP.with(|cell| {
                    cell.borrow().as_ref().map(|a| {
                        let tip = if a.last_tray_tip.is_empty() {
                            "Velocity 1.0".to_string()
                        } else {
                            a.last_tray_tip.clone()
                        };
                        (a.icons.app_icon_small, tip)
                    })
                });
                if let Some((hicon, tip)) = icon_tip {
                    add_tray_icon(hwnd, hicon, &tip);
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}
