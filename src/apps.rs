//! Installierte Apps: auflisten, Symbole laden, starten.
//!
//! Dafuer startet Husch kurz sich selbst als Hilfsprozess (`--worker`). Windows
//! laedt beim Lesen von Symbolen naemlich viele fremde Shell-Erweiterungen. So
//! landen sie nie im Hauptprogramm, und ihr Speicher ist danach sofort wieder frei.
use crate::lang::tr;
use crate::{actions, clips::{self, Fail, Kind}, games::{self, Marks, OWN}, pictures, search::normalize, stock};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::mpsc::Sender,
    thread,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, Registry::HKEY_CLASSES_ROOT, Threading::{GetExitCodeProcess, WaitForSingleObject}},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub struct App {
    pub id: Rc<str>,
    pub name: Rc<str>,
    pub key: Vec<char>,
    /// Launcher, aus dem ein erkanntes Spiel stammt, sonst leer
    pub source: Rc<str>,
    /// Gehoert auf die Seite "Spiele"
    pub game: bool,
}

/// Kennung, Name und Herkunft als Spiel, wie der Hilfsprozess sie meldet
pub type Raw = (String, String, String);

/// Rohbild eines Symbols: BGRA mit vormultipliziertem Alpha.
pub struct Pixels {
    pub size: u32,
    pub data: Vec<u8>,
}

pub enum Event {
    Apps(Vec<Raw>),
    /// Ausgesuchte Datei fuer ein Spiel, vom Suchfenster aus?
    Game(bool, String),
    Icon(String, u32, Option<Pixels>),
    IconsDone,
    /// Laufende Programme
    Running(Vec<crate::running::Running>),
    /// Ein Programm sollte beendet werden.
    Ended(std::result::Result<bool, crate::running::Stay>),
    ThemeFailed,
    /// Windows hat einen Systembefehl abgelehnt.
    SystemFailed,
    /// Ein Textbaustein liess sich nicht einfuegen.
    InsertFailed,
    /// Etwas wurde kopiert.
    Clip(Kind, String),
    /// Dateien oder Bild liegen in der Zwischenablage (oder nicht), danach einfuegen?
    ClipPut(std::result::Result<(), Fail>, bool),
    /// Ansicht eines gemerkten Bildes: Name, Breite, Hoehe, Bildpunkte
    View(String, Option<(u32, u32, Vec<u8>)>),
    /// Groesse einer kopierten Datei in Bytes, `None` = gibt es nicht mehr
    Size(String, Option<u64>),
    /// Der Helfer konnte ein Admin-Fenster nicht verschieben.
    FitFailed,
    /// Ausgesuchtes Hintergrundbild (dunkel?, Pfad)
    Picked(bool, String),
    /// Standort von Windows, sonst ob Windows ihn verweigert hat
    Located(std::result::Result<(f64, f64), bool>),
    /// Einstellungen exportiert (gelungen?)
    Exported(bool),
    /// Inhalt der ausgesuchten Datei, `None` = nicht lesbar
    Imported(Option<String>),
    /// Neuer Datei-Index fertig (erfolgreich?)
    Indexed(bool),
    /// Nummer der Anfrage, Eintraege im Index, Treffer
    Files(u64, usize, Vec<crate::index::Found>),
}

/// Groesstes Symbol, das wir anfordern (24 DIP bei 500 % Skalierung).
const MAX_ICON: u32 = 120;

