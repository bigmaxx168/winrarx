//! Win32 helpers, formatting and shell integration.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use winapi::shared::minwindef::{BOOL, DWORD, UINT};
use winapi::shared::windef::HWND;
use winapi::um::commdlg::{
    GetOpenFileNameW, GetSaveFileNameW, OPENFILENAMEW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OFN_ALLOWMULTISELECT,
};
use winapi::um::fileapi::FileTimeToLocalFileTime;
use winapi::um::shellapi::ShellExecuteW;
use winapi::um::timezoneapi::FileTimeToSystemTime;
use winapi::um::winbase::FORMAT_MESSAGE_FROM_SYSTEM;
use winapi::um::winnt::{FILE_ATTRIBUTE_DIRECTORY, HANDLE};
use winapi::um::winuser::{MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_YESNO, MB_ICONWARNING, SW_SHOWNORMAL};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn msgbox(hwnd: HWND, text: &str, title: &str, icon: UINT) {
    unsafe {
        MessageBoxW(hwnd, wide(text).as_ptr(), wide(title).as_ptr(), MB_OK | icon);
    }
}

pub fn error(hwnd: HWND, text: &str) {
    msgbox(hwnd, text, "WinrarX", MB_ICONERROR);
}

pub fn info(hwnd: HWND, text: &str) {
    msgbox(hwnd, text, "WinrarX", MB_ICONINFORMATION);
}

pub fn warning(hwnd: HWND, text: &str) {
    msgbox(hwnd, text, "WinrarX", MB_ICONWARNING);
}

pub fn confirm(hwnd: HWND, text: &str, title: &str) -> bool {
    unsafe {
        MessageBoxW(hwnd, wide(text).as_ptr(), wide(title).as_ptr(), MB_YESNO | MB_ICONWARNING)
            == 6 // IDYES
    }
}

/// Thousands separated byte count, WinRAR style ("1,234,567 bytes").
pub fn size_full(bytes: u64) -> String {
    let digits = bytes.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{} bytes", out)
}

/// Thousands separated digits without a unit ("1,234,567").
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Multi selection file picker.
pub fn open_files_dialog(hwnd: HWND, title: &str, initial: Option<&Path>) -> Vec<PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 65536];
        let filter = build_filter(&[("All files (*.*)", "*.*")]);
        let title_w = wide(title);
        let initial_w = initial.map(|p| wide(&p.to_string_lossy()));
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as DWORD;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as DWORD;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.Flags = OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY
            | OFN_ALLOWMULTISELECT;
        if let Some(init) = &initial_w {
            ofn.lpstrInitialDir = init.as_ptr();
        }
        if GetOpenFileNameW(&mut ofn) == 0 {
            return Vec::new();
        }
        let first_end = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let dir = from_wide(&buf[..first_end]);
        if first_end + 1 >= buf.len() || buf[first_end + 1] == 0 {
            return vec![PathBuf::from(dir)];
        }
        let mut out = Vec::new();
        let mut i = first_end + 1;
        while i < buf.len() && buf[i] != 0 {
            let start = i;
            while i < buf.len() && buf[i] != 0 {
                i += 1;
            }
            let name = from_wide(&buf[start..i]);
            out.push(PathBuf::from(&dir).join(name));
            i += 1;
        }
        out
    }
}

/// Short human readable size ("12 KB", "4.5 MB").
pub fn size_short(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{} B", bytes)
    } else if v >= 100.0 {
        format!("{:.0} {}", v, UNITS[u])
    } else {
        format!("{:.1} {}", v, UNITS[u])
    }
}

pub fn ratio(packed: u64, size: u64) -> String {
    if size == 0 {
        return "0%".to_string();
    }
    format!("{}%", packed.saturating_mul(100) / size)
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + if m <= 2 { 1 } else { 0 }) as i32, m, d)
}

const LOCALE_USER_DEFAULT: u32 = 0x0400;
const DATE_SHORTDATE: u32 = 0x0001;
const TIME_NOSECONDS: u32 = 0x0002;

