//! Installieren und Entfernen, nur im eigenen Benutzerkonto und ohne Adminrechte.
//!
//! Heisst die Exe "Husch-Setup", richtet sie sich selbst ein: Kopie in den festen
//! Programmordner, Eintrag im Startmenue und unter "Installierte Apps".
use crate::{autostart, config::Config, settings::hotkey_name};
use std::{
    fs, io,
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
/// Alles, was Husch unter %APPDATA%\Husch anlegt
const DATA: [&str; 6] = ["settings.ini", "pins.txt", "usage.txt", "files.new", "files.idx", "vor-import.ini"];

/// Kuemmert sich der Start um Installieren oder Entfernen? Dann laeuft Husch selbst nicht los.
pub fn handled(args: &[String]) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = exe.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    if args.first().is_some_and(|a| a == "--uninstall") {
        uninstall();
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
    let Some(home) = home() else { return };
    let to = home.join("husch.exe");
    let version = env!("CARGO_PKG_VERSION");
    let update = to.is_file();
    let about = "Husch wird nur für dein Benutzerkonto eingerichtet und braucht keine Adminrechte.";
    let (title, text, button) = if update {
        ("Husch aktualisieren?", format!("Version {version}. Deine Einstellungen bleiben erhalten."), "Aktualisieren")
    } else {
        ("Husch installieren?", format!("Version {version}. {about}"), "Installieren")
    };
    let check = if update { None } else { Some(("Husch mit Windows starten", true)) };
    let Some(auto) = ask(title, &text, button, check) else { return };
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
            let key = hotkey_name(Config::load().hotkey);
            tell(
                if update { "Husch ist aktualisiert" } else { "Husch ist installiert" },
                &format!("Du öffnest es mit {key}. Ist diese Kombination schon belegt, nimm Strg+Alt+Leertaste."),
            );
        }
        Err(e) => tell("Das hat nicht geklappt", &format!("{e}")),
    }
}

fn uninstall() {
    let Some(home) = home() else { return };
    let text = "Das Programm, der Autostart und der Eintrag im Startmenü werden entfernt.";
    let check = Some(("Auch meine Einstellungen löschen", false));
    let Some(wipe) = ask("Husch entfernen?", text, "Entfernen", check) else { return };
    if let Err(e) = close_running() {
        return tell("Das hat nicht geklappt", &format!("{e}"));
    }
    let exe = home.join("husch.exe");
    autostart::set_for(&exe, false);
    if let Some(l) = link() {
        let _ = fs::remove_file(l);
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(uninstall_key()));
    }
    if wipe {
        delete_data();
    }
    // Ein laufendes Programm kann sich nicht loeschen, aber in den Ordner fuer Temporaeres umziehen.
    let temp = std::env::temp_dir();
    let _ = std::env::set_current_dir(&temp);
    let gone = patient(|| fs::rename(&exe, temp.join(format!("husch-entfernt-{}.exe", std::process::id()))));
    let _ = fs::remove_dir(&home);
    let mut text = match gone {
        Ok(()) => String::from("Danke fürs Ausprobieren."),
        Err(_) => format!("Diese Datei kannst du noch selbst löschen:\n{}", exe.display()),
    };
    if crate::apps::fit_helper().is_some() {
        text += "\n\nDer Fenster-Helfer im Ordner „Programme“ bleibt. Zum Entfernen braucht er Adminrechte, siehe README.";
    }
    tell("Husch ist entfernt", &text);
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
    let _ = fs::remove_dir(dir);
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
        if done { Ok(()) } else { Err(io::Error::other("Husch läuft noch. Bitte beende es und versuche es noch einmal.")) }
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
        l.SetDescription(w!("Schlanker Launcher"))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(link.as_os_str()), true)
    }
}

fn tell(title: &str, text: &str) {
    dialog(title, text, None, None);
}

/// Fragt nach, `None` = abgebrochen, sonst ob das Haekchen gesetzt ist.
fn ask(title: &str, text: &str, button: &str, check: Option<(&str, bool)>) -> Option<bool> {
    let (b, checked) = dialog(title, text, Some(button), check);
    (b == 100).then_some(checked)
}

fn dialog(title: &str, text: &str, button: Option<&str>, check: Option<(&str, bool)>) -> (i32, bool) {
    type Show = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    let (label, note) = (HSTRING::from(button.unwrap_or_default()), HSTRING::from(check.map_or("", |c| c.0)));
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