fn helper(args: &[&str]) -> std::io::Result<Child> {
    Command::new(std::env::current_exe()?)
        .arg("--worker")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

/// Einstieg des Hilfsprozesses.
pub fn worker(args: &[String]) {
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return;
        }
    }
    let mut out = std::io::stdout().lock();
    match args {
        [c] if c == "apps" => {
            let all = games::add_to(list().unwrap_or_default());
            let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
            let text: String = all.iter().map(|(id, n, s)| format!("{}\t{}\t{s}\n", clean(id), clean(n))).collect();
            let _ = out.write_all(text.as_bytes());
        }
        [c, size] if c == "icons" => {
            let Some(size) = size.parse().ok().filter(|s| (1..=MAX_ICON).contains(s)) else { return };
            let mut ids = String::new();
            let _ = std::io::stdin().read_to_string(&mut ids);
            for id in ids.lines() {
                // Verknuepfungen auf Netzlaufwerke nicht anfassen: das wuerde ins Netz greifen.
                let px = if id.starts_with("\\\\") { None } else { icon(id, size).ok() };
                let sent = match px {
                    Some(p) => out.write_all(&[1]).and_then(|_| out.write_all(&p.data)),
                    None => out.write_all(&[0]),
                };
                if sent.and_then(|_| out.flush()).is_err() {
                    return;
                }
            }
        }
        [c] if c == "clip-read" => {
            if let Some(info) = pictures::capture() {
                let _ = out.write_all(info.as_bytes());
            }
        }
        [c, name, w, h] if c == "clip-view" => {
            let Some((w, h)) = w.parse().ok().zip(h.parse().ok()) else { return };
            if let Some((w, h, px)) = pictures::view(name, w, h) {
                let _ = out.write_all(&w.to_le_bytes()).and_then(|_| out.write_all(&h.to_le_bytes())).and_then(|_| out.write_all(&px));
            }
        }
        [c, kind] if c == "clip-put" => {
            let mut data = String::new();
            let _ = std::io::stdin().read_to_string(&mut data);
            match clips::put(if kind == "image" { Kind::Image } else { Kind::Files }, &data) {
                Ok(()) => {}
                Err(Fail::Busy) => std::process::exit(1),
                Err(Fail::Missing) => std::process::exit(2),
            }
        }
        // Tests sollen keine Spiele starten.
        [c, id] if c == "launch" && cfg!(feature = "dry") => {
            let _ = crate::store::path("gestartet.txt").map(|p| std::fs::write(p, id));
        }
        [c, id] if c == "launch" => open(&target(id), folder(id)),
        // Leerer Pfad: erst danach fragen, falls die Aktion einen braucht
        [c, id, path] if c == "act" => {
            let _ = act(id, path);
        }
        [c, id] if c == "admin" => admin(&target(id), folder(id)),
        [c, file] if c == "admin-file" => admin(&HSTRING::from(file), Path::new(file).parent()),
        [c, h, fit] if c == "fit"
            && !h.parse::<isize>().ok().zip(crate::window::Fit::parse(fit)).zip(fit_helper())
                .is_some_and(|((h, fit), exe)| run_helper(&exe, &format!("{h} {}", fit.arg()))) => {
                std::process::exit(1);
            }
        // Tests sollen keinen Browser oeffnen, sie bekommen nur die Adresse.
        [c, sub] if c == "page" && cfg!(feature = "dry") => {
            let _ = crate::store::path("seite.txt").map(|p| std::fs::write(p, format!("{HOME}{sub}")));
        }
        [c, sub] if c == "page" => open(&HSTRING::from(format!("{HOME}{sub}")), None),
        [c, hl, text] if c == "quote" && cfg!(feature = "dry") => {
            let _ = crate::store::path("seite.txt").map(|p| std::fs::write(p, crate::quotes::url(hl, text)));
        }
        [c, hl, text] if c == "quote" => open(&HSTRING::from(crate::quotes::url(hl, text)), None),
        [c, hl, text] if c == "web" => {
            let exe = crate::web::browser().unwrap_or_default();
            let args = crate::web::args(&exe, text);
            if cfg!(feature = "dry") {
                let _ = crate::store::path("seite.txt").map(|p| std::fs::write(p, format!("{exe}|{}", args.unwrap_or_default())));
                return;
            }
            // Unbekannter Browser: dann eben die Seite von Google.
            if !args.is_some_and(|a| execute(&HSTRING::from(&exe), &a, None, None).is_ok()) {
                open(&HSTRING::from(crate::quotes::url(hl, text)), None);
            }
        }
        [c, name] if c == "system" && !crate::system::Sys::parse(name).is_some_and(|s| s.run().is_ok()) => {
            std::process::exit(1);
        }
        [c, uri] if c == "settings" && cfg!(feature = "dry") => {
            let _ = crate::store::path("seite.txt").map(|p| std::fs::write(p, uri));
        }
        [c, uri] if c == "settings" && uri.starts_with("ms-settings:") => open(&HSTRING::from(uri), None),
        [c, file] if c == "open" => open(&HSTRING::from(file), Path::new(file).parent()),
        [c, file] if c == "reveal" => {
            let _ = reveal(file);
        }
        [c, file, fast] if c == "index"
            && !crate::files::build(file, fast == "1") => {
                std::process::exit(1);
            }
        [c, owner] if matches!(c.as_str(), "pick" | "export" | "import" | "game") => {
            if let Ok(p) = pick(c, HWND(owner.parse::<isize>().unwrap_or(0) as _)) {
                let _ = out.write_all(p.as_bytes());
            }
        }
        [c] if c == "locate" => match thread::spawn(locate).join() {
            Ok(Ok(Some((lat, lon)))) => {
                let _ = write!(out, "{lat} {lon}");
            }
            Ok(Ok(None)) => std::process::exit(2),
            _ => std::process::exit(1),
        },
        [c, mode, wall] if c == "theme"
            && !cfg!(feature = "dry")
            && crate::theme::switch(mode == "dark", wall).is_err() => {
                std::process::exit(1);
            }
        _ => {}
    }
}

