//! Installieren und Entfernen im eigenen Benutzerkonto. Nur fuer den Fenster-Helfer
//! startet sich das Setup einmal kurz mit Adminrechten, Husch selbst laeuft nie damit.
//!
//! Heisst die Exe "Husch-Setup", richtet sie sich selbst ein: Kopie in den festen
//! Programmordner, Eintrag im Startmenue und unter "Installierte Apps".
use crate::{lang::{self, en, tr}, say};
use crate::{autostart, config::Config, settings::hotkey_name};
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, Registry::*, Threading::*},
        UI::{Controls::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Eintrag unter "Installierte Apps". Tests nehmen einen eigenen Namen.
const KEY: &str = if cfg!(feature = "dry") { "Husch-Test" } else { "Husch" };
/// Der fertige Fenster-Helfer, leer in Entwicklungsversionen
const HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/helper.bin"));
const SCRIPT: &str = include_str!("../tools/helfer.ps1");
const HELPER_INFO: &str = "Der Helfer liegt in „Programme\\Husch“ und kann nur Fenster zentrieren und fast maximieren.\n\n\
    Damit Windows ihm das erlaubt, erstellt das Setup ein Zertifikat, das nur auf diesem PC als vertrauenswürdig gilt, und \
    unterschreibt ihn damit. Der geheime Schlüssel dazu wird sofort gelöscht.";
const HELPER_INFO_EN: &str = "The helper is placed in “Program Files\\Husch” and can only center and almost maximize windows.\n\n\
    For Windows to allow this, the setup creates a certificate that is trusted only on this PC and signs the helper with it. \
    Its private key is deleted immediately.";
/// Alles, was Husch unter %APPDATA%\Husch anlegt
const DATA: [&str; 8] = ["settings.ini", "pins.txt", "games.txt", "usage.txt", "files.new", "files.idx", "vor-import.ini", "clips.dat"];

/// Kuemmert sich der Start um Installieren oder Entfernen? Dann laeuft Husch selbst nicht los.
pub fn handled(args: &[String]) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = exe.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    if args.first().is_some_and(|a| a == "--uninstall") {
        uninstall();
    } else if args.first().is_some_and(|a| a == "--register") {
        // Fuer tools/install.ps1: nur eintragen, die Exe liegt schon im Programmordner.
        let ok = home().is_some_and(|h| exe == h.join("husch.exe") && register(&h, &exe).is_ok());
        std::process::exit(!ok as i32);
    } else if let [a, what] = args
        && a == "--helper"
    {
        std::process::exit(!helper_admin(what == "install") as i32);
    } else if args.is_empty() && name.contains("setup") {
        install(&exe);
    } else {
        return false;
    }
    true
}

/// Fester Programmordner im Benutzerkonto
pub fn home() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs\\Husch"))
}

