#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod engine;
mod model;
mod storage;
mod ui;

#[cfg(windows)]
fn main() {
    use std::ptr::null_mut;
    use ui::main_win::create_main_window;
    use ui::state::{NativeApp, APP};
    use windows_sys::Win32::UI::Controls::{
        InitCommonControlsEx, ICC_LISTVIEW_CLASSES, ICC_PROGRESS_CLASS, ICC_TAB_CLASSES,
        ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, MSG,
    };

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

    let _main = create_main_window();

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(not(windows))]
fn main() {
    println!("Velocity native GUI is built for Windows.");
}