#[derive(Clone)]
pub struct Out {
    pub tx: Sender<Event>,
    pub hwnd: isize,
    pub msg: u32,
}

impl Out {
    pub fn send(&self, e: Event) {
        let _ = self.tx.send(e);
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), self.msg, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

fn list() -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut one = [None];
        while items.Next(&mut one, None).is_ok() {
            let Some(i) = one[0].take() else { break };
            let (Ok(n), Ok(p)) = (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING))
            else {
                continue;
            };
            let (name, id) = (take(n), take(p));
            if !name.is_empty() && !id.is_empty() {
                out.push((id, name));
            }
        }
    }
    Ok(out)
}

pub fn scan(out: Out) {
    thread::spawn(move || {
        let text = helper(&["apps"]).and_then(|c| c.wait_with_output()).map(|o| o.stdout).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let apps = text.lines().filter_map(|l| {
            let mut p = l.split('\t').map(String::from);
            Some((p.next()?, p.next()?, p.next()?))
        });
        let apps = apps.collect();
        out.send(Event::Apps(apps));
    });
}

/// Sortierte Liste aller Apps, dazu die selbst hinzugefuegten Dateien.
pub fn build(raw: &[Raw], marks: &Marks) -> Vec<App> {
    let app = |id: &str, name: &str, source: &str| App {
        game: marks.is(id, name, !source.is_empty()),
        id: id.into(),
        key: normalize(name),
        name: name.into(),
        source: source.into(),
    };
    let mut v: Vec<App> = raw.iter().map(|(id, name, source)| app(id, name, source)).collect();
    for (id, name) in marks.files() {
        // Steht dasselbe Programm schon im Startmenue, genuegt dieser Eintrag.
        if !v.iter().any(|a| *a.id == *id || *a.name == *name) {
            v.push(app(id, name, ""));
        }
    }
    v.sort_by(|a, b| a.key.cmp(&b.key));
    v
}

/// Eintrag der Programmliste zu einem laufenden Programm: Pfad der Exe und wie sie sich nennt
pub fn running<'a>(all: &'a [App], path: &str, name: &str) -> Option<&'a App> {
    let low = path.to_lowercase();
    // Store-Apps: aus "...\WindowsApps\Name_1.0_x64__Kennung\..." wird "Name_Kennung!"
    let store = low.split_once("\\windowsapps\\").and_then(|x| x.1.split('\\').next()).and_then(|p| {
        Some(format!("{}_{}!", p.split('_').next()?, p.rsplit('_').next()?))
    });
    if let Some(s) = &store {
        return all.iter().find(|a| a.id.to_lowercase().starts_with(s));
    }
    let key = normalize(name);
    if let Some(a) = all.iter().find(|a| a.key == key) {
        return Some(a);
    }
    let file = low.rsplit('\\').next().filter(|f| !f.is_empty())?;
    let same = |a: &&App| {
        let id = a.id.to_lowercase();
        id.strip_suffix(file).is_some_and(|x| x.ends_with('\\')) || id.contains(&format!(".{file}."))
    };
    // Mehrere Eintraege fuer dieselbe Exe: der mit dem kuerzesten Namen ist das Programm selbst.
    all.iter().filter(same).min_by_key(|a| a.key.len())
}

fn target(id: &str) -> HSTRING {
    if let Some(t) = id.strip_prefix(OWN) {
        return HSTRING::from(t);
    }
    HSTRING::from(format!("shell:AppsFolder\\{id}"))
}

/// Ordner, in dem ein selbst gefundenes Programm starten soll
fn folder(id: &str) -> Option<&Path> {
    id.strip_prefix(OWN).filter(|t| !t.contains("://")).and_then(|t| Path::new(t).parent())
}