fn install(from: &Path) {
    lang::set(Config::load().lang);
    let Some(home) = home() else { return };
    let to = home.join("husch.exe");
    let version = env!("CARGO_PKG_VERSION");
    let update = to.is_file();
    let wanted = !HELPER.is_empty() && crate::apps::fit_helper().is_none();
    let more = if wanted {
        format!("\n\n{}", tr("Für Fenster mit Adminrechten wie den Task-Manager kommt ein kleiner Helfer dazu. Dafür fragt Windows gleich einmal nach deiner Erlaubnis."))
    } else {
        String::new()
    };
    let (title, text, button) = if update {
        (tr("Husch aktualisieren?"), say!("Version {version}. Deine Einstellungen bleiben erhalten.{more}", "Version {version}. Your settings are kept.{more}"), tr("Aktualisieren"))
    } else {
        (tr("Husch installieren?"), say!("Version {version}. Husch wird nur für dein Benutzerkonto eingerichtet.{more}", "Version {version}. Husch is set up for your user account only.{more}"), tr("Installieren"))
    };
    let check = if update { None } else { Some((tr("Husch mit Windows starten"), true)) };
    let Some(auto) = ask(title, &text, button, check, wanted.then_some(if en() { HELPER_INFO_EN } else { HELPER_INFO })) else { return };
    let done = close_running().and_then(|_| put(from, &home, &to)).and_then(|_| {
        // Gibt es schon Einstellungen, schaltet Husch den Autostart beim ersten Start nicht selbst ein.
        if Config::is_first_run() {
            Config::default().save();
        }
        if !update {
            autostart::set_for(&to, auto);
        }
        register(&home, &to).map_err(io::Error::other)?;
        Command::new(&to).arg("--hidden").spawn()
    });
    match done {
        Ok(_) => {
            let helper = if !wanted || elevate(&to, "install") {
                String::new()
            } else {
                format!("\n\n{}", tr("Der Helfer für Fenster mit Adminrechten fehlt noch. Alles andere geht. Zum Nachholen das Setup noch einmal starten."))
            };
            let key = hotkey_name(Config::load().hotkey);
            tell(
                if update { tr("Husch ist aktualisiert") } else { tr("Husch ist installiert") },
                &say!(
                    "Du öffnest es mit {key}. Ist diese Kombination schon belegt, nimm Strg+Alt+Leertaste.{helper}",
                    "Open it with {key}. If that shortcut is already taken, use Ctrl+Alt+Space.{helper}"
                ),
            );
        }
        Err(e) => tell(tr("Das hat nicht geklappt"), &format!("{e}")),
    }
}

fn uninstall() {
    lang::set(Config::load().lang);
    let Some(home) = home() else { return };
    let helper = crate::apps::fit_helper().is_some();
    let more = if helper { tr(" Für den Fenster-Helfer fragt Windows dabei einmal nach deiner Erlaubnis.") } else { "" };
    let text = &say!("Das Programm, der Autostart und der Eintrag im Startmenü werden entfernt.{more}", "The app, autostart and the Start menu entry will be removed.{more}");
    let check = Some((tr("Auch meine Einstellungen löschen"), false));
    let Some(wipe) = ask(tr("Husch entfernen?"), text, tr("Entfernen"), check, None) else { return };
    if let Err(e) = close_running() {
        return tell(tr("Das hat nicht geklappt"), &format!("{e}"));
    }
    let exe = home.join("husch.exe");
    autostart::set_for(&exe, false);
    if Config::load().clip_key == crate::winv::KEYS {
        // Win+V gehoert ab der naechsten Anmeldung wieder Windows.
        crate::winv::set(false);
    }
    if let Some(l) = link() {
        let _ = fs::remove_file(l);
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(uninstall_key()));
    }
    if wipe {
        delete_data();
    }
    // Vor dem Umzug, denn dafuer startet sich diese Datei noch einmal selbst.
    let left = helper && !elevate(&exe, "remove");
    // Ein laufendes Programm kann sich nicht loeschen, aber in den Ordner fuer Temporaeres umziehen.
    let temp = std::env::temp_dir();
    let _ = std::env::set_current_dir(&temp);
    let gone = patient(|| fs::rename(&exe, temp.join(format!("husch-entfernt-{}.exe", std::process::id()))));
    let _ = fs::remove_dir(&home);
    let mut text = match gone {
        Ok(()) => String::from(tr("Danke fürs Ausprobieren.")),
        Err(_) => say!("Diese Datei kannst du noch selbst löschen:\n{}", "You can still delete this file yourself:\n{}", exe.display()),
    };
    if left {
        text += "\n\n";
        text += tr("Der Fenster-Helfer ist noch da. Zum Entfernen Husch noch einmal installieren, wieder entfernen und dabei die Windows-Abfrage bestätigen.");
    }
    tell(tr("Husch ist entfernt"), &text);
    if wipe {
        // Lief der Datei-Index gerade noch, hat er seine Datei vielleicht erst danach geschrieben.
        delete_data();
    }
}

