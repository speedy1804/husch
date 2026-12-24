//! Laufende Programme auflisten und beenden.
//!
//! Beendet wird zuerst hoeflich: jedes Fenster bekommt dieselbe Nachricht wie beim Klick auf das X.
//! Fragt das Programm dann noch etwas ("Speichern?"), bleibt es offen. Nur was sich danach ohne
//! Fenster im Hintergrund haelt, etwa neben der Uhr, wird wirklich abgebrochen.
use crate::{apps::{Event, Out}, window::is_shell};
use std::{
    collections::HashMap,
    ffi::c_void,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        Storage::FileSystem::*,
        System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId, SystemInformation::GetWindowsDirectoryW, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

/// Alle Prozesse eines Programms zusammen
#[derive(Clone, Debug, Default)]
pub struct Running {
    /// Pfad der Exe in Kleinbuchstaben, bei Store-Apps der Ordner des Pakets.
    /// Gehoert ein Fenster zu keinem erkennbaren Prozess, dann "fenster:<Nummer>"
    pub id: String,
    /// Pfad, wie Windows ihn schreibt, oder leer
    pub path: String,
    /// Wie sich das Programm selbst nennt
    pub name: String,
    /// Titel des obersten Fensters
    pub title: String,
    /// Oberstes Fenster zuerst
    windows: Vec<isize>,
    pids: Vec<u32>,
    /// Nur die Fenster schliessen: am Explorer haengt auch die Taskleiste.
    keep: bool,
}

impl Running {
    pub fn open(&self) -> usize {
        self.windows.len()
    }
}

/// Warum ein Programm noch laeuft
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stay {
    /// Es zeigt noch ein Fenster, meist eine Rueckfrage.
    Open,
    /// Windows erlaubt es nicht, das Programm hat mehr Rechte.
    Denied,
}

struct Proc {
    pid: u32,
    parent: u32,
    path: String,
}

const FRAME: &str = "ApplicationFrameWindow";

fn text(f: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut b = [0u16; 512];
    let n = f(&mut b).clamp(0, 512) as usize;
    String::from_utf16_lossy(&b[..n])
}

/// Fenster, das man auch in der Taskleiste saehe, egal auf welchem virtuellen Desktop
fn is_open(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool()
            || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())
            || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
            || GetWindowTextLengthW(h) == 0
        {
            return false;
        }
        let class = text(|b| GetClassNameW(h, b));
        // Von Windows versteckt: bei Store-Apps schlafend geparkt, sonst ein anderer Desktop
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        !is_shell(&class) && (cloaked == 0 || cloaked == DWM_CLOAKED_SHELL && class != FRAME)
    }
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    pid
}

unsafe extern "system" fn collect(h: HWND, to: LPARAM) -> BOOL {
    unsafe { &mut *(to.0 as *mut Vec<HWND>) }.push(h);
    true.into()
}

fn windows_now() -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v.retain(|h| is_open(*h));
    v
}