fn icon(id: &str, size: u32) -> Result<Pixels> {
    if let Some(name) = id.strip_prefix("C|") {
        return pictures::thumb(name, size).ok_or_else(|| E_FAIL.into());
    }
    // Symbole fuer Dateien: "F|Schluessel|Pfad"
    let name = match id.strip_prefix("F|").and_then(|f| f.split_once('|')) {
        // Gilt fuer die ganze Art, also nicht das Symbol eines besonderen Ordners wie "Downloads" nehmen
        Some((":", _)) => HSTRING::from(std::env::var("SystemRoot").map_err(|_| E_FAIL)? + "\\System32"),
        Some((ext, _)) if stock::kind(stock::key(id)).is_some() => return image(&kind_item(ext)?, size),
        Some((_, path)) => HSTRING::from(path),
        None if id.starts_with(OWN) => {
            let path = games::icon(&id[OWN.len()..]).filter(|p| !p.starts_with("\\\\"));
            HSTRING::from(path.ok_or(E_FAIL)?)
        }
        None => target(id),
    };
    image(&unsafe { SHCreateItemFromParsingName(&name, None)? }, size)
}

/// Eine gedachte Datei mit dieser Endung. Windows liefert dafuer das Symbol der Dateiart.
fn kind_item(ext: &str) -> Result<IShellItemImageFactory> {
    let name = if ext.is_empty() { "C:\\datei".into() } else { format!("C:\\datei.{ext}") };
    unsafe {
        let list = SHSimpleIDListFromPath(&HSTRING::from(name));
        if list.is_null() {
            return Err(E_FAIL.into());
        }
        let item = SHCreateItemFromIDList(list);
        CoTaskMemFree(Some(list as _));
        item
    }
}

