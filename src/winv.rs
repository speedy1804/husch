//! Win+V gehoert in Windows dem Explorer. Er laesst sich im eigenen Benutzerkonto anweisen, einzelne
//! Windows-Kombinationen nicht anzumelden, danach kann Husch sie ganz normal selbst nehmen.
//! Gelesen wird der Wert nur, wenn der Explorer startet.
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

/// Windows-Taste und V
pub const KEYS: (u32, u32) = (8, 0x56);

const ADVANCED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
const NAME: PCWSTR = if cfg!(feature = "dry") { w!("DisabledHotkeysHuschTest") } else { w!("DisabledHotkeys") };

/// Die Buchstaben, auf die der Explorer verzichten soll
fn read() -> Option<String> {
    let mut buf = [0u16; 256];
    let mut n = size_of_val(&buf) as u32;
    let kind = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, ADVANCED, NAME, kind, None, Some(buf.as_mut_ptr() as _), Some(&mut n)) };
    match r {
        ERROR_SUCCESS => Some(String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)])),
        ERROR_FILE_NOT_FOUND => Some(String::new()),
        // Unlesbares nicht ueberschreiben
        _ => None,
    }
}

/// Setzt oder entfernt nur das V, alles andere bleibt.
fn change(old: &str, on: bool) -> String {
    let has = old.contains(['v', 'V']);
    match on {
        true if has => old.into(),
        true => format!("{old}V"),
        false => old.replace(['v', 'V'], ""),
    }
}

/// Ist Win+V fuer Husch eingetragen? Gilt auch, solange der Explorer die Taste noch festhaelt.
pub fn taken(clip_key: (u32, u32)) -> bool {
    clip_key == KEYS && read().is_some_and(|s| s.contains(['v', 'V']))
}

/// Der Explorer verzichtet auf Win+V (oder nicht mehr), sobald er das naechste Mal startet.
pub fn set(on: bool) -> bool {
    let Some(old) = read() else { return false };
    let new = change(&old, on);
    if new == old {
        return true;
    }
    unsafe {
        if new.is_empty() {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, ADVANCED, NAME) == ERROR_SUCCESS;
        }
        let v: Vec<u16> = new.encode_utf16().chain([0]).collect();
        RegSetKeyValueW(HKEY_CURRENT_USER, ADVANCED, NAME, REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32) == ERROR_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn touches_only_v() {
        assert_eq!((change("", true), change("EV", true), change("SE", true)), ("V".into(), "EV".into(), "SEV".into()));
        assert_eq!((change("V", false), change("SVE", false), change("S", false)), ("".into(), "SE".into(), "S".into()));
    }
}
