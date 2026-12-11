//! WinrarX - a WinRAR-style archive manager for Windows.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod archive;
mod assoc;
mod dialogs;
mod icons;
mod paint;
mod prefs;
mod ui;
mod util;

use winapi::um::commctrl::{
    InitCommonControlsEx, ICC_BAR_CLASSES, ICC_LISTVIEW_CLASSES, ICC_PROGRESS_CLASS,
    ICC_STANDARD_CLASSES, ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX,
};
use winapi::um::combaseapi::CoInitializeEx;
use winapi::um::objbase::COINIT_APARTMENTTHREADED;
use winapi::um::winuser::*;

fn main() {
    // Installer hooks. `--associate` registers the archive types for the current
    // user (including the UserChoice hash Windows validates); `--unassociate`
    // removes them again. Both run without creating a window.
    if let Some(flag) = std::env::args_os().nth(1) {
        match flag.to_str() {
            Some("--associate") | Some("--unassociate") => {
                let exe = std::env::current_exe().unwrap_or_default();
                let code = assoc::run_command(flag == "--associate", &exe);
                std::process::exit(code);
            }
            _ => {}
        }
    }

    unsafe { run() }
}

unsafe fn run() {
    SetProcessDPIAware();
    let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED as u32);

    let mut icc: INITCOMMONCONTROLSEX = std::mem::zeroed();
    icc.dwSize = std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32;
    icc.dwICC = ICC_LISTVIEW_CLASSES
        | ICC_TREEVIEW_CLASSES
        | ICC_BAR_CLASSES
        | ICC_PROGRESS_CLASS
        | ICC_STANDARD_CLASSES;
    InitCommonControlsEx(&icc);

    let hinst = ui::hinstance();
    ui::register_class("WinrarXMain", app::wndproc, hinst);

    let hwnd = CreateWindowExW(
        WS_EX_ACCEPTFILES,
        util::wide("WinrarXMain").as_ptr(),
        util::wide(app::APP_TITLE).as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        1080,
        660,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        hinst,
        std::ptr::null_mut(),
    );
    if hwnd.is_null() {
        util::error(std::ptr::null_mut(), "Cannot create the main window.");
        return;
    }

    let mut app = app::App::new(hwnd);
    if let Some(arg) = std::env::args_os().nth(1) {
        app.open_target(std::path::PathBuf::from(arg));
    }
    let app_ptr = Box::into_raw(Box::new(app));
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
    (*app_ptr).bind_self(app_ptr);

    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);

    // A second navigation pass after the window exists so the tree sync is exact.
    SendMessageW(hwnd, WM_SIZE, 0, 0);

    let mut accel = [ACCEL {
        fVirt: FCONTROL | FVIRTKEY,
        key: b'O' as u16,
        cmd: 100,
    };
    7];
    accel[1] = ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'A' as u16, cmd: 110 };
    accel[2] = ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'E' as u16, cmd: 111 };
    accel[3] = ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'T' as u16, cmd: 113 };
    accel[4] = ACCEL { fVirt: FCONTROL | FVIRTKEY, key: b'D' as u16, cmd: 115 };
    accel[5] = ACCEL { fVirt: FVIRTKEY, key: VK_F5 as u16, cmd: 140 };
    accel[6] = ACCEL { fVirt: FVIRTKEY, key: VK_F3 as u16, cmd: 143 };
    let haccel = CreateAcceleratorTableW(accel.as_mut_ptr(), accel.len() as i32);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        if !haccel.is_null() && TranslateAcceleratorW(hwnd, haccel, &mut msg) != 0 {
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if !haccel.is_null() {
        DestroyAcceleratorTable(haccel);
    }
    winapi::um::combaseapi::CoUninitialize();
}