fn image(f: &IShellItemImageFactory, size: u32) -> Result<Pixels> {
    unsafe {
        let bmp = f.GetImage(SIZE { cx: size as i32, cy: size as i32 }, SIIGBF_ICONONLY)?;
        let mut data = vec![0u8; (size * size * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(None);
        let mut got = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut got as *mut _ as _));
        // Nur wenn die Groesse stimmt, sonst passten Bild und Puffer nicht zusammen.
        let ok = got.bmWidth == size as i32
            && got.bmHeight == size as i32
            && GetDIBits(dc, bmp, 0, size, Some(data.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS) == size as i32;
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if !ok {
            return Err(E_FAIL.into());
        }
        for p in data.as_chunks_mut::<4>().0 {
            for i in 0..3 {
                p[i] = p[i].min(p[3]);
            }
        }
        Ok(Pixels { size, data })
    }
}

/// Was mit geladenen Symbolen ausser dem Anzeigen passiert
#[derive(Clone, Copy, PartialEq)]
pub enum Keep {
    /// Nichts, sie werden nur gerade gebraucht.
    No,
    /// Zum Vorrat auf der Platte dazulegen
    Add,
    /// Der ganze Vorrat wird geprueft: nur Geaendertes melden, Verschwundenes vergessen.
    Renew,
}

pub fn icons(out: Out, mut ids: Vec<String>, size: u32, keep: Keep) {
    thread::spawn(move || {
        let mut stock = (keep != Keep::No).then(|| stock::load(size));
        let mut new = false;
        if let Some(s) = stock.as_mut().filter(|_| keep == Keep::Renew) {
            let all: std::collections::HashSet<_> = ids.iter().collect();
            s.icons.retain(|id, _| all.contains(id) || stock::kind(id).is_some());
            // Dateiarten mitpruefen: Ein anderes Standardprogramm bringt oft ein anderes Symbol mit.
            ids.extend(s.kinds().map(|k| format!("{k}|")));
            s.at = crate::schedule::now();
            new = true;
        }
        let mut child = helper(&["icons", &size.to_string()]).ok();
        if let Some(mut i) = child.as_mut().and_then(|c| c.stdin.take()) {
            // Die Liste ist klein und wird vom Helfer komplett gelesen, bevor er antwortet.
            let _ = i.write_all(ids.join("\n").as_bytes());
        }
        let mut pipe = child.as_mut().and_then(|c| c.stdout.take());
        for id in ids {
            let px = pipe.as_mut().and_then(|p| {
                let mut ok = [0u8];
                p.read_exact(&mut ok).ok()?;
                let mut data = vec![0u8; if ok[0] == 1 { (size * size * 4) as usize } else { 0 }];
                p.read_exact(&mut data).ok()?;
                (ok[0] == 1).then_some(Pixels { size, data })
            });
            let mut changed = false;
            if let (Some(s), Some(p)) = (&mut stock, &px)
            {
                changed = s.put(&id, p);
                new |= changed;
            }
            if changed || keep != Keep::Renew {
                out.send(Event::Icon(id, size, px));
            }
        }
        if let Some(s) = stock.filter(|_| new) {
            stock::save(size, &s);
        }
        if let Some(mut c) = child {
            let _ = c.wait();
        }
        out.send(Event::IconsDone);
    });
}

/// Laesst den Hilfsprozess das Bild aus der Zwischenablage speichern. Laeuft schon im Hintergrund.
pub fn keep_picture(out: &Out) {
    if let Ok(o) = helper(&["clip-read"]).and_then(|c| c.wait_with_output())
        && !o.stdout.is_empty()
    {
        out.send(Event::Clip(Kind::Image, String::from_utf8_lossy(&o.stdout).into_owned()));
    }
}

pub fn view_picture(out: Out, name: &str, w: u32, h: u32) {
    let name = name.to_string();
    thread::spawn(move || {
        let o = helper(&["clip-view", &name, &w.to_string(), &h.to_string()]).and_then(|c| c.wait_with_output());
        let px = o.ok().and_then(|o| {
            let (w, rest) = o.stdout.split_first_chunk()?;
            let (h, px) = rest.split_first_chunk()?;
            let (w, h) = (u32::from_le_bytes(*w), u32::from_le_bytes(*h));
            (px.len() as u64 == w as u64 * h as u64 * 4).then(|| (w, h, px.to_vec()))
        });
        out.send(Event::View(name, px));
    });
}

/// Sieht nach, wie gross eine Datei ist. Nebenher, denn eine schlafende Festplatte braucht Sekunden.
pub fn file_size(out: Out, path: String) {
    thread::spawn(move || {
        let n = std::fs::metadata(&path).ok().map(|m| m.len());
        out.send(Event::Size(path, n));
    });
}

/// Legt gemerkte Dateien oder ein Bild wieder in die Zwischenablage.
pub fn put_clip(out: Out, kind: Kind, data: String, paste: bool) {
    thread::spawn(move || {
        let run = || {
            let mut c = helper(&["clip-put", if kind == Kind::Image { "image" } else { "files" }])?;
            if let Some(mut i) = c.stdin.take() {
                i.write_all(data.as_bytes())?;
            }
            c.wait()
        };
        let r = match run().ok().and_then(|s| s.code()) {
            Some(0) => Ok(()),
            Some(2) => Err(Fail::Missing),
            _ => Err(Fail::Busy),
        };
        out.send(Event::ClipPut(r, paste));
    });
}

/// Dateiauswahl von Windows, ebenfalls im Hilfsprozess.
fn pick(kind: &str, owner: HWND) -> Result<String> {
    unsafe {
        let class = if kind == "export" { &FileSaveDialog } else { &FileOpenDialog };
        let d: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER)?;
        let (title, name, spec) = match kind {
            "export" => (tr("Husch-Einstellungen exportieren"), tr("Husch-Einstellungen"), w!("*.ini")),
            "import" => (tr("Husch-Einstellungen importieren"), tr("Husch-Einstellungen"), w!("*.ini")),
            "folder" => (tr("Ordner auswählen"), "", w!("")),
            "game" => (tr("Spiel auswählen"), tr("Programme und Verknüpfungen"), w!("*.exe;*.lnk;*.url;*.bat;*.cmd")),
            _ => (tr("Hintergrundbild auswählen"), tr("Bilder"), w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.heic;*.jxl")),
        };
        let (title, name) = (HSTRING::from(title), HSTRING::from(name));
        d.SetTitle(&title)?;
        if kind == "folder" {
            d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        } else {
            d.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: spec }])?;
        }
        if kind == "export" {
            d.SetFileName(&HSTRING::from(tr("Husch-Einstellungen.ini")))?;
            d.SetDefaultExtension(w!("ini"))?;
        }
        if kind == "game" {
            // Die Verknuepfung selbst nehmen, nicht ihr Ziel: darin stecken oft Startangaben.
            d.SetOptions(d.GetOptions()? | FOS_NODEREFERENCELINKS)?;
        }
        d.Show(Some(if owner.is_invalid() { front() } else { owner }))?;
        Ok(take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?))
    }
}

pub fn pick_wallpaper(out: Out, owner: HWND, dark: bool) {
    let owner = (owner.0 as isize).to_string();
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    thread::spawn(move || {
        if let Ok(o) = helper(&["pick", &owner]).and_then(|c| c.wait_with_output())
        {
            // Leer heisst abgebrochen, auch das will die App wissen.
            out.send(Event::Picked(dark, String::from_utf8_lossy(&o.stdout).into_owned()));
        }
    });
}

