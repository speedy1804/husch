//! Autostart ueber eine eigene Aufgabe in der Windows-Aufgabenplanung.
//!
//! Den ueblichen Eintrag (HKCU\...\Run) arbeitet Windows der Reihe nach ab und wartet dabei auf
//! jedes Programm davor, das dauert schnell ueber eine Minute. Die Aufgabe laeuft gleich beim
//! Anmelden los. Sie gilt nur fuer das eigene Konto und braucht keine Adminrechte. Laesst sie sich
//! nicht anlegen, bleibt es beim ueblichen Eintrag.
use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertSidToStringSidW, *},
        System::{Com::*, Registry::*, TaskScheduler::*, Threading::*, Variant::VARIANT},
    },
    core::*,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Hier merkt sich Windows, was im Task-Manager deaktiviert wurde.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = if cfg!(feature = "dry") { w!("Husch-Test") } else { w!("Husch") };
const TASK: &str = if cfg!(feature = "dry") { "Husch-Test" } else { "Husch" };

fn command(exe: &Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

pub fn enabled() -> bool {
    std::env::current_exe().is_ok_and(|e| enabled_for(&e))
}

fn enabled_for(exe: &Path) -> bool {
    task_on(exe).unwrap_or(false) || run_on(exe)
}

pub fn set(on: bool) -> bool {
    std::env::current_exe().is_ok_and(|e| set_for(&e, on))
}

pub fn set_for(exe: &Path, on: bool) -> bool {
    if !on {
        let _ = remove_task();
        remove_run();
        return true;
    }
    if add_task(exe).is_ok() {
        // Nie beides, sonst startet Husch doppelt.
        remove_run();
        return true;
    }
    add_run(exe)
}

/// Stellt nach einem Update vom alten Eintrag auf die Aufgabe um. Aus bleibt aus.
pub fn renew(exe: &Path) {
    if enabled_for(exe) {
        set_for(exe, true);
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

/// Kennung des angemeldeten Kontos
fn sid() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        // u64, damit die Struktur richtig ausgerichtet ist
        let (mut buf, mut n) = ([0u64; 32], 0);
        let r = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as _), size_of_val(&buf) as u32, &mut n);
        let _ = CloseHandle(token);
        r?;
        let mut p = PWSTR::null();
        ConvertSidToStringSidW((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid, &mut p)?;
        let s = p.to_string();
        let _ = LocalFree(Some(HLOCAL(p.0 as _)));
        Ok(s?)
    }
}

/// Die Aufgaben aller Konten liegen in einer Liste, deshalb steht die Kennung im Namen.
fn task_name(sid: &str) -> BSTR {
    BSTR::from(format!("{TASK}-{sid}"))
}

fn folder() -> Result<ITaskFolder> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let no = VARIANT::default();
        s.Connect(&no, &no, &no, &no)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}

fn task_on(exe: &Path) -> Result<bool> {
    unsafe {
        let t = folder()?.GetTask(&task_name(&sid()?))?;
        let same = String::from_utf16_lossy(&t.Xml()?).contains(&format!("<Command>{}</Command>", escape(&exe.display().to_string())));
        Ok(same && t.Enabled()?.as_bool())
    }
}

fn add_task(exe: &Path) -> Result<()> {
    let sid = sid()?;
    let no = VARIANT::default();
    unsafe {
        folder()?.RegisterTask(&task_name(&sid), &BSTR::from(xml(exe, &sid)), TASK_CREATE_OR_UPDATE.0, &no, &no, TASK_LOGON_INTERACTIVE_TOKEN, &no)?;
    }
    Ok(())
}

fn remove_task() -> Result<()> {
    unsafe { folder()?.DeleteTask(&task_name(&sid()?), 0) }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Stufe 4 ist die normale Prioritaet; ohne Angabe laufen Aufgaben gebremst. Ohne Zeitlimit,
/// sonst beendet Windows Husch nach drei Tagen, und auch im Akkubetrieb.
fn xml(exe: &Path, sid: &str) -> String {
    let exe = escape(&exe.display().to_string());
    format!(
        "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
        <RegistrationInfo><Description>Husch</Description></RegistrationInfo>\
        <Triggers><LogonTrigger><UserId>{sid}</UserId></LogonTrigger></Triggers>\
        <Principals><Principal id=\"Author\"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType>\
        <RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\
        <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\
        <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
        <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd></IdleSettings>\
        <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority></Settings>\
        <Actions Context=\"Author\"><Exec><Command>{exe}</Command><Arguments>--hidden</Arguments>\
        <WorkingDirectory>%USERPROFILE%</WorkingDirectory></Exec></Actions></Task>"
    )
}

fn run_on(exe: &Path) -> bool {
    let mut buf = [0u16; 1024];
    let mut n = size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut n))
    };
    if r != ERROR_SUCCESS {
        return false;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    if command(exe) != String::from_utf16_lossy(&buf[..len]) {
        return false;
    }
    let (mut flag, mut n) = ([0u8; 12], 12u32);
    let r = unsafe {
        let p = Some(flag.as_mut_ptr() as _);
        RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, p, Some(&mut n))
    };
    r != ERROR_SUCCESS || flag[0] & 1 == 0
}

fn remove_run() {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
    }
}

fn add_run(exe: &Path) -> bool {
    let v: Vec<u16> = command(exe).encode_utf16().chain([0]).collect();
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32) == ERROR_SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_text() {
        let x = xml(Path::new(r"C:\A & B\husch.exe"), "S-1-5-21-1");
        assert!(x.contains(r"<Command>C:\A &amp; B\husch.exe</Command>"));
        assert_eq!(x.matches("<UserId>S-1-5-21-1</UserId>").count(), 2);
        assert!(sid().unwrap().starts_with("S-1-5-"));
    }
}
