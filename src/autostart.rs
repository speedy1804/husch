//! Autostart ueber den ueblichen Eintrag im eigenen Benutzerkonto (HKCU\...\Run).
use std::path::Path;
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Hier merkt sich Windows, was im Task-Manager deaktiviert wurde.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = if cfg!(feature = "dry") { w!("Husch-Test") } else { w!("Husch") };

fn command(exe: &Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

pub fn enabled() -> bool {
    let mut buf = [0u16; 1024];
    let mut n = size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut n))
    };
    if r != ERROR_SUCCESS {
        return false;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    if !std::env::current_exe().is_ok_and(|e| command(&e) == String::from_utf16_lossy(&buf[..len])) {
        return false;
    }
    let (mut flag, mut n) = ([0u8; 12], 12u32);
    let r = unsafe {
        let p = Some(flag.as_mut_ptr() as _);
        RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, p, Some(&mut n))
    };
    r != ERROR_SUCCESS || flag[0] & 1 == 0
}

pub fn set(on: bool) -> bool {
    std::env::current_exe().is_ok_and(|e| set_for(&e, on))
}

pub fn set_for(exe: &Path, on: bool) -> bool {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
            return true;
        }
        let v: Vec<u16> = command(exe).encode_utf16().chain([0]).collect();
        let size = (v.len() * 2) as u32;
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr() as _), size) == ERROR_SUCCESS
    }
}

/// Beim allerersten Start aus dem festen Programmordner einschalten, aus Testordnern nicht.
pub fn first_run() {
    if let (Some(home), Ok(exe)) = (crate::setup::home(), std::env::current_exe())
        && exe.parent() == Some(home.as_path())
    {
        set(true);
    }
}