pub fn pick_game(out: Out, owner: HWND, launcher: bool) {
    let owner = (owner.0 as isize).to_string();
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    thread::spawn(move || {
        let o = helper(&["game", &owner]).and_then(|c| c.wait_with_output()).map(|o| o.stdout).unwrap_or_default();
        out.send(Event::Game(launcher, String::from_utf8_lossy(&o).into_owned()));
    });
}

/// Fragt nach einer Datei und schreibt `text` hinein.
pub fn export_settings(out: Out, owner: HWND, text: String) {
    ask_file(owner, "export", move |path| out.send(Event::Exported(std::fs::write(path, text).is_ok())));
}

/// Fragt nach einer Datei und liest sie. Mehr als der groesste Export wird nicht gelesen.
pub fn import_settings(out: Out, owner: HWND) {
    ask_file(owner, "import", move |path| {
        let mut text = String::new();
        let read = std::fs::File::open(path).and_then(|f| f.take(crate::config::LARGEST).read_to_string(&mut text));
        out.send(Event::Imported(read.is_ok().then_some(text)));
    });
}

/// `then` laeuft nur, wenn eine Datei ausgesucht wurde.
fn ask_file(owner: HWND, kind: &'static str, then: impl FnOnce(&str) + Send + 'static) {
    let owner = (owner.0 as isize).to_string();
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    thread::spawn(move || {
        if let Ok(o) = helper(&[kind, &owner]).and_then(|c| c.wait_with_output())
            && !o.stdout.is_empty()
        {
            then(&String::from_utf8_lossy(&o.stdout));
        }
    });
}

/// Fragt den Standortdienst von Windows, `None` = in Windows nicht erlaubt.
/// Auf ein Zehntelgrad (rund 10 km) gerundet: fuer die Sonne genau genug, und die
/// Adresse steht so nicht in den Einstellungen.
fn locate() -> Result<Option<(f64, f64)>> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    if Geolocator::RequestAccessAsync()?.join()? != GeolocationAccessStatus::Allowed {
        return Ok(None);
    }
    // Einheit sind 100 Nanosekunden.
    let secs = |n: i64| windows::Foundation::TimeSpan { duration: n * 10_000_000 };
    let p = Geolocator::new()?.GetGeopositionAsyncWithAgeAndTimeout(secs(600), secs(15))?.join()?;
    let p = p.Coordinate()?.Point()?.Position()?;
    let round = |x: f64| (x * 10.0).round() / 10.0;
    Ok(Some((round(p.Latitude), round(p.Longitude))))
}

/// Holt den Standort einmal, nur auf Wunsch.
pub fn find_place(out: Out) {
    thread::spawn(move || {
        let r = helper(&["locate"]).and_then(|c| c.wait_with_output());
        out.send(Event::Located(match r {
            Ok(o) => {
                let text = String::from_utf8_lossy(&o.stdout);
                let at = text.split_once(' ').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                at.ok_or(o.status.code() == Some(2))
            }
            Err(_) => Err(false),
        }));
    });
}

pub fn switch_theme(out: Out, dark: bool, wallpaper: String) {
    thread::spawn(move || {
        let r = helper(&["theme", if dark { "dark" } else { "light" }, &wallpaper]).and_then(|mut c| c.wait());
        if !r.is_ok_and(|s| s.success()) {
            out.send(Event::ThemeFailed);
        }
    });
}

/// Startet ueber die Windows-Shell, genau wie ein Klick im Startmenue.
pub fn launch(id: &str) {
    hand_over(&["launch", id]);
}

/// Husch oeffnet diese Seiten nur im Browser und fragt dort nichts selbst ab.
const HOME: &str = "https://github.com/speedy1804/husch";

pub fn show_latest() {
    hand_over(&["page", "/releases/latest"]);
}

pub fn show_home() {
    hand_over(&["page", ""]);
}

/// Sucht den Text im Standardbrowser.
pub fn search_web(text: &str) {
    hand_over(&["web", if crate::lang::en() { "en" } else { "de" }, text]);
}

/// Zeigt den Kurs zu dieser Frage im Browser.
pub fn show_quote(text: &str) {
    hand_over(&["quote", if crate::lang::en() { "en" } else { "de" }, text]);
}

/// Oeffnet eine Seite der Windows-Einstellungen.
pub fn show_settings(uri: &str) {
    hand_over(&["settings", uri]);
}

pub fn system(out: Out, s: crate::system::Sys) {
    thread::spawn(move || {
        if !helper(&["system", s.arg()]).and_then(|mut c| c.wait()).is_ok_and(|r| r.success()) {
            out.send(Event::SystemFailed);
        }
    });
}