/// Pfad der Exe. `None` bei Diensten und anderem, woran wir nicht duerfen.
fn path_of(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok().map(|_| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Prozesse der eigenen Anmeldung ohne Husch selbst
fn processes() -> Vec<Proc> {
    let session = |pid| {
        let mut s = u32::MAX;
        unsafe { ProcessIdToSessionId(pid, &mut s) }.ok().map(|_| s)
    };
    let (me, mine) = (std::process::id(), session(std::process::id()));
    let own = path_of(me).unwrap_or_default().to_lowercase();
    let mut v = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let pid = e.th32ProcessID;
            if pid != 0
                && session(pid) == mine
                && let Some(path) = path_of(pid)
                && path.to_lowercase() != own
            {
                v.push(Proc { pid, parent: e.th32ParentProcessID, path });
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    v
}

/// Woran wir ein Programm erkennen. Store-Apps bestehen oft aus mehreren Exen in einem Paket.
fn key(path: &str) -> String {
    const STORE: &str = "\\windowsapps\\";
    let low = path.to_lowercase();
    let pack = low.find(STORE).map(|i| i + STORE.len()).and_then(|i| low[i..].find('\\').map(|n| i + n + 1));
    match pack {
        Some(n) => low[..n].into(),
        None => low,
    }
}

fn folder(path: &str) -> &str {
    path.rfind('\\').map_or("", |i| &path[..=i])
}

/// Fasst Prozesse zu Programmen zusammen. `front` sind Fenster mit Prozess und Titel, das oberste zuerst.
fn group(procs: &[Proc], front: &[(isize, u32, String)], windir: &str) -> Vec<Running> {
    let mut all: Vec<Running> = Vec::new();
    for p in procs {
        let id = key(&p.path);
        match all.iter_mut().find(|r| r.id == id) {
            Some(r) => r.pids.push(p.pid),
            None => all.push(Running {
                keep: id == format!("{windir}\\explorer.exe"),
                path: p.path.clone(),
                pids: vec![p.pid],
                id,
                ..Default::default()
            }),
        }
    }
    for (h, pid, title) in front {
        if let Some(r) = all.iter_mut().find(|r| r.pids.contains(pid)) {
            if r.windows.is_empty() {
                r.title.clone_from(title);
            }
            r.windows.push(*h);
        }
    }
    // Hilfsprogramme aus dem Ordner ihres Programms gehoeren dazu, so das Fenster von Steam.
    // Ein Spiel liegt zwar auch dort, ist aber etwas Eigenes.
    let parent: HashMap<u32, u32> = procs.iter().map(|p| (p.pid, p.parent)).collect();
    let mut i = 0;
    while i < all.len() {
        let r = &all[i];
        let boss = all.iter().position(|b| {
            b.id != r.id
                && !b.keep
                && (b.windows.is_empty() || r.windows.is_empty())
                && r.id.starts_with(folder(&b.id))
                && !r.id.contains("\\steamapps\\")
                && !b.id.starts_with(&format!("{windir}\\"))
                && r.pids.iter().any(|p| parent.get(p).is_some_and(|x| b.pids.contains(x)))
        });
        match boss {
            Some(b) => {
                let r = all.remove(i);
                let b = &mut all[if b > i { b - 1 } else { b }];
                b.pids.extend(r.pids);
                if b.windows.is_empty() {
                    (b.windows, b.title) = (r.windows, r.title);
                }
                i = 0;
            }
            None => i += 1,
        }
    }
    // Was Windows selbst mitbringt, zaehlt nur mit offenem Fenster.
    all.retain(|r| !r.windows.is_empty() || !r.id.starts_with(&format!("{windir}\\")));
    // Offene in der Reihenfolge, in der sie zuletzt benutzt wurden, dann der Rest
    let place = |r: &Running| r.windows.first().and_then(|w| front.iter().position(|f| f.0 == *w)).unwrap_or(usize::MAX);
    all.sort_by_key(place);
    all
}

fn list() -> Vec<Running> {
    let procs = processes();
    let (mut front, mut lone) = (Vec::new(), Vec::new());
    for h in windows_now() {
        let title = text(|b| unsafe { GetWindowTextW(h, b) });
        let mut pid = pid_of(h);
        if text(|b| unsafe { GetClassNameW(h, b) }) == FRAME {
            // Der Rahmen gehoert allen Store-Apps gemeinsam, die App selbst steckt darin.
            let inner = unsafe { FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) };
            match inner {
                Ok(w) if !w.is_invalid() => pid = pid_of(w),
                _ => {
                    lone.push(Running { id: format!("fenster:{}", h.0 as isize), name: title.clone(), title, windows: vec![h.0 as isize], keep: true, ..Default::default() });
                    continue;
                }
            }
        }
        front.push((h.0 as isize, pid, title));
    }
    let windir = text(|b| unsafe { GetWindowsDirectoryW(Some(b)) } as i32).to_lowercase();
    let mut all = group(&procs, &front, &windir);
    all.extend(lone);
    all
}

/// Name des Programms, wie ihn auch der Task-Manager zeigt
fn describe(path: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&file, None);
        if n == 0 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        GetFileVersionInfoW(&file, None, n, data.as_mut_ptr() as _).ok()?;
        let (mut p, mut len): (*mut c_void, u32) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut p, &mut len).as_bool() || len < 4 {
            return None;
        }
        let (lang, page) = (*(p as *const u16), *(p as *const u16).add(1));
        let key = HSTRING::from(format!("\\StringFileInfo\\{lang:04x}{page:04x}\\FileDescription"));
        if !VerQueryValueW(data.as_ptr() as _, &key, &mut p, &mut len).as_bool() || len < 2 {
            return None;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, len as usize));
        Some(s.trim_matches(['\0', ' ']).to_string()).filter(|s| !s.is_empty())
    }
}

/// Dateiname ohne Ordner
pub fn file(path: &str) -> &str {
    &path[folder(path).len()..]
}

fn send(out: &Out) {
    let mut all = list();
    for r in &mut all {
        if r.name.is_empty() {
            let stem = file(&r.path).rsplit_once('.').map_or("", |x| x.0);
            r.name = describe(&r.path).unwrap_or_else(|| stem.into());
        }
    }
    out.send(Event::Running(all));
}

pub fn scan(out: Out) {
    thread::spawn(move || send(&out));
}

/// Beendet ein Programm und meldet danach den neuen Stand. `force` = ohne Rueckfrage des Programms
pub fn end(out: Out, id: String, force: bool) {
    thread::spawn(move || {
        out.send(Event::Ended(stop(&id, force)));
        send(&out);
    });
}

/// Frisch nachgesehen, denn Prozessnummern werden wiederverwendet.
fn find(id: &str) -> Option<Running> {
    list().into_iter().find(|r| r.id == id)
}

