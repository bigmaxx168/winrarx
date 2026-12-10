//! Small Win32 UI helpers shared by the main window and the dialogs.

use crate::util::wide;
use winapi::shared::minwindef::{HINSTANCE, LPARAM, WPARAM};
use winapi::shared::windef::{HBRUSH, HWND, RECT};
use winapi::um::wingdi::{
    CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL,
    OUT_DEFAULT_PRECIS, CreateFontW,
};
use winapi::um::winuser::*;

pub unsafe fn create_font(px: i32) -> winapi::shared::windef::HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        FW_NORMAL,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        DEFAULT_PITCH | FF_DONTCARE,
        wide("Segoe UI").as_ptr(),
    )
}

pub unsafe fn set_font(hwnd: HWND, font: winapi::shared::windef::HFONT) {
    if !font.is_null() {
        SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
    }
}

pub unsafe fn make_static(parent: HWND, font: winapi::shared::windef::HFONT, text: &str, x: i32, y: i32, w: i32, h: i32) -> HWND {
    let hwnd = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE,
        x,
        y,
        w,
        h,
        parent,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    set_font(hwnd, font);
    hwnd
}

pub unsafe fn make_edit(parent: HWND, font: winapi::shared::windef::HFONT, text: &str, x: i32, y: i32, w: i32, h: i32, password: bool) -> HWND {
    let mut style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL | WS_BORDER;
    if password {
        style |= ES_PASSWORD;
    }
    let hwnd = CreateWindowExW(
        0,
        wide("EDIT").as_ptr(),
        wide(text).as_ptr(),
        style,
        x,
        y,
        w,
        h,
        parent,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    set_font(hwnd, font);
    hwnd
}

pub unsafe fn make_button(parent: HWND, font: winapi::shared::windef::HFONT, text: &str, x: i32, y: i32, w: i32, h: i32, id: i32, def: bool) -> HWND {
    let mut style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON;
    if def {
        style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON;
    }
    let hwnd = CreateWindowExW(
        0,
        wide("BUTTON").as_ptr(),
        wide(text).as_ptr(),
        style,
        x,
        y,
        w,
        h,
        parent,
        id as winapi::shared::windef::HMENU,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    set_font(hwnd, font);
    hwnd
}

pub unsafe fn make_checkbox(parent: HWND, font: winapi::shared::windef::HFONT, text: &str, x: i32, y: i32, w: i32, h: i32, id: i32) -> HWND {
    let hwnd = CreateWindowExW(
        0,
        wide("BUTTON").as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        x,
        y,
        w,
        h,
        parent,
        id as winapi::shared::windef::HMENU,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    set_font(hwnd, font);
    hwnd
}

pub unsafe fn make_combo(parent: HWND, font: winapi::shared::windef::HFONT, x: i32, y: i32, w: i32, h: i32, id: i32) -> HWND {
    let hwnd = CreateWindowExW(
        0,
        wide("COMBOBOX").as_ptr(),
        std::ptr::null(),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST,
        x,
        y,
        w,
        h,
        parent,
        id as winapi::shared::windef::HMENU,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    set_font(hwnd, font);
    hwnd
}

pub unsafe fn combo_add(hwnd: HWND, text: &str) {
    SendMessageW(hwnd, CB_ADDSTRING, 0, wide(text).as_ptr() as LPARAM);
}

pub unsafe fn combo_set(hwnd: HWND, index: i32) {
    SendMessageW(hwnd, CB_SETCURSEL, index as WPARAM, 0);
}

pub unsafe fn combo_sel(hwnd: HWND) -> i32 {
    SendMessageW(hwnd, CB_GETCURSEL, 0, 0) as i32
}

pub unsafe fn button_checked(hwnd: HWND) -> bool {
    SendMessageW(hwnd, BM_GETCHECK, 0, 0) == 1
}

pub unsafe fn get_text(hwnd: HWND) -> String {
    let len = SendMessageW(hwnd, WM_GETTEXTLENGTH, 0, 0) as usize;
    let mut buf = vec![0u16; len + 2];
    SendMessageW(hwnd, WM_GETTEXT, buf.len() as WPARAM, buf.as_mut_ptr() as LPARAM);
    crate::util::from_wide(&buf)
}

pub unsafe fn set_text(hwnd: HWND, text: &str) {
    SetWindowTextW(hwnd, wide(text).as_ptr());
}

pub unsafe fn center_on(parent: HWND, hwnd: HWND) {
    let mut pr: RECT = std::mem::zeroed();
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(parent, &mut pr);
    GetWindowRect(hwnd, &mut r);
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let x = pr.left + ((pr.right - pr.left) - w) / 2;
    let y = pr.top + ((pr.bottom - pr.top) - h) / 2;
    SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
}

pub unsafe fn register_class(name: &str, proc_: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> isize, bg: HINSTANCE) -> u16 {
    let mut wc: WNDCLASSEXW = std::mem::zeroed();
    wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = Some(proc_);
    wc.hInstance = bg;
    wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
    wc.hbrBackground = (COLOR_BTNFACE + 1) as HBRUSH;
    // Class names are read by the system for the lifetime of the process, so the
    // buffer has to outlive this call.
    let class_name: &'static mut [u16] = Box::leak(wide(name).into_boxed_slice());
    wc.lpszClassName = class_name.as_mut_ptr();
    RegisterClassExW(&wc)
}

pub fn hinstance() -> HINSTANCE {
    unsafe { winapi::um::libloaderapi::GetModuleHandleW(std::ptr::null()) }
}

/// Replaces text of a single-line edit with the archive path.
pub unsafe fn focus(hwnd: HWND) {
    SetFocus(hwnd);
}