/// Oeffnet eine Datei mit ihrem Standardprogramm oder zeigt sie im Explorer.
pub fn launch_file(path: &str, reveal: bool) {
    hand_over(&[if reveal { "reveal" } else { "open" }, path]);
}

/// Fuehrt eine Aktion eines Programms aus, etwa "Neues Fenster".
pub fn launch_act(id: &str, path: &str) {
    hand_over(&["act", id, path]);
}

/// Bittet Windows, eine App als Administrator zu starten. Husch selbst bekommt dabei keine Rechte.
pub fn launch_admin(id: &str) {
    hand_over(&["admin", id]);
}

pub fn launch_file_admin(path: &str) {
    hand_over(&["admin-file", path]);
}

/// Der installierte Helfer fuer Admin-Fenster. Gesucht wird nur im geschuetzten Programmordner.
pub fn fit_helper() -> Option<PathBuf> {
    Some(fit_dir()?.join("husch-fenster.exe")).filter(|p| p.is_file())
}

pub fn fit_dir() -> Option<PathBuf> {
    if cfg!(feature = "dry") {
        return Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Probe"));
    }
    let dir = unsafe { take(SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?) };
    Some(Path::new(&dir).join("Husch"))
}

/// Verschiebt ein Admin-Fenster ueber den Helfer.
pub fn fit_admin(out: Out, h: HWND, fit: crate::window::Fit) {
    let h = (h.0 as isize).to_string();
    thread::spawn(move || {
        if !helper(&["fit", &h, &fit.arg()]).and_then(|mut c| c.wait()).is_ok_and(|s| s.success()) {
            out.send(Event::FitFailed);
        }
    });
}

/// UIAccess gibt es nur ueber die Shell, ein direkter Start wird abgelehnt.
fn run_helper(exe: &Path, args: &str) -> bool {
    let (exe, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(args));
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS,
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut i).is_err() || i.hProcess.is_invalid() {
            return false;
        }
        let mut code = 1;
        let done = WaitForSingleObject(i.hProcess, 5000) == WAIT_OBJECT_0 && GetExitCodeProcess(i.hProcess, &mut code).is_ok();
        let _ = CloseHandle(i.hProcess);
        done && code == 0
    }
}

/// Dateien, die Windows als Administrator starten kann
pub fn is_program(path: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("");
    ["exe", "bat", "cmd", "msc", "lnk"].iter().any(|p| ext.eq_ignore_ascii_case(p))
}

pub fn index_helper(file: &Path, fast: bool) -> bool {
    let Some(file) = file.to_str() else { return false };
    helper(&["index", file, if fast { "1" } else { "0" }]).and_then(|mut c| c.wait()).is_ok_and(|s| s.success())
}

fn hand_over(args: &[&str]) {
    unsafe {
        // Die gestartete App darf sich in den Vordergrund holen.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    if let Ok(mut c) = helper(args) {
        thread::spawn(move || c.wait());
    }
}

fn reveal(path: &str) -> Result<()> {
    unsafe {
        let mut item = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path), None, &mut item, 0, None)?;
        let r = SHOpenFolderAndSelectItems(item, None, 0);
        CoTaskMemFree(Some(item as _));
        r
    }
}

/// Unsichtbares eigenes Fenster im Vordergrund. Ohne das blinken Abfragen und
/// Dialoge des Hilfsprozesses nur in der Taskleiste.
pub fn front() -> HWND {
    unsafe {
        let style = WS_POPUP | WS_VISIBLE;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Static"), w!("Husch"), style, 0, 0, 0, 0, None, None, None, None)
            .unwrap_or_default();
        crate::window::focus_own(h);
        h
    }
}

fn admin(file: &HSTRING, dir: Option<&Path>) {
    unsafe {
        let owner = front();
        let Err(e) = execute(file, "", dir, Some(owner)) else { return };
        // Wer die Abfrage ablehnt, braucht keine Meldung.
        if e.code() != ERROR_CANCELLED.to_hresult() {
            let text = HSTRING::from(tr("Das lässt sich nicht als Administrator starten."));
            MessageBoxW(Some(owner), &text, w!("Husch"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
        }
    }
}

fn open(file: &HSTRING, dir: Option<&Path>) {
    let _ = execute(file, "", dir, None);
}

/// Programmdatei und Startangaben aus dem Eintrag im Startmenue
fn linked(id: &str) -> Result<(String, String)> {
    const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
    const ARGS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436F2667_14E2_4FEB_B30A_146C53B5B674), pid: 100 };
    unsafe {
        let i: IShellItem2 = SHCreateItemFromParsingName(&target(id), None)?;
        Ok((take(i.GetString(&TARGET)?), i.GetString(&ARGS).map(|a| take(a)).unwrap_or_default()))
    }
}