fn wait(most: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() > most {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn stop(id: &str, force: bool) -> std::result::Result<(), Stay> {
    // Tests beenden nur ihre eigenen Probeprogramme.
    if cfg!(feature = "dry") && !id.contains("\\husch-probe") {
        return Err(Stay::Denied);
    }
    let Some(r) = find(id) else { return Ok(()) };
    let parts = r.pids.clone();
    let end = finish(id, force, r)?;
    // Hilfsprogramme, die ihr Hauptprogramm ueberleben, sind auch nicht mehr noetig.
    let base = folder(id);
    let left = || processes().into_iter().filter(|p| parts.contains(&p.pid) && key(&p.path).starts_with(base)).collect::<Vec<_>>();
    if end && !wait(Duration::from_secs(1), || left().is_empty()) {
        for p in left() {
            let _ = terminate(p.pid);
        }
    }
    Ok(())
}

fn terminate(pid: u32) -> Result<()> {
    unsafe {
        let p = OpenProcess(PROCESS_TERMINATE, false, pid)?;
        let r = TerminateProcess(p, 1);
        let _ = CloseHandle(p);
        r
    }
}

/// `Ok(false)` = nur die Fenster sind zu, das Programm soll weiterlaufen.
fn finish(id: &str, force: bool, r: Running) -> std::result::Result<bool, Stay> {
    if !r.windows.is_empty() && (r.keep || !force) {
        let mut denied = false;
        for w in &r.windows {
            let e = unsafe { PostMessageW(Some(HWND(*w as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            denied |= e.is_err_and(|e| e.code() == E_ACCESSDENIED);
        }
        if denied {
            return Err(Stay::Denied);
        }
        let shut = || r.windows.iter().all(|w| !is_open(HWND(*w as _)) || pid_of(HWND(*w as _)) == 0);
        if !wait(Duration::from_secs(3), shut) {
            return Err(Stay::Open);
        }
        if r.keep {
            return Ok(false);
        }
        // Zeit zum Aufraeumen lassen, etwa fuer die Sitzung eines Browsers
        wait(Duration::from_secs(4), || find(id).is_none());
    }
    let Some(r) = find(id) else { return Ok(true) };
    if !force && !r.windows.is_empty() {
        return Err(Stay::Open);
    }
    let mut denied = false;
    for pid in &r.pids {
        denied |= terminate(*pid).is_err_and(|e| e.code() == E_ACCESSDENIED);
    }
    if wait(Duration::from_secs(2), || find(id).is_none()) {
        return Ok(true);
    }
    Err(if denied { Stay::Denied } else { Stay::Open })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_programs() {
        let p = |pid, parent, path: &str| Proc { pid, parent, path: path.into() };
        let procs = [
            p(1, 0, r"C:\Windows\explorer.exe"),
            p(2, 1, r"C:\Windows\System32\sihost.exe"),
            p(10, 1, r"C:\Steam\steam.exe"),
            p(11, 10, r"C:\Steam\bin\steamwebhelper.exe"),
            p(12, 11, r"C:\Steam\bin\steamwebhelper.exe"),
            p(13, 10, r"C:\Steam\steamapps\common\Spiel\spiel.exe"),
            p(20, 1, r"C:\App\App.exe"),
            p(21, 20, r"C:\App\App.exe"),
            p(22, 20, r"C:\App\melder\crash.exe"),
            p(23, 20, r"C:\Anderes\anderes.exe"),
            p(30, 1, r"C:\Program Files\WindowsApps\Wolke_1_x64__a\haupt.exe"),
            p(31, 1, r"C:\Program Files\WindowsApps\Wolke_1_x64__a\teil\dienst.exe"),
        ];
        let w = |h, pid, t: &str| (h, pid, t.to_string());
        let front = [w(100, 13, "Spiel"), w(101, 12, "Steam"), w(102, 21, "App"), w(103, 21, "Noch eins"), w(104, 1, "Ordner")];
        let all = group(&procs, &front, r"c:\windows");
        let short: Vec<_> = all.iter().map(|r| (file(&r.path), r.open(), r.pids.len(), r.keep)).collect();
        assert_eq!(short, [
            ("spiel.exe", 1, 1, false),
            ("steam.exe", 1, 3, false),
            ("App.exe", 2, 3, false),
            ("explorer.exe", 1, 1, true),
            ("anderes.exe", 0, 1, false),
            ("haupt.exe", 0, 2, false),
        ]);
        assert_eq!(all[2].title, "App");
        // Ohne Fenster ist vom Explorer nichts zu beenden.
        assert!(group(&procs, &[], r"c:\windows").iter().all(|r| !r.keep));
    }

    /// Zum Nachsehen: `cargo test --release shows_all -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn shows_all() {
        let start = Instant::now();
        let all = list();
        println!("{} in {:?}", all.len(), start.elapsed());
        for r in all {
            println!("{} | {:?} | {} Fenster, {} Prozesse, nur Fenster: {}", file(&r.path), describe(&r.path), r.open(), r.pids.len(), r.keep);
        }
    }

    #[test]
    fn never_lists_itself() {
        let me = path_of(std::process::id()).unwrap().to_lowercase();
        assert!(processes().iter().all(|p| p.pid != std::process::id() && p.path.to_lowercase() != me));
        assert!(describe(r"C:\Windows\explorer.exe").is_some_and(|s| s.contains("Explorer")));
        assert_eq!(describe(r"C:\gibt es nicht.exe"), None);
    }
}