/// Loescht nur die eigenen Dateien und den Ordner nur, wenn er danach leer ist.
fn delete_data() {
    let Some(dir) = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Husch")) else { return };
    for f in DATA {
        let _ = patient(|| match fs::remove_file(dir.join(f)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        });
    }
    // Gemerkte Bilder: nur Dateien, die so heissen wie unsere
    let pics = dir.join(crate::pictures::DIR);
    for p in fs::read_dir(&pics).into_iter().flatten().flatten().map(|e| e.path()) {
        if p.file_stem().is_some_and(|s| crate::pictures::is_name(&s.to_string_lossy())) {
            let _ = patient(|| fs::remove_file(&p));
        }
    }
    let _ = fs::remove_dir(pics);
    let _ = fs::remove_dir(dir);
}

/// Startet dieses Programm kurz mit Adminrechten, nur fuer den Helfer. `false` = abgelehnt oder misslungen.
/// Immer die installierte Datei: die heruntergeladene wuerde Windows noch einmal pruefen und nachfragen.
fn elevate(exe: &Path, what: &str) -> bool {
    let (exe, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("--helper {what}")));
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS,
            lpVerb: if cfg!(feature = "dry") { w!("open") } else { w!("runas") },
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut i).is_err() || i.hProcess.is_invalid() {
            return false;
        }
        let mut code = 1;
        let done = WaitForSingleObject(i.hProcess, 120_000) == WAIT_OBJECT_0 && GetExitCodeProcess(i.hProcess, &mut code).is_ok();
        let _ = CloseHandle(i.hProcess);
        done && code == 0
    }
}

/// Der Teil mit Adminrechten. Skript und Helfer kommen aus dieser Exe und liegen nur im
/// geschuetzten Programmordner, damit sie unterwegs niemand austauschen kann.
fn helper_admin(install: bool) -> bool {
    let Some(dir) = crate::apps::fit_dir() else { return false };
    let (script, exe) = (dir.join("einrichten.ps1"), dir.join("neu.exe"));
    let run = || -> io::Result<bool> {
        fs::create_dir_all(&dir)?;
        fs::write(&script, SCRIPT)?;
        let windows = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
        let mut c = Command::new(Path::new(&windows).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe"));
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script).arg("-Still");
        if install {
            fs::write(&exe, HELPER)?;
            c.arg("-Exe").arg(&exe);
        } else {
            c.arg("-Entfernen");
        }
        if cfg!(feature = "dry") {
            c.arg("-Probe").arg(&dir);
        }
        // Sonst sucht PowerShell seine Module bei einer anderen Version.
        c.env_remove("PSModulePath").creation_flags(CREATE_NO_WINDOW.0);
        Ok(c.status()?.success())
    };
    let ok = run().unwrap_or(false);
    let _ = fs::remove_file(&script);
    let _ = fs::remove_file(&exe);
    let _ = fs::remove_dir(&dir);
    ok && crate::apps::fit_helper().is_some() == install
}

/// Beendet ein laufendes Husch und wartet, bis es wirklich zu ist.
fn close_running() -> io::Result<()> {
    unsafe {
        let Ok(h) = FindWindowW(crate::CLASS, None) else { return Ok(()) };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_SYNCHRONIZE, false, pid)?;
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        let done = WaitForSingleObject(p, 6000) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        if done { Ok(()) } else { Err(io::Error::other(tr("Husch läuft noch. Bitte beende es und versuche es noch einmal."))) }
    }
}

/// Hilfsprozesse und Virenscanner halten die Datei manchmal noch kurz fest.
fn patient(mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..15 {
        if f().is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(200));
    }
    f()
}

/// Erst daneben schreiben, dann austauschen: bricht es ab, bleibt die alte Version heil.
fn put(from: &Path, home: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(home)?;
    let tmp = home.join("husch.neu");
    fs::write(&tmp, fs::read(from)?)?;
    patient(|| fs::rename(&tmp, to))
}

fn uninstall_key() -> String {
    format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{KEY}")
}

/// Verknuepfung im Startmenue
fn link() -> Option<PathBuf> {
    let dir = if cfg!(feature = "dry") {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string();
            CoTaskMemFree(Some(p.0 as _));
            s.ok()?.into()
        }
    };
    Some(dir.join("Husch.lnk"))
}