/// Leere Excel-Mappe als Vorlage. Office bringt sie mit, die Kopie sorgt nur fuer den Namen "Mappe1".
fn blank_book() -> Option<String> {
    let from = games::value(HKEY_CLASSES_ROOT, r".xlsx\Excel.Sheet.12\ShellNew", "FileName")?;
    let to = crate::store::path("Mappe.xlsx")?;
    if !to.is_file() {
        std::fs::create_dir_all(to.parent()?).ok()?;
        std::fs::copy(from, &to).ok()?;
    }
    Some(to.to_str()?.into())
}

fn act(id: &str, path: &str) -> Option<()> {
    let spec = actions::by_id(id)?;
    let (exe, own) = match spec.alias() {
        Some(a) => (format!(r"{}\Microsoft\WindowsApps\{a}", std::env::var("LOCALAPPDATA").ok()?), String::new()),
        None => linked(actions::owner(id)).ok()?,
    };
    let path = match path {
        "" if spec.is_excel() => blank_book().unwrap_or_default(),
        "" if spec.needs != actions::Needs::Nothing && !cfg!(feature = "dry") => pick("folder", HWND::default()).ok()?,
        p => p.into(),
    };
    // Ohne Vorlage startet Excel wenigstens ganz normal.
    let args = if spec.is_excel() && path.is_empty() { String::new() } else { spec.args(&path)? };
    let args = format!("{own} {args}");
    if cfg!(feature = "dry") {
        return std::fs::write(crate::store::path("gestartet.txt")?, format!("{exe}|{}", args.trim())).ok();
    }
    execute(&HSTRING::from(&exe), args.trim(), None, None).ok()
}

/// Mit `admin` (Fenster fuer die Abfrage) startet Windows das Programm mit Administratorrechten.
fn execute(file: &HSTRING, args: &str, dir: Option<&Path>, admin: Option<HWND>) -> Result<()> {
    let dir = dir.map(|d| HSTRING::from(d.as_os_str()));
    let args = HSTRING::from(args);
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: if admin.is_some() { SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI } else { SEE_MASK_NOASYNC },
            hwnd: admin.unwrap_or_default(),
            lpVerb: if admin.is_some() { w!("runas") } else { PCWSTR::null() },
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: if args.is_empty() { PCWSTR::null() } else { PCWSTR(args.as_ptr()) },
            lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn admin_only_for_programs() {
        assert!(is_program(r"C:\a\Setup.EXE") && is_program(r"C:\a b\x.cmd"));
        assert!(!is_program(r"C:\a\brief.pdf") && !is_program(r"C:\exe") && !is_program(r"C:\a.exe\b"));
    }

    #[test]
    fn finds_apps_and_icons() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let all = list().unwrap();
        assert!(all.len() > 10);
        let good = all.iter().take(20).filter(|a| icon(&a.0, 30).is_ok_and(|p| p.data.iter().any(|b| *b != 0))).count();
        println!("{} Apps, {good} von 20 Symbolen", all.len());
        assert!(good >= 15);
    }

    #[test]
    fn matches_running() {
        let ids = [("Microsoft.Office.WINWORD.EXE.15", "Word"), ("F0DC299D809B9700", "Zen"), ("{6D80}\\\\ShareX\\\\ShareX.exe", "ShareX"), ("Ms.Calc_8wek!App", "Rechner")];
        let raw: Vec<Raw> = ids.map(|(i, n)| (i.replace("\\\\", "\\"), n.into(), String::new())).into();
        let all = build(&raw, &Marks::default());
        let of = |p: &str, n: &str| running(&all, p, n).map(|a| a.name.to_string());
        assert_eq!(of(r"C:\Office\WINWORD.EXE", "Microsoft Word").as_deref(), Some("Word"));
        assert_eq!(of(r"C:\Zen\zen.exe", "Zen").as_deref(), Some("Zen"));
        assert_eq!(of(r"C:\ShareX\ShareX.exe", "Bildschirmfotos").as_deref(), Some("ShareX"));
        assert_eq!(of(r"C:\Program Files\WindowsApps\Ms.Calc_11.2_x64__8wek\calc.exe", "x").as_deref(), Some("Rechner"));
        assert_eq!((of(r"C:\a\X.exe", "Egal"), of("", "")), (None, None));
    }
}