/// Formats a SYSTEMTIME with the user's locale settings, the same way the
/// Explorer and WinRAR do ("12/9/2026 6:50 AM").
pub fn local_time_string(st: &winapi::um::minwinbase::SYSTEMTIME) -> String {
    unsafe {
        let mut date = [0u16; 128];
        let n = winapi::um::datetimeapi::GetDateFormatW(
            LOCALE_USER_DEFAULT,
            DATE_SHORTDATE,
            st,
            std::ptr::null(),
            date.as_mut_ptr(),
            date.len() as i32,
        );
        let mut time = [0u16; 128];
        let m = winapi::um::datetimeapi::GetTimeFormatW(
            LOCALE_USER_DEFAULT,
            TIME_NOSECONDS,
            st,
            std::ptr::null(),
            time.as_mut_ptr(),
            time.len() as i32,
        );
        if n <= 0 || m <= 0 {
            return String::new();
        }
        format!(
            "{} {}",
            from_wide(&date[..(n as usize - 1).min(date.len())]),
            from_wide(&time[..(m as usize - 1).min(time.len())])
        )
    }
}

/// Formats a Windows FILETIME (100ns ticks since 1601) in local time.
pub fn filetime_string(raw: u64) -> String {
    if raw == 0 {
        return String::new();
    }
    unsafe {
        let ft = winapi::shared::minwindef::FILETIME {
            dwLowDateTime: (raw & 0xffff_ffff) as u32,
            dwHighDateTime: (raw >> 32) as u32,
        };
        let mut local = std::mem::zeroed();
        FileTimeToLocalFileTime(&ft, &mut local);
        let mut st: winapi::um::minwinbase::SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&local, &mut st) == 0 {
            return String::new();
        }
        local_time_string(&st)
    }
}

/// Local time components (year, month, day, hour, minute, second).
pub fn system_time_parts(t: SystemTime) -> Option<(u16, u8, u8, u8, u8, u8)> {
    let d = t.duration_since(UNIX_EPOCH).ok()?;
    let raw = (d.as_secs() + 11_644_473_600) * 10_000_000 + d.subsec_nanos() as u64 / 100;
    unsafe {
        let ft = winapi::shared::minwindef::FILETIME {
            dwLowDateTime: (raw & 0xffff_ffff) as u32,
            dwHighDateTime: (raw >> 32) as u32,
        };
        let mut local = std::mem::zeroed();
        FileTimeToLocalFileTime(&ft, &mut local);
        let mut st: winapi::um::minwinbase::SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&local, &mut st) == 0 {
            return None;
        }
        Some((
            st.wYear as u16,
            st.wMonth as u8,
            st.wDay as u8,
            st.wHour as u8,
            st.wMinute as u8,
            (st.wSecond as u8).min(58),
        ))
    }
}

pub fn system_time_string(t: SystemTime) -> String {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => {
            let raw = (d.as_secs() + 11_644_473_600) * 10_000_000 + d.subsec_nanos() as u64 / 100;
            filetime_string(raw)
        }
        Err(_) => String::new(),
    }
}

pub fn dos_datetime_string(dt: &zip::DateTime) -> String {
    let mut st: winapi::um::minwinbase::SYSTEMTIME = unsafe { std::mem::zeroed() };
    st.wYear = dt.year();
    st.wMonth = dt.month() as u16;
    st.wDay = dt.day() as u16;
    st.wHour = dt.hour() as u16;
    st.wMinute = dt.minute() as u16;
    local_time_string(&st)
}

