//! Per-user file type registration.
//!
//! Since Windows 8 the shell resolves an extension through
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\<ext>\UserChoice`
//! and only accepts that key when its `Hash` value matches one derived from the
//! user SID, the extension, the ProgId and a coarse timestamp. Without a valid
//! hash Windows ignores the association and shows the "How do you want to open
//! this file?" prompt, even when `HKCU\Software\Classes\.<ext>` names the ProgId.
//! The hash algorithm below is the one SetUserFTA reverse engineered; it is used
//! here so the installer can make WinrarX the default reader without asking the
//! user to click through Default Apps.
//!
//! Everything is written under `HKEY_CURRENT_USER`, so no elevation is needed.

use std::path::Path;
use winapi::shared::minwindef::{DWORD, HKEY};
use winapi::um::handleapi::CloseHandle;
use winapi::um::processthreadsapi::{GetCurrentProcess, OpenProcessToken};
use winapi::um::securitybaseapi::GetTokenInformation;
use winapi::um::winnt::{
    KEY_READ, KEY_WRITE, PSID, REG_SZ, SID, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use winapi::um::winreg::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
};

use crate::util;

/// winapi 0.3.9 does not expose `SHChangeNotify`, so it is declared here.
#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(
        event: i32,
        flags: u32,
        item1: *const std::ffi::c_void,
        item2: *const std::ffi::c_void,
    );
}

/// Registry calls answer 0 when they succeed; winapi types them as `LONG`.
const SUCCESS: i32 = 0;
/// `KEY_ENUMERATE_SUB_KEYS`; winapi keeps it in `winnt`, which this module does
/// not import wholesale.
const ENUMERATE_SUB_KEYS: DWORD = 0x0008;
/// NON_VOLATILE, which is zero.
const NON_VOLATILE: DWORD = 0;

/// The types WinrarX can open, with the ProgId and the description shown by the
/// shell.
pub const TYPES: &[(&str, &str, &str)] = &[
    ("zip", "WinrarX.zip", "ZIP archive"),
    ("rar", "WinrarX.rar", "RAR archive"),
    ("7z", "WinrarX.7z", "7z archive"),
    ("tar", "WinrarX.tar", "TAR archive"),
    ("gz", "WinrarX.gz", "GZip archive"),
    ("tgz", "WinrarX.tgz", "Compressed TAR archive"),
];

const APP_KEY: &str = "Software\\WinrarX";
const CLASSES: &str = "Software\\Classes";
const FILE_EXTS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts";
const EXPERIENCE: &str =
    "user choice set via windows user experience {d18b6dd5-6124-4341-9318-804003bafa0b}";

// ---------------------------------------------------------------- entry points

/// Registers every supported type for the current user and makes WinrarX the
/// default program for them.
pub fn register(exe: &Path) -> Result<(), String> {
    let exe = exe.to_string_lossy().to_string();
    let icon = format!("\"{}\",0", exe);
    let command = format!("\"{}\" \"%1\"", exe);

    for &(ext, progid, desc) in TYPES {
        let key = format!("{}\\{}", CLASSES, progid);
        write_sz(&key, "", desc)?;
        write_sz(&format!("{}\\DefaultIcon", key), "", &icon)?;
        write_sz(&format!("{}\\shell\\open\\command", key), "", &command)?;

        let ext_key = format!("{}\\{}", CLASSES, dotted(ext));
        write_sz(&format!("{}\\OpenWithProgids", ext_key), progid, "")?;
    }

    write_sz("Software\\RegisteredApplications", "WinrarX", &format!("{}\\Capabilities", APP_KEY))?;
    write_sz(&format!("{}\\Capabilities", APP_KEY), "ApplicationName", "WinrarX")?;
    write_sz(
        &format!("{}\\Capabilities", APP_KEY),
        "ApplicationDescription",
        "WinrarX archive manager",
    )?;
    write_sz(&format!("{}\\Capabilities", APP_KEY), "ApplicationIcon", &icon)?;

    for &(ext, progid, _) in TYPES {
        set_default(ext, progid)?;
    }

    notify_shell();
    Ok(())
}

/// Points one extension at a ProgId.
///
/// On Windows 10 and Windows 11 up to 23H2 the shell honours the UserChoice key
/// together with the hash below. Windows 11 24H2 added `UserChoiceLatest` with a
/// machine-bound hash and a protection driver, and it *ignores* the legacy key;
/// worse, a legacy key left behind makes launching the file do nothing at all
/// instead of asking which app to use. So on those builds no UserChoice is
/// written: the ProgId still appears in "Open with" and in Default Apps, where
/// the user confirms once and Windows then stores a key it accepts.
pub fn set_default(ext: &str, progid: &str) -> Result<(), String> {
    let ext_key = format!("{}\\{}", CLASSES, dotted(ext));
    write_sz(&ext_key, "", progid)?;
    write_sz(&format!("{}\\Capabilities\\FileAssociations", APP_KEY), &dotted(ext), progid)?;

    let choice = format!("{}\\{}\\UserChoice", FILE_EXTS, dotted(ext));
    if !legacy_user_choice_supported() {
        if read_sz(HKEY_CURRENT_USER, &choice, "ProgId").as_deref() == Some(progid) {
            delete_tree(&choice);
        }
        return Ok(());
    }

    let time = current_time_hex();
    let sid = user_sid()?;
    let hash = user_choice_hash(ext, progid, &time, &sid);

    // A UserChoice key installed by an earlier default may carry a deny-write
    // ACL; deleting and recreating it drops the restriction.
    delete_tree(&choice);
    write_sz(&choice, "ProgId", progid)?;
    write_sz(&choice, "Hash", &hash)?;
    Ok(())
}

/// True while Windows still validates the legacy UserChoice hash, that is on
/// builds before the 24H2 `AppDefaultHashRotation` change. An unreadable build
/// number is treated as "not supported", so an installer never leaves behind a
/// key that would break launching.
fn legacy_user_choice_supported() -> bool {
    const KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    read_sz(HKEY_LOCAL_MACHINE, KEY, "CurrentBuildNumber")
        .and_then(|s| s.parse::<u32>().ok())
        .map(|build| build < 26100)
        .unwrap_or(false)
}

/// Removes the registration. A default the user picked later (a different
/// ProgId) is left alone.
pub fn unregister() -> Result<(), String> {
    for &(ext, progid, _) in TYPES {
        let ext_key = format!("{}\\{}", CLASSES, dotted(ext));
        if read_sz(HKEY_CURRENT_USER, &ext_key, "").as_deref() == Some(progid) {
            delete_value(&ext_key, "");
        }
        delete_value(&format!("{}\\OpenWithProgids", ext_key), progid);

        let choice = format!("{}\\{}\\UserChoice", FILE_EXTS, dotted(ext));
        if read_sz(HKEY_CURRENT_USER, &choice, "ProgId").as_deref() == Some(progid) {
            unsafe {
                let path = util::wide(&choice);
                RegDeleteKeyW(HKEY_CURRENT_USER, path.as_ptr());
            }
        }

        delete_tree(&format!("{}\\{}", CLASSES, progid));
    }

    delete_value("Software\\RegisteredApplications", "WinrarX");
    delete_tree(APP_KEY);
    notify_shell();
    Ok(())
}

/// Called by `--associate` before the window exists, so failures have nowhere to
/// go but a log file next to the user's temp directory.
pub fn run_command(associate: bool, exe: &Path) -> i32 {
    let result = if associate { register(exe) } else { unregister() };
    match result {
        Ok(()) => 0,
        Err(e) => {
            let log = std::env::temp_dir().join("WinrarX-assoc.log");
            let text = format!("{}\n", e);
            let _ = std::fs::write(log, text);
            1
        }
    }
}

fn dotted(ext: &str) -> String {
    if ext.starts_with('.') {
        ext.to_string()
    } else {
        format!(".{}", ext)
    }
}

// ---------------------------------------------------------------- user choice

/// The UserChoice `Hash` for one extension.
pub fn user_choice_hash(ext: &str, progid: &str, time_hex: &str, sid: &str) -> String {
    let ext = dotted(ext);
    let data = format!("{}{}{}{}{}\0", ext, sid, progid, time_hex, EXPERIENCE).to_lowercase();

    let mut utf16 = Vec::with_capacity(data.len() * 2);
    for unit in data.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let digest = md5(&utf16);
    let mixed = mix(&digest, data.as_bytes());
    base64(&mixed.to_le_bytes())
}

/// Current time in the coarse 600 000 000 tick units Windows hashes.
fn current_time_hex() -> String {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    // 100 ns ticks since 1601-01-01, at 10^7 ticks per second.
    let filetime = since_epoch / 100 + 116_444_736_000_000_000;
    let coarse = filetime / 600_000_000 * 600_000_000;
    format!("{:016X}", coarse)
}

fn mix(digest: &[u8; 16], data: &[u8]) -> u64 {
    let md5_1 = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) | 1;
    let md5_2 = u32::from_le_bytes([digest[4], digest[5], digest[6], digest[7]]) | 1;

    let (mut x1, mut x2, mut y1, mut y2) = (0u32, 0u32, 0u32, 0u32);
    let calc = |a: u32, b: u32, c: u32| a.wrapping_mul(c).wrapping_add(b.wrapping_mul(c >> 16));

    for i in 0..data.len() / 4 {
        let d = data[i * 4] as u32 | ((data[i * 4 + 1] as u32) << 16);

        let mut x0 = d.wrapping_add(x1);
        x1 = md5_1.wrapping_mul(x0);
        x0 = calc(0x69FB_0000, 0xEF05_69FB, x0);
        x1 = x1.wrapping_add(x0);
        x1 = calc(0x79F8_A395, 0x689B_6B9F, x1);
        x1 = calc(0xEA97_0001, 0xC3EF_EA97, x1);

        let mut y0 = d.wrapping_add(y1);
        y1 = md5_1.wrapping_mul(y0);
        y1 = calc(0xB111_0000, 0xCF98_B111, y1);
        y1 = calc(0x5B9F_0000, 0x8708_5B9F, y1);
        y1 = calc(0xB96D_0000, 0x12CE_B96D, y1);
        y1 = calc(0x1D83_0000, 0x257E_1D83, y1);

        x2 = x1.wrapping_add(x2);
        y2 = y1.wrapping_add(y2);

        let d = data[i * 4 + 2] as u32 | ((data[i * 4 + 3] as u32) << 16);

        let mut x0 = d.wrapping_add(x1);
        x1 = md5_2.wrapping_mul(x0);
        x0 = calc(0x13DB_0000, 0xC317_13DB, x0);
        x1 = x1.wrapping_add(x0);
        x1 = calc(0x59C3_AF2D, 0xDDCD_1F0F, x1);
        x1 = calc(0x1EC9_0001, 0x35BD_1EC9, x1);
        x2 = x1.wrapping_add(x2);

        let mut y0 = d.wrapping_add(y1);
        y1 = md5_2.wrapping_mul(y0);
        y1 = calc(0x16F5_0000, 0xA274_16F5, y1);
        y1 = calc(0x96FF_0000, 0xD383_96FF, y1);
        y1 = calc(0x2B89_0000, 0x7C93_2B89, y1);
        y1 = calc(0x9F69_0000, 0xBFA4_9F69, y1);
        y2 = y1.wrapping_add(y2);
    }

    let h1 = (x1 ^ y1) as u64;
    let h2 = (x2 ^ y2) as u64;
    (h2 << 32) | h1
}

fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

// ---------------------------------------------------------------- md5

fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = input.to_vec();
    let bits = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);

    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }

        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f
                .wrapping_add(a)
                .wrapping_add(K[i])
                .wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

// ---------------------------------------------------------------- sid

/// The current user's SID in `S-1-5-...` form.
pub fn user_sid() -> Result<String, String> {
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err("OpenProcessToken failed".to_string());
        }
        let mut len: DWORD = 0;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr() as *mut _,
            len,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return Err("GetTokenInformation failed".to_string());
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        Ok(format_sid(user.User.Sid))
    }
}

unsafe fn format_sid(sid: PSID) -> String {
    let sid = sid as *const SID;
    let count = (*sid).SubAuthorityCount as usize;
    let authority = (*sid)
        .IdentifierAuthority
        .Value
        .iter()
        .fold(0u64, |acc, b| (acc << 8) | *b as u64);
    let subs = std::slice::from_raw_parts((*sid).SubAuthority.as_ptr(), count);
    let mut out = format!("S-{}-{}", (*sid).Revision, authority);
    for sub in subs {
        out.push('-');
        out.push_str(&sub.to_string());
    }
    out
}

// ---------------------------------------------------------------- registry

fn notify_shell() {
    unsafe {
        SHChangeNotify(
            0x0800_0000,
            0,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

fn write_sz(path: &str, name: &str, value: &str) -> Result<(), String> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let path_w = util::wide(path);
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            path_w.as_ptr(),
            0,
            std::ptr::null_mut(),
            NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null_mut(),
            &mut key,
            std::ptr::null_mut(),
        );
        if rc != SUCCESS {
            return Err(format!("create {} failed ({})", path, rc));
        }
        let name_w = util::wide(name);
        let value_w = util::wide(value);
        let rc = RegSetValueExW(
            key,
            name_w.as_ptr(),
            0,
            REG_SZ,
            value_w.as_ptr() as *const u8,
            (value_w.len() * 2) as DWORD,
        );
        RegCloseKey(key);
        if rc != SUCCESS {
            return Err(format!("set {}\\{} failed ({})", path, name, rc));
        }
        Ok(())
    }
}

fn read_sz(root: HKEY, path: &str, name: &str) -> Option<String> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let path_w = util::wide(path);
        if RegOpenKeyExW(root, path_w.as_ptr(), 0, KEY_READ, &mut key) != SUCCESS
        {
            return None;
        }
        let name_w = util::wide(name);
        let mut kind: DWORD = 0;
        let mut len: DWORD = 0;
        let rc = RegQueryValueExW(
            key,
            name_w.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut len,
        );
        // A size query answers ERROR_MORE_DATA together with the needed length.
        if (rc != SUCCESS && rc != 234) || len == 0 {
            RegCloseKey(key);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let rc = RegQueryValueExW(
            key,
            name_w.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buf.as_mut_ptr(),
            &mut len,
        );
        RegCloseKey(key);
        if rc != SUCCESS {
            return None;
        }
        let wide: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|c| *c != 0)
            .collect();
        Some(String::from_utf16_lossy(&wide))
    }
}

fn delete_value(path: &str, name: &str) {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let path_w = util::wide(path);
        if RegOpenKeyExW(HKEY_CURRENT_USER, path_w.as_ptr(), 0, KEY_WRITE, &mut key) != SUCCESS
        {
            return;
        }
        let name_w = util::wide(name);
        RegDeleteValueW(key, name_w.as_ptr());
        RegCloseKey(key);
    }
}

/// Deletes a key and everything under it; `RegDeleteKeyW` alone refuses a key
/// that still has subkeys.
fn delete_tree(path: &str) {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let path_w = util::wide(path);
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            path_w.as_ptr(),
            0,
            KEY_READ | ENUMERATE_SUB_KEYS,
            &mut key,
        ) != SUCCESS
        {
            return;
        }

        let mut children = Vec::new();
        let mut index: DWORD = 0;
        loop {
            let mut name = [0u16; 256];
            let mut len: DWORD = name.len() as DWORD;
            let rc = RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if rc != SUCCESS {
                break;
            }
            children.push(String::from_utf16_lossy(&name[..len as usize]));
            index += 1;
        }
        RegCloseKey(key);

        for child in children {
            delete_tree(&format!("{}\\{}", path, child));
        }
        let path_w = util::wide(path);
        RegDeleteKeyW(HKEY_CURRENT_USER, path_w.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vectors produced by the C# reference implementation of SetUserFTA (the
    // PowerShell port overflows to double on the multiplications and gets it
    // wrong). The SID is part of the hashed input, so they are stable.
    const SID: &str = "S-1-5-21-1084833801-2972979741-3117920444-1001";
    const TIME: &str = "0000000000000000";

    #[test]
    fn user_choice_hash_matches_reference() {
        let cases = [
            ("zip", "WinrarX.zip", "JMY6opIksBo="),
            ("txt", "txtfile", "Gv1MG02HRio="),
            ("rar", "WinrarX.rar", "wpaygB4fVyI="),
            ("7z", "WinrarX.7z", "vxEBNLKWYlA="),
            ("tar", "WinrarX.tar", "IYweJS5X0RU="),
            ("gz", "WinrarX.gz", "FDz0e7TUlcY="),
            ("tgz", "WinrarX.tgz", "I5fDXTGM7dU="),
        ];
        for (ext, progid, expected) in cases {
            assert_eq!(user_choice_hash(ext, progid, TIME, SID), expected, "{}", ext);
        }
    }

    #[test]
    fn md5_known_vectors() {
        assert_eq!(
            md5(b""),
            [0xd4, 0x1d, 0x8c, 0xd9, 0x8f, 0x00, 0xb2, 0x04, 0xe9, 0x80, 0x09, 0x98, 0xec, 0xf8, 0x42, 0x7e]
        );
        assert_eq!(
            md5(b"abc"),
            [0x90, 0x01, 0x50, 0x98, 0x3c, 0xd2, 0x4f, 0xb0, 0xd6, 0x96, 0x3f, 0x7d, 0x28, 0xe1, 0x7f, 0x72]
        );
    }

    #[test]
    fn base64_samples() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
    }

    #[test]
    fn sid_is_available() {
        let sid = user_sid().expect("sid");
        assert!(sid.starts_with("S-1-5-"), "{}", sid);
    }
}


