//! Systembefehle: sperren, ausschalten, Papierkorb, Lautstaerke. Laufen im Hilfsprozess.
//! Husch erzwingt dabei nichts: Programme duerfen wie sonst auch nach Ungespeichertem fragen.
use crate::lang::tr;
use windows::{
    Win32::{
        Foundation::*,
        Security::*,
        System::{Power::SetSuspendState, Shutdown::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sys {
    Lock,
    Sleep,
    Hibernate,
    LogOff,
    Restart,
    Shutdown,
    EmptyBin,
    Mute,
    Louder,
    Quieter,
}

impl Sys {
    pub fn arg(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::Sleep => "sleep",
            Self::Hibernate => "hibernate",
            Self::LogOff => "logoff",
            Self::Restart => "restart",
            Self::Shutdown => "shutdown",
            Self::EmptyBin => "empty-bin",
            Self::Mute => "mute",
            Self::Louder => "louder",
            Self::Quieter => "quieter",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        use Sys::*;
        [Lock, Sleep, Hibernate, LogOff, Restart, Shutdown, EmptyBin, Mute, Louder, Quieter].into_iter().find(|x| x.arg() == s)
    }

    /// Was sich nicht zuruecknehmen laesst, fragt vorher nach: Frage und Text der Zustimmung.
    pub fn question(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::LogOff => (tr("Wirklich abmelden?"), tr("Ja, abmelden")),
            Self::Restart => (tr("Wirklich neu starten?"), tr("Ja, neu starten")),
            Self::Shutdown => (tr("Wirklich herunterfahren?"), tr("Ja, herunterfahren")),
            Self::EmptyBin => (tr("Papierkorb endgültig leeren?"), tr("Ja, endgültig leeren")),
            _ => return None,
        })
    }

    /// Bei der Lautstaerke bleibt das Fenster offen, so geht es mit Enter gleich weiter.
    pub fn stays(self) -> bool {
        matches!(self, Self::Louder | Self::Quieter)
    }

    pub fn run(self) -> Result<()> {
        if cfg!(feature = "dry") {
            // Tests sollen den PC nicht ausschalten.
            if let Some(p) = crate::store::path("system.txt") {
                let _ = std::fs::write(p, self.arg());
            }
            return Ok(());
        }
        unsafe {
            match self {
                Self::Lock => LockWorkStation(),
                Self::Sleep => {
                    allow_shutdown()?;
                    if SetSuspendState(0, 0, 0) == 0 {
                        // Viele Laptops kennen nur "Modern Standby", das beginnt mit dem Abschalten des Bildschirms.
                        DefWindowProcW(crate::apps::front(), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
                    }
                    Ok(())
                }
                Self::Hibernate => {
                    allow_shutdown()?;
                    if SetSuspendState(1, 0, 0) == 0 { Err(Error::from_thread()) } else { Ok(()) }
                }
                Self::LogOff => ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED),
                Self::Restart => {
                    allow_shutdown()?;
                    ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED)
                }
                Self::Shutdown => {
                    allow_shutdown()?;
                    ExitWindowsEx(EWX_POWEROFF, SHTDN_REASON_FLAG_PLANNED)
                }
                Self::EmptyBin => {
                    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
                    // Einen leeren Papierkorb zu leeren meldet Windows sonst als Fehler.
                    if SHQueryRecycleBinW(None, &mut i).is_ok() && i.i64NumItems == 0 {
                        return Ok(());
                    }
                    SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI)
                }
                Self::Mute => press(VK_VOLUME_MUTE, 1),
                // Ein Druck sind 2 %.
                Self::Louder => press(VK_VOLUME_UP, 5),
                Self::Quieter => press(VK_VOLUME_DOWN, 5),
            }
        }
    }
}

/// Drueckt eine Medientaste, damit Windows auch seine Lautstaerkeanzeige zeigt.
fn press(vk: VIRTUAL_KEY, times: usize) -> Result<()> {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } },
    };
    let all = [key(KEYEVENTF_EXTENDEDKEY), key(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)].repeat(times);
    match unsafe { SendInput(&all, size_of::<INPUT>() as i32) } as usize {
        n if n == all.len() => Ok(()),
        _ => Err(Error::from_thread()),
    }
}

/// Jeder Benutzer darf ausschalten, muss das Recht dafuer aber erst einschalten. Gilt nur fuer diesen Hilfsprozess.
fn allow_shutdown() -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let r = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)
            .and_then(|_| AdjustTokenPrivileges(token, false, Some(&p), 0, None, None));
        let _ = CloseHandle(token);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_questions() {
        for c in crate::commands::SYSTEM {
            let crate::commands::Cmd::Sys(s) = c.cmd else { panic!() };
            assert_eq!(Sys::parse(s.arg()), Some(s));
        }
        let asks = |s: Sys| s.question().is_some();
        assert!(asks(Sys::Restart) && asks(Sys::Shutdown) && asks(Sys::LogOff) && asks(Sys::EmptyBin));
        assert!(!asks(Sys::Lock) && !asks(Sys::Louder));
        assert_eq!(Sys::parse("format"), None);
    }
    #[test]
    fn may_shut_down() {
        allow_shutdown().unwrap();
    }
}
