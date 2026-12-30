#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod engine;
mod model;
mod storage;
mod ui;
mod updater;

#[cfg(windows)]
fn main() {
    use std::ptr::{null, null_mut};
    use ui::main_win::{create_main_window, ID_VIEW_SEARCH, WM_SHOW_EXISTING};
    use ui::state::{NativeApp, APP};
    use ui::win32_util::to_wide;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::UI::Controls::{
        InitCommonControlsEx, ICC_LISTVIEW_CLASSES, ICC_PROGRESS_CLASS, ICC_TAB_CLASSES,
        ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, FindWindowW, GetAncestor, GetMessageW, IsWindowVisible, PostMessageW,
        TranslateMessage, GA_ROOT, MSG, WM_COMMAND, WM_KEYDOWN,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const core::ffi::c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> HANDLE;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetKeyState(n_virt_key: i32) -> i16;
    }

    let start_minimized = std::env::args().skip(1).any(|arg| {
        let a = arg.to_ascii_lowercase();
        a == "--onboot" || a == "/onboot" || a == "--minimized" || a == "/minimized"
    });

    let mutex_name = to_wide("Local\\VelocityDownloadManager_SingleInstance");
    let hmutex = unsafe { CreateMutexW(null(), 0, mutex_name.as_ptr()) };
    if !hmutex.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if !start_minimized {
            let cls = to_wide("VelocityMainWnd");
            let existing = unsafe { FindWindowW(cls.as_ptr(), null()) };
            if !existing.is_null() {
                unsafe {
                    PostMessageW(existing, WM_SHOW_EXISTING, 0, 0);
                }
            }
        }
        unsafe {
            CloseHandle(hmutex);
        }
        return;
    }

    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TREEVIEW_CLASSES | ICC_TAB_CLASSES | ICC_PROGRESS_CLASS,
        };
        InitCommonControlsEx(&icc);
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to start async runtime");
    let handle = runtime.handle().clone();

    APP.with(|cell| {
        *cell.borrow_mut() = Some(NativeApp::new(handle));
    });

    let main_hwnd = create_main_window(start_minimized);

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN
                && msg.wParam == ('F' as usize)
                && GetKeyState(0x11) < 0
                && GetKeyState(0x12) >= 0
                && IsWindowVisible(main_hwnd) != 0
                && GetAncestor(msg.hwnd, GA_ROOT) == main_hwnd
            {
                PostMessageW(main_hwnd, WM_COMMAND, ID_VIEW_SEARCH, 0);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !hmutex.is_null() {
            CloseHandle(hmutex);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    println!("Velocity native GUI is built for Windows.");
}
