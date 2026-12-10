//! Modal dialogs: Add to archive, Extract to, text/password input and the
//! progress dialog used by long archive operations.

use crate::archive::Progress;
use crate::ui;
use crate::util;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use winapi::shared::minwindef::{LPARAM, WPARAM};
use winapi::shared::windef::{HFONT, HWND};
use winapi::um::commctrl::{PBM_SETPOS, PBM_SETRANGE32, PBS_SMOOTH};
use winapi::um::wingdi::DeleteObject;
use winapi::um::winuser::*;

pub struct AddOptions {
    pub archive: PathBuf,
    pub level: i32,
    pub password: Option<String>,
    pub delete_after: bool,
}

struct AddState {
    hwnd: HWND,
    parent: HWND,
    font: HFONT,
    edit: HWND,
    level: HWND,
    pwd: HWND,
    del: HWND,
    result: Option<AddOptions>,
    initial_dir: PathBuf,
    initial_name: String,
}

const ID_OK: i32 = 1;
const ID_CANCEL: i32 = 2;
const ID_BROWSE: i32 = 3;

unsafe extern "system" fn add_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AddState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as i32;
            match id {
                ID_OK => {
                    let name = ui::get_text(st.edit).trim().to_string();
                    if name.is_empty() {
                        util::warning(hwnd, "Enter an archive name.");
                        return 0;
                    }
                    let mut path = PathBuf::from(name);
                    if path.extension().is_none() {
                        path.set_extension("zip");
                    }
                    if path.is_relative() {
                        path = st.initial_dir.join(path);
                    }
                    if path.exists() {
                        if !util::confirm(hwnd, &format!("{} already exists.\nReplace it?", path.display()), "WinrarX") {
                            return 0;
                        }
                        let _ = std::fs::remove_file(&path);
                    }
                    let levels = [0, 1, 3, 6, 7, 9];
                    let idx = ui::combo_sel(st.level).clamp(0, 5) as usize;
                    let pwd = ui::get_text(st.pwd);
                    st.result = Some(AddOptions {
                        archive: path,
                        level: levels[idx],
                        password: if pwd.is_empty() { None } else { Some(pwd) },
                        delete_after: ui::button_checked(st.del),
                    });
                    DestroyWindow(hwnd);
                }
                ID_CANCEL => {
                    DestroyWindow(hwnd);
                }
                ID_BROWSE => {
                    let name = ui::get_text(st.edit);
                    let initial = PathBuf::from(&name);
                    let dir = if initial.is_absolute() {
                        initial.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| st.initial_dir.clone())
                    } else {
                        st.initial_dir.clone()
                    };
                    let file_name = PathBuf::from(&name)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| st.initial_name.clone());
                    if let Some(p) = util::save_file_dialog(
                        hwnd,
                        "Archive name",
                        Some(&dir),
                        &file_name,
                        "zip",
                        &[("ZIP archives (*.zip)", "*.zip"), ("All files (*.*)", "*.*")],
                    ) {
                        ui::set_text(st.edit, &p.to_string_lossy());
                    }
                }
                _ => {}
            }
            0
        }
        WM_KEYDOWN => {
            if wp == VK_ESCAPE as usize {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn add_dialog(parent: HWND, font: HFONT, initial_dir: &PathBuf, initial_name: &str) -> Option<AddOptions> {
    unsafe {
        ui::register_class("WinrarXAddDlg", add_proc, ui::hinstance());
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            util::wide("WinrarXAddDlg").as_ptr(),
            util::wide("Archive name and parameters").as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            540,
            340,
            parent,
            std::ptr::null_mut(),
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }

        ui::make_static(hwnd, font, "Archive name:", 16, 20, 200, 18);
        let edit = ui::make_edit(hwnd, font, "", 16, 42, 400, 24, false);
        ui::make_button(hwnd, font, "Browse...", 424, 41, 92, 26, ID_BROWSE, false);

        ui::make_static(hwnd, font, "Archive format:", 16, 84, 120, 18);
        let fmt = ui::make_combo(hwnd, font, 140, 80, 140, 200, 20);
        ui::combo_add(fmt, "ZIP");
        ui::combo_set(fmt, 0);

        ui::make_static(hwnd, font, "Compression method:", 310, 84, 150, 18);
        let level = ui::make_combo(hwnd, font, 310, 80, 206, 200, 21);
        for m in ["Store", "Fastest", "Fast", "Normal", "Good", "Best"] {
            ui::combo_add(level, m);
        }
        ui::combo_set(level, 3);

        ui::make_static(hwnd, font, "Password:", 16, 122, 100, 18);
        let pwd = ui::make_edit(hwnd, font, "", 140, 118, 200, 24, true);

        let del = ui::make_checkbox(hwnd, font, "Delete files after archiving", 16, 158, 300, 22, 22);

        ui::make_static(
            hwnd,
            font,
            "WinrarX creates ZIP archives. RAR creation is available in WinRAR.",
            16,
            196,
            480,
            18,
        );

        ui::make_button(hwnd, font, "OK", 336, 262, 90, 30, ID_OK, true);
        ui::make_button(hwnd, font, "Cancel", 438, 262, 90, 30, ID_CANCEL, false);

        let default_path = initial_dir.join(initial_name);
        ui::set_text(edit, &default_path.to_string_lossy());

        let mut state = AddState {
            hwnd,
            parent,
            font,
            edit,
            level,
            pwd,
            del,
            result: None,
            initial_dir: initial_dir.clone(),
            initial_name: initial_name.to_string(),
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut AddState as isize);
        EnableWindow(parent, 0);
        ui::center_on(parent, hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(edit);

        let mut msg: MSG = std::mem::zeroed();
        while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        let _ = state.font;
        state.result
    }
}

struct ExtractState {
    hwnd: HWND,
    parent: HWND,
    font: HFONT,
    edit: HWND,
    result: Option<PathBuf>,
    initial: PathBuf,
}

const ID_EXT_BROWSE: i32 = 4;

unsafe extern "system" fn extract_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ExtractState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as i32;
            match id {
                ID_OK => {
                    let text = ui::get_text(st.edit).trim().to_string();
                    if text.is_empty() {
                        util::warning(hwnd, "Choose a destination folder.");
                        return 0;
                    }
                    let path = PathBuf::from(text);
                    if std::fs::create_dir_all(&path).is_err() {
                        util::error(hwnd, &format!("Cannot create folder:\n{}", path.display()));
                        return 0;
                    }
                    st.result = Some(path);
                    DestroyWindow(hwnd);
                }
                ID_CANCEL => {
                    DestroyWindow(hwnd);
                }
                ID_EXT_BROWSE => {
                    if let Some(p) = folder_picker(hwnd, Some(&st.initial)) {
                        ui::set_text(st.edit, &p.to_string_lossy());
                    }
                }
                _ => {}
            }
            0
        }
        WM_KEYDOWN => {
            if wp == VK_ESCAPE as usize {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn extract_dialog(parent: HWND, font: HFONT, initial: &PathBuf) -> Option<PathBuf> {
    unsafe {
        ui::register_class("WinrarXExtractDlg", extract_proc, ui::hinstance());
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            util::wide("WinrarXExtractDlg").as_ptr(),
            util::wide("Extraction path and options").as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            520,
            190,
            parent,
            std::ptr::null_mut(),
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        ui::make_static(hwnd, font, "Extract to:", 16, 22, 120, 18);
        let edit = ui::make_edit(hwnd, font, &initial.to_string_lossy(), 16, 44, 380, 24, false);
        ui::make_button(hwnd, font, "Browse...", 404, 43, 84, 26, ID_EXT_BROWSE, false);
        ui::make_button(hwnd, font, "OK", 306, 96, 88, 30, ID_OK, true);
        ui::make_button(hwnd, font, "Cancel", 400, 96, 88, 30, ID_CANCEL, false);

        let mut state = ExtractState {
            hwnd,
            parent,
            font,
            edit,
            result: None,
            initial: initial.clone(),
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut ExtractState as isize);
        EnableWindow(parent, 0);
        ui::center_on(parent, hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(edit);

        let mut msg: MSG = std::mem::zeroed();
        while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        let _ = state.font;
        state.result
    }
}

struct InputState {
    hwnd: HWND,
    font: HFONT,
    edit: HWND,
    result: Option<String>,
}

unsafe extern "system" fn input_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut InputState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as i32;
            match id {
                ID_OK => {
                    st.result = Some(ui::get_text(st.edit));
                    DestroyWindow(hwnd);
                }
                ID_CANCEL => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_KEYDOWN => {
            if wp == VK_ESCAPE as usize {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn input_dialog(
    parent: HWND,
    font: HFONT,
    title: &str,
    label: &str,
    initial: &str,
    password: bool,
) -> Option<String> {
    unsafe {
        ui::register_class("WinrarXInputDlg", input_proc, ui::hinstance());
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            util::wide("WinrarXInputDlg").as_ptr(),
            util::wide(title).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            460,
            170,
            parent,
            std::ptr::null_mut(),
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        ui::make_static(hwnd, font, label, 16, 18, 420, 20);
        let edit = ui::make_edit(hwnd, font, initial, 16, 44, 420, 24, password);
        ui::make_button(hwnd, font, "OK", 250, 88, 88, 30, ID_OK, true);
        ui::make_button(hwnd, font, "Cancel", 348, 88, 88, 30, ID_CANCEL, false);

        let mut state = InputState { hwnd, font, edit, result: None };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut InputState as isize);
        EnableWindow(parent, 0);
        ui::center_on(parent, hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL as u32, 0, -1);

        let mut msg: MSG = std::mem::zeroed();
        while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        let _ = state.font;
        state.result
    }
}

struct ProgState {
    hwnd: HWND,
    prog: Arc<Progress>,
    done: Arc<AtomicBool>,
    label: HWND,
    bar: HWND,
    btn: HWND,
    font: HFONT,
}

const ID_PROG_CANCEL: i32 = 5;

unsafe extern "system" fn prog_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProgState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_COMMAND => {
            if (wp & 0xffff) as i32 == ID_PROG_CANCEL {
                st.prog.cancel();
                ui::set_text(st.label, "Cancelling...");
                EnableWindow(st.btn, 0);
            }
            0
        }
        WM_CLOSE => {
            st.prog.cancel();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn progress<F, T>(parent: HWND, font: HFONT, title: &str, work: F) -> Result<T, String>
where
    F: FnOnce(Arc<Progress>) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    unsafe {
        ui::register_class("WinrarXProgressDlg", prog_proc, ui::hinstance());
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            util::wide("WinrarXProgressDlg").as_ptr(),
            util::wide(title).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            480,
            170,
            parent,
            std::ptr::null_mut(),
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err("Cannot create the progress window.".to_string());
        }
        let label = ui::make_static(hwnd, font, "Preparing...", 16, 16, 440, 22);
        let bar = CreateWindowExW(
            0,
            util::wide("msctls_progress32").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | PBS_SMOOTH,
            16,
            46,
            440,
            22,
            hwnd,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let btn = ui::make_button(hwnd, font, "Cancel", 356, 86, 100, 30, ID_PROG_CANCEL, false);

        let prog = Progress::new(0);
        let done = Arc::new(AtomicBool::new(false));
        let result_slot: Arc<Mutex<Option<Result<T, String>>>> = Arc::new(Mutex::new(None));
        let worker_prog = prog.clone();
        let worker_done = done.clone();
        let worker_result = result_slot.clone();
        thread::spawn(move || {
            let r = work(worker_prog);
            if let Ok(mut slot) = worker_result.lock() {
                *slot = Some(r);
            }
            worker_done.store(true, Ordering::SeqCst);
        });

        let mut state = ProgState { hwnd, prog: prog.clone(), done: done.clone(), label, bar, btn, font };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut ProgState as isize);
        EnableWindow(parent, 0);
        ui::center_on(parent, hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SendMessageW(bar, PBM_SETRANGE32, 0, 1000);

        let mut msg: MSG = std::mem::zeroed();
        loop {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if done.load(Ordering::SeqCst) {
                break;
            }
            let total = prog.total();
            let pos = prog.pos();
            let frac = if total == 0 { 0 } else { ((pos.min(total) * 1000) / total) as usize };
            SendMessageW(bar, PBM_SETPOS, frac, 0);
            let txt = prog.text();
            let shown = if txt.is_empty() { "Working...".to_string() } else { txt };
            ui::set_text(label, &shown);
            winapi::um::synchapi::Sleep(15);
        }
        // Drain messages so the final state paints once.
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DestroyWindow(hwnd);
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        let _ = state.font;
        let r = result_slot.lock().ok().and_then(|mut s| s.take());
        r.unwrap_or_else(|| Err("The operation did not start.".to_string()))
    }
}

/// Convenience wrapper used by the main window for "operation finished" info.
pub fn operation_result(parent: HWND, res: Result<String, String>) {
    match res {
        Ok(_) => {}
        Err(e) if e == crate::archive::CANCELLED => {}
        Err(e) => util::error(parent, &e),
    }
}

// ---- folder picker -----------------------------------------------------

struct FolderState {
    hwnd: HWND,
    list: HWND,
    edit: HWND,
    current: PathBuf,
    entries: Vec<PathBuf>,
    result: Option<PathBuf>,
    font: HFONT,
}

const ID_FOLDER_OK: i32 = 31;
const ID_FOLDER_CANCEL: i32 = 32;
const ID_FOLDER_UP: i32 = 33;
const ID_FOLDER_LIST: i32 = 34;

unsafe fn folder_fill(st: &mut FolderState) {
    SendMessageW(st.list, LB_RESETCONTENT, 0, 0);
    st.entries.clear();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&st.current) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    dirs.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    for p in dirs {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let w = util::wide(&name);
        SendMessageW(st.list, LB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        st.entries.push(p);
    }
    ui::set_text(st.edit, &st.current.to_string_lossy());
    if !st.entries.is_empty() {
        SendMessageW(st.list, LB_SETCURSEL, 0, 0);
    }
}

unsafe extern "system" fn folder_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FolderState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as i32;
            let code = ((wp >> 16) & 0xffff) as i32;
            if id == ID_FOLDER_LIST && code == LBN_DBLCLK as i32 {
                let sel = SendMessageW(st.list, LB_GETCURSEL, 0, 0) as isize;
                if sel >= 0 {
                    if let Some(p) = st.entries.get(sel as usize).cloned() {
                        st.current = p;
                        folder_fill(st);
                    }
                }
                return 0;
            }
            match id {
                ID_FOLDER_OK => {
                    st.result = Some(st.current.clone());
                    DestroyWindow(hwnd);
                }
                ID_FOLDER_CANCEL => {
                    DestroyWindow(hwnd);
                }
                ID_FOLDER_UP => {
                    if let Some(parent) = st.current.parent() {
                        st.current = parent.to_path_buf();
                        folder_fill(st);
                    }
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn folder_picker(parent: HWND, initial: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let font = ui::create_font(13);
        ui::register_class("WinrarXFolderDlg", folder_proc, ui::hinstance());
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            util::wide("WinrarXFolderDlg").as_ptr(),
            util::wide("Select a folder").as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            520,
            420,
            parent,
            std::ptr::null_mut(),
            ui::hinstance(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            DeleteObject(font as _);
            return None;
        }
        ui::make_static(hwnd, font, "Folder:", 12, 14, 60, 18);
        let edit = ui::make_edit(hwnd, font, "", 12, 34, 420, 24, false);
        let up = ui::make_button(hwnd, font, "Up", 440, 33, 62, 26, ID_FOLDER_UP, false);
        let list = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            util::wide("LISTBOX").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT,
            12,
            68,
            490,
            262,
            hwnd,
            ID_FOLDER_LIST as winapi::shared::windef::HMENU,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        ui::set_font(list, font);
        ui::make_button(hwnd, font, "OK", 320, 344, 88, 30, ID_FOLDER_OK, true);
        ui::make_button(hwnd, font, "Cancel", 414, 344, 88, 30, ID_FOLDER_CANCEL, false);

        let start = initial
            .filter(|p| p.is_dir())
            .map(|p| p.to_path_buf())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("C:\\"));
        let mut state = FolderState {
            hwnd,
            list,
            edit,
            current: start,
            entries: Vec::new(),
            result: None,
            font,
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut state as *mut FolderState as isize);
        EnableWindow(parent, 0);
        ui::center_on(parent, hwnd);
        folder_fill(&mut state);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(list);
        let _ = up;

        let mut msg: MSG = std::mem::zeroed();
        while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        DeleteObject(font as _);
        state.result
    }
}
