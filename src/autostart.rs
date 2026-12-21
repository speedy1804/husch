//! Autostart ueber den ueblichen Eintrag im eigenen Benutzerkonto (HKCU\...\Run).
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Hier merkt sich Windows, was im Task-Manager deaktiviert wurde.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Husch");

fn command() -> Option<String> {
    Some(format!("\"{}\" --hidden", std::env::current_exe().ok()?.display()))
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
    if command() != Some(String::from_utf16_lossy(&buf[..len])) {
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
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
            return true;
        }
        let Some(c) = command() else { return false };
        let v: Vec<u16> = c.encode_utf16().chain([0]).collect();
        let size = (v.len() * 2) as u32;
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr() as _), size) == ERROR_SUCCESS
    }
}

/// Beim allerersten Start aus dem festen Programmordner einschalten, aus Testordnern nicht.
pub fn first_run() {
    let home = std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Programs\\Husch"));
    if let (Some(home), Ok(exe)) = (home, std::env::current_exe())
        && exe.parent() == Some(home.as_path())
    {
        set(true);
    }
}