pub fn is_dir(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn is_dir_attr(attr: DWORD) -> bool {
    attr & FILE_ATTRIBUTE_DIRECTORY != 0
}

pub fn archive_filter() -> Vec<(&'static str, &'static str)> {
    vec![
        ("All archives", "*.zip;*.7z;*.rar;*.tar;*.gz;*.tgz;*.tar.gz;*.bz2;*.xz"),
        ("ZIP archives (*.zip)", "*.zip"),
        ("7-Zip archives (*.7z)", "*.7z"),
        ("RAR archives (*.rar)", "*.rar"),
        ("TAR archives (*.tar;*.gz;*.tgz)", "*.tar;*.gz;*.tgz"),
        ("All files (*.*)", "*.*"),
    ]
}

fn build_filter(pairs: &[(&str, &str)]) -> Vec<u16> {
    let mut v = Vec::new();
    for (label, pattern) in pairs {
        v.extend(label.encode_utf16());
        v.push(0);
        v.extend(pattern.encode_utf16());
        v.push(0);
    }
    v.push(0);
    v
}

pub fn open_file_dialog(hwnd: HWND, title: &str, initial: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let mut file_buf = [0u16; 2048];
        let filter = build_filter(&archive_filter());
        let title_w = wide(title);
        let initial_w = initial.map(|p| wide(&p.to_string_lossy()));
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as DWORD;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as DWORD;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY;
        if let Some(init) = &initial_w {
            ofn.lpstrInitialDir = init.as_ptr();
        }
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
        let s = from_wide(&file_buf);
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

pub fn save_file_dialog(
    hwnd: HWND,
    title: &str,
    initial: Option<&Path>,
    default_name: &str,
    default_ext: &str,
    pairs: &[(&str, &str)],
) -> Option<PathBuf> {
    unsafe {
        let mut file_buf = [0u16; 2048];
        let init = initial
            .map(|p| p.join(default_name).to_string_lossy().to_string())
            .unwrap_or_else(|| default_name.to_string());
        let init_w = wide(&init);
        for (i, c) in init_w.iter().enumerate().take(file_buf.len() - 1) {
            file_buf[i] = *c;
        }
        let filter = build_filter(pairs);
        let title_w = wide(title);
        let ext_w = wide(default_ext);
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as DWORD;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as DWORD;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.lpstrDefExt = ext_w.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT;
        if GetSaveFileNameW(&mut ofn) == 0 {
            return None;
        }
        let s = from_wide(&file_buf);
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

pub fn pick_folder(hwnd: HWND, _title: &str, initial: Option<&Path>) -> Option<PathBuf> {
    crate::dialogs::folder_picker(hwnd, initial)
}

/// Opens a web address in the default browser.
pub fn open_url(url: &str) {
    unsafe {
        let verb = wide("open");
        let target = wide(url);
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn shell_open(hwnd: HWND, path: &Path, args: Option<&str>) {
    unsafe {
        let file = wide(&path.to_string_lossy());
        let verb = wide("open");
        let args_w = args.map(wide);
        ShellExecuteW(
            hwnd,
            verb.as_ptr(),
            file.as_ptr(),
            args_w.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null()),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        );
    }
}

/// Rejects absolute paths, drive prefixes and `..` components from archive entries.
pub fn safe_join(root: &Path, name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let mut out = root.to_path_buf();
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') || part.starts_with('/') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

pub fn last_os_error(prefix: &str) -> String {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    unsafe {
        let mut buf = [0u16; 512];
        let len = winapi::um::winbase::FormatMessageW(
            FORMAT_MESSAGE_FROM_SYSTEM,
            std::ptr::null(),
            code as DWORD,
            0,
            buf.as_mut_ptr(),
            buf.len() as DWORD,
            std::ptr::null_mut(),
        );
        let msg = if len > 0 { from_wide(&buf) } else { format!("error {}", code) };
        format!("{}: {}", prefix, msg.trim())
    }
}

pub fn os_string(p: &Path) -> OsString {
    p.as_os_str().to_os_string()
}

pub fn hwnd_is_valid(hwnd: HWND) -> bool {
    unsafe { winapi::um::winuser::IsWindow(hwnd) != 0 }
}

#[allow(dead_code)]
pub fn bool32(v: bool) -> BOOL {
    if v {
        1
    } else {
        0
    }
}

#[allow(dead_code)]
pub fn handle_is_null(h: HANDLE) -> bool {
    h.is_null()
}

/// Extension check without allocating a lowercase copy of the whole path.
pub fn ext_is(path: &Path, ext: &str) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
        .unwrap_or(false)
}
