//! Per-user settings kept under HKCU\Software\WinrarX.

use crate::util::wide;
use winapi::shared::minwindef::{DWORD, HKEY};
use winapi::um::winreg::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY_CURRENT_USER,
};
use winapi::um::winnt::{KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE};

const ROOT: &str = "Software\\WinrarX";
const SUCCESS: i32 = 0;

pub fn get(name: &str) -> Option<u32> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(ROOT).as_ptr(), 0, KEY_READ, &mut key) != SUCCESS {
            return None;
        }
        let mut value: DWORD = 0;
        let mut size: DWORD = 4;
        let mut kind: DWORD = 0;
        let ok = RegQueryValueExW(
            key,
            wide(name).as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            &mut value as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(key);
        if ok == SUCCESS && kind == REG_DWORD {
            Some(value)
        } else {
            None
        }
    }
}

pub fn set(name: &str, value: u32) {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let mut disposition: DWORD = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(ROOT).as_ptr(),
            0,
            std::ptr::null_mut(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null_mut(),
            &mut key,
            &mut disposition,
        ) != SUCCESS
        {
            return;
        }
        let kind = REG_DWORD;
        RegSetValueExW(
            key,
            wide(name).as_ptr(),
            0,
            kind,
            &value as *const u32 as *const u8,
            4,
        );
        RegCloseKey(key);
    }
}