fn register(home: &Path, exe: &Path) -> Result<()> {
    let set = |name: PCWSTR, kind: REG_VALUE_TYPE, data: &[u8]| unsafe {
        let key = HSTRING::from(uninstall_key());
        RegSetKeyValueW(HKEY_CURRENT_USER, &key, name, kind.0, Some(data.as_ptr() as _), data.len() as u32).ok()
    };
    let text = |name, s: &str| {
        let b: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        set(name, REG_SZ, &b)
    };
    let size = fs::metadata(exe).map_or(0, |m| m.len() / 1024) as u32;
    let path = exe.display().to_string();
    text(w!("DisplayName"), "Husch")?;
    text(w!("DisplayVersion"), env!("CARGO_PKG_VERSION"))?;
    text(w!("Publisher"), "Husch")?;
    text(w!("DisplayIcon"), &path)?;
    text(w!("InstallLocation"), &home.display().to_string())?;
    text(w!("UninstallString"), &format!("\"{path}\" --uninstall"))?;
    for (name, v) in [(w!("NoModify"), 1), (w!("NoRepair"), 1), (w!("EstimatedSize"), size)] {
        set(name, REG_DWORD, &v.to_le_bytes())?;
    }
    let link = link().ok_or_else(Error::empty)?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe.as_os_str()))?;
        l.SetWorkingDirectory(&HSTRING::from(home.as_os_str()))?;
        l.SetDescription(&HSTRING::from(tr("Schlanker Launcher")))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(link.as_os_str()), true)
    }
}

fn tell(title: &str, text: &str) {
    dialog(title, text, None, None, None);
}

/// Fragt nach, `None` = abgebrochen, sonst ob das Haekchen gesetzt ist.
fn ask(title: &str, text: &str, button: &str, check: Option<(&str, bool)>, info: Option<&str>) -> Option<bool> {
    let (b, checked) = dialog(title, text, Some(button), check, info);
    (b == 100).then_some(checked)
}

fn dialog(title: &str, text: &str, button: Option<&str>, check: Option<(&str, bool)>, info: Option<&str>) -> (i32, bool) {
    type Show = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    let (label, note) = (HSTRING::from(button.unwrap_or_default()), HSTRING::from(check.map_or("", |c| c.0)));
    let info = info.map(HSTRING::from);
    let (what, less) = (HSTRING::from(tr("Was macht der Helfer?")), HSTRING::from(tr("Weniger anzeigen")));
    let own = [TASKDIALOG_BUTTON { nButtonID: 100, pszButtonText: PCWSTR(label.as_ptr()) }];
    let mut c = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
        dwCommonButtons: TDCBF_CLOSE_BUTTON,
        pszWindowTitle: w!("Husch"),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        ..Default::default()
    };
    if button.is_some() {
        c.dwCommonButtons = TDCBF_CANCEL_BUTTON;
        (c.cButtons, c.pButtons, c.nDefaultButton) = (1, own.as_ptr(), 100);
    }
    if let Some((_, on)) = check {
        c.pszVerificationText = PCWSTR(note.as_ptr());
        if on {
            c.dwFlags = { c.dwFlags } | TDF_VERIFICATION_FLAG_CHECKED;
        }
    }
    if let Some(i) = &info {
        c.pszExpandedInformation = PCWSTR(i.as_ptr());
        c.pszCollapsedControlText = PCWSTR(what.as_ptr());
        c.pszExpandedControlText = PCWSTR(less.as_ptr());
    }
    let (mut hit, mut checked) = (0, BOOL(0));
    unsafe {
        // Symbol 1 aus der eigenen Exe
        c.hInstance = GetModuleHandleW(None).unwrap_or_default().into();
        c.Anonymous1.pszMainIcon = PCWSTR(1 as _);
        // Erst hier laden, damit Husch im Alltag nichts davon mitschleppt.
        let show = LoadLibraryW(w!("comctl32.dll")).ok().and_then(|m| GetProcAddress(m, s!("TaskDialogIndirect")));
        if let Some(f) = show {
            let f: Show = std::mem::transmute(f);
            let _ = f(&c, &mut hit, std::ptr::null_mut(), &mut checked);
        }
    }
    (hit, checked.as_bool())
}
