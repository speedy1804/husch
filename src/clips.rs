//! Zwischenablage-Verlauf: merkt sich kopierte Texte, Bilder und die Pfade kopierter Dateien. Windows meldet jede Aenderung von selbst,
//! es laeuft also nichts im Hintergrund mit. Gespeichert wird nur verschluesselt (DPAPI),
//! lesbar ist die Datei nur fuer das eigene Windows-Konto auf diesem PC.
use crate::{lang::tr, say};
use crate::{
    apps::{Event, Out},
    index::lower,
    pictures, store,
};
use std::{path::Path, rc::Rc, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::HBITMAP,
        Security::Cryptography::*,
        Storage::FileSystem::GetDriveTypeW,
        System::{DataExchange::*, Memory::*, Ole::*},
        UI::{Shell::{DragQueryFileW, HDROP}, WindowsAndMessaging::*},
    },
    core::*,
};

const FILE: &str = "clips.dat";
const MAX: usize = 200;
/// Laengere Texte werden nicht gemerkt, zusammen gilt die zweite Grenze (beides in Bytes).
const ONE: usize = 100_000;
const TOTAL: usize = 1_000_000;
/// Fuer Bilder gelten eigene Grenzen, sie liegen in eigenen Dateien.
const PICS: usize = 50;
const PIC_TOTAL: usize = 100_000_000;
const DAY: i64 = 86400;
/// Auswahl oben rechts auf der Seite
pub const FILTERS: [&str; 6] = ["Alle Typen", "Nur Text", "Links", "Farben", "Bilder", "Dateien"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    /// Ein Pfad je Zeile, Ordner enden mit einem Backslash
    Files,
    /// Name der Bilddatei, Breite, Hoehe, Bytes
    Image,
}

pub struct Clip {
    pub id: u64,
    /// Zeitpunkt des Kopierens (Unix-Sekunden)
    pub at: i64,
    pub kind: Kind,
    pub text: Rc<str>,
}

/// Name, Breite, Hoehe und Bytes eines Bildes
fn picture(s: &str) -> Option<(&str, u32, u32, usize)> {
    let mut p = s.split(' ');
    let r = (p.next()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    pictures::is_name(r.0).then_some(r)
}

/// Pfad ohne den Backslash, der einen Ordner kennzeichnet
fn bare(path: &str) -> &str {
    if path.len() > 3 { path.trim_end_matches('\\') } else { path }
}

/// Liegt der Pfad auf diesem PC? Netzlaufwerke fasst Husch nicht an.
pub fn local(path: &str) -> bool {
    const REMOTE: u32 = 4;
    let mut c = path.chars();
    let (Some(d), Some(':')) = (c.next().filter(char::is_ascii_alphabetic), c.next()) else { return false };
    unsafe { GetDriveTypeW(&HSTRING::from(format!("{d}:\\"))) != REMOTE }
}

impl Clip {
    /// Name der Bilddatei
    pub fn image(&self) -> Option<&str> {
        picture(&self.text).filter(|_| self.kind == Kind::Image).map(|p| p.0)
    }

    /// Einzelne Datei: Pfad und ob es ein Ordner ist
    pub fn file(&self) -> Option<(&str, bool)> {
        (self.kind == Kind::Files && !self.text.contains('\n')).then(|| (bare(&self.text), self.text.ends_with('\\')))
    }

    pub fn label(&self) -> &'static str {
        tr(self.what())
    }

    fn what(&self) -> &'static str {
        match self.kind {
            Kind::Text if self.is_link() => "Link",
            Kind::Text if self.color().is_some() => tr("Farbe"),
            Kind::Text => "Text",
            Kind::Image => tr("Bild"),
            Kind::Files => match self.file() {
                Some((_, true)) => tr("Ordner"),
                Some(_) => tr("Datei"),
                None => tr("Dateien"),
            },
        }
    }

    /// Nur ein Farbwert wie #FF6363
    pub fn color(&self) -> Option<u32> {
        let t = self.text.trim();
        (self.kind == Kind::Text && t.starts_with('#')).then(|| crate::config::parse_color(t))?
    }

    /// Passt der Eintrag zum Filter? Die Nummern stehen in `FILTERS`.
    pub fn fits(&self, filter: u8) -> bool {
        match filter {
            1 => self.kind == Kind::Text && !self.is_link() && self.color().is_none(),
            2 => self.kind == Kind::Text && self.is_link(),
            3 => self.color().is_some(),
            4 => self.kind == Kind::Image,
            5 => self.kind == Kind::Files,
            _ => true,
        }
    }

    /// Breite, Hoehe und Bytes eines Bildes
    pub fn size(&self) -> Option<(u32, u32, u64)> {
        picture(&self.text).filter(|_| self.kind == Kind::Image).map(|p| (p.1, p.2, p.3 as u64))
    }

    pub fn glyph(&self) -> char {
        match self.kind {
            Kind::Text if self.is_link() => '\u{E71B}',
            Kind::Text => '\u{E8C8}',
            Kind::Image => '\u{E8B9}',
            Kind::Files if self.file().is_some_and(|f| f.1) => '\u{E8B7}',
            Kind::Files => '\u{E8A5}',
        }
    }

    /// Anfang des Textes in einer Zeile
    pub fn title(&self) -> String {
        match self.kind {
            Kind::Text => {}
            Kind::Image => return tr("Bild").into(),
            Kind::Files => {
                let first = bare(self.text.lines().next().unwrap_or(""));
                let name = first.rsplit('\\').find(|n| !n.is_empty()).unwrap_or(first);
                return match self.text.lines().count() {
                    0 | 1 => name.into(),
                    2 => say!("{name} und 1 weitere", "{name} and 1 more"),
                    n => say!("{name} und {} weitere", "{name} and {} more", n - 1),
                };
            }
        }
        const LEN: usize = 60;
        // Mehr als den Anfang braucht es nicht, auch bei sehr langen Texten.
        let start: String = self.text.trim_start().chars().take(400).collect();
        let line = start.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() <= LEN && start.len() == self.text.trim_start().len() {
            return line;
        }
        line.chars().take(LEN).chain(['…']).collect()
    }

    pub fn is_link(&self) -> bool {
        let t = self.text.trim();
        (t.starts_with("https://") || t.starts_with("http://")) && !t.contains(char::is_whitespace)
    }

    /// Ordner einer einzelnen Datei, der eigene Benutzerordner kurz als ~
    pub fn place(&self) -> String {
        let first = bare(self.text.lines().next().unwrap_or(""));
        let dir = first.rsplit_once('\\').map_or("", |d| d.0);
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        match dir.strip_prefix(&home).filter(|r| !home.is_empty() && (r.is_empty() || r.starts_with('\\'))) {
            Some(r) => format!("~{r}"),
            None => dir.into(),
        }
    }

    /// Alle Woerter der Suche kommen irgendwo im Text vor.
    pub fn has(&self, words: &[String]) -> bool {
        let text = match (self.kind, picture(&self.text)) {
            (Kind::Image, Some((_, w, h, _))) => format!("bild foto image picture photo screenshot {w} × {h} {w}x{h}"),
            _ => lower(&self.text),
        };
        words.iter().all(|w| text.contains(w.as_str()))
    }
}

/// Der Verlauf, das Neueste zuerst
#[derive(Default)]
pub struct Clips {
    list: Vec<Clip>,
    next: u64,
    /// So viele Tage bleibt etwas; 0 = nur bis Husch beendet wird, dann gibt es auch keine Datei.
    days: u32,
    dirty: bool,
    /// Bilddateien, die wir auf der Platte haben
    pics: Vec<String>,
}

impl Clips {
    pub fn load(days: u32, now: i64) -> Self {
        let mut c = Self { days, pics: pictures::stored(), ..Default::default() };
        if days == 0 {
            c.dirty = store::exists(FILE);
        } else if let Some(raw) = store::path(FILE).and_then(|p| std::fs::read(p).ok()).and_then(|b| crypt(&b, false)) {
            c.unpack(&raw);
            c.prune(now);
        }
        // Reste, etwa nach einem Absturz
        c.sweep();
        c
    }

    pub fn iter(&self) -> impl Iterator<Item = &Clip> {
        self.list.iter()
    }

    /// Loescht Bilddateien, zu denen es keinen Eintrag mehr gibt.
    fn sweep(&mut self) {
        let used: Vec<&str> = self.list.iter().filter_map(Clip::image).collect();
        self.pics.retain(|p| {
            let keep = used.contains(&p.as_str());
            if !keep {
                pictures::remove(p);
            }
            keep
        });
    }

    /// Kam noch an, soll aber nicht gemerkt werden.
    pub fn refuse(&mut self, kind: Kind, text: &str) {
        if let (Kind::Image, Some(p)) = (kind, picture(text)) {
            self.pics.push(p.0.into());
            self.sweep();
        }
    }

    pub fn close(&mut self) {
        self.save();
        if self.days == 0 {
            self.list.clear();
            self.sweep();
        }
    }

    pub fn get(&self, id: u64) -> Option<(Kind, Rc<str>)> {
        self.list.iter().find(|c| c.id == id).map(|c| (c.kind, c.text.clone()))
    }

    /// Dasselbe noch einmal kopiert rueckt nur nach oben.
    pub fn add(&mut self, kind: Kind, text: &str, now: i64) {
        if text.trim().is_empty() || text.len() > ONE {
            return;
        }
        if kind == Kind::Image {
            let Some(p) = picture(text) else { return };
            if !self.pics.iter().any(|x| x == p.0) {
                self.pics.push(p.0.into());
            }
        }
        self.list.retain(|c| c.kind != kind || *c.text != *text);
        self.next += 1;
        self.list.insert(0, Clip { id: self.next, at: now, kind, text: text.into() });
        self.dirty = true;
        self.prune(now);
    }

    pub fn remove(&mut self, id: u64) {
        self.list.retain(|c| c.id != id);
        self.dirty = true;
        self.sweep();
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.dirty = true;
        self.sweep();
        self.save();
    }

    pub fn keep(&mut self, days: u32, now: i64) {
        if days != self.days {
            self.days = days;
            self.dirty = true;
            self.prune(now);
            self.save();
        }
    }

    /// Wirft weg, was zu alt oder zu viel ist.
    pub fn prune(&mut self, now: i64) {
        let (before, mut size, mut pics, mut pic_size) = (self.list.len(), 0, 0, 0);
        let oldest = if self.days == 0 { i64::MIN } else { now - self.days as i64 * DAY };
        self.list.truncate(MAX);
        self.list.retain(|c| {
            size += c.text.len();
            if let Some(p) = picture(&c.text).filter(|_| c.kind == Kind::Image) {
                pics += 1;
                pic_size += p.3;
                if pics > PICS || pic_size > PIC_TOTAL {
                    return false;
                }
            }
            c.at >= oldest && size <= TOTAL
        });
        if self.list.len() != before {
            self.dirty = true;
            self.sweep();
        }
    }

    pub fn save(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        if self.days == 0 || self.list.is_empty() {
            let _ = store::path(FILE).map(std::fs::remove_file);
        } else if let Some(b) = crypt(&self.pack(), true) {
            store::save_bytes(FILE, &b);
        }
    }

    fn pack(&self) -> Vec<u8> {
        let mut v = Vec::new();
        for c in &self.list {
            v.extend(c.at.to_le_bytes());
            // Die obersten zwei Bits nennen die Art, bei Text sind sie wie frueher 0.
            v.extend((c.text.len() as u32 | (c.kind as u32) << 30).to_le_bytes());
            v.extend(c.text.as_bytes());
        }
        v
    }

    fn unpack(&mut self, mut b: &[u8]) {
        while let Some((at, rest)) = b.split_first_chunk() {
            let Some((len, rest)) = rest.split_first_chunk() else { return };
            let len = u32::from_le_bytes(*len);
            let kind = match len >> 30 {
                0 => Kind::Text,
                1 => Kind::Files,
                2 => Kind::Image,
                _ => return,
            };
            let Some((text, rest)) = rest.split_at_checked((len & 0x3FFF_FFFF) as usize) else { return };
            let Ok(text) = std::str::from_utf8(text) else { return };
            self.next += 1;
            self.list.push(Clip { id: self.next, at: i64::from_le_bytes(*at), kind, text: text.into() });
            b = rest;
        }
    }
}

/// Ver- oder entschluesselt mit dem Schluessel des Windows-Kontos.
pub fn crypt(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let r = if lock {
            CryptProtectData(&from, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        };
        r.ok()?;
        let v = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(v)
    }
}

/// Was gerade in der Zwischenablage liegt
#[derive(PartialEq, Debug)]
pub enum Found {
    /// Nichts Brauchbares oder als geheim markiert
    Nothing,
    Text(String),
    Files(String),
    /// Das Bild selbst holt der Hilfsprozess.
    Image,
}

/// Holt, was kopiert wurde. Das laeuft nebenher, denn ein haengendes Programm kann dabei bremsen.
pub fn fetch(out: Out) {
    thread::spawn(move || {
        if cfg!(feature = "dry") {
            // Tests fassen die echte Zwischenablage nicht an.
            let files = store::load("kopie-dateien.txt");
            if store::exists("kopie.png") {
                crate::apps::keep_picture(&out);
            } else if !files.is_empty() {
                out.send(Event::Clip(Kind::Files, mark(files.lines().map(String::from).collect())));
            } else {
                out.send(Event::Clip(Kind::Text, store::load("kopie.txt")));
            }
            return;
        }
        for _ in 0..20 {
            if let Some(found) = read() {
                match found {
                    Found::Nothing => {}
                    Found::Text(t) => out.send(Event::Clip(Kind::Text, t)),
                    Found::Files(f) => out.send(Event::Clip(Kind::Files, mark(f.lines().map(String::from).collect()))),
                    Found::Image => crate::apps::keep_picture(&out),
                }
                return;
            }
            thread::sleep(Duration::from_millis(30));
        }
    });
}

/// Haengt Ordnern einen Backslash an, so weiss die Anzeige spaeter ohne Nachsehen Bescheid.
fn mark(paths: Vec<String>) -> String {
    let one = |p: String| if !p.ends_with('\\') && local(&p) && Path::new(&p).is_dir() { p + "\\" } else { p };
    paths.into_iter().map(one).collect::<Vec<_>>().join("\n")
}

/// `None` = gerade belegt. Dateien gehen vor Text, Text vor Bild (Excel etwa liefert beides).
pub fn read() -> Option<Found> {
    unsafe {
        OpenClipboard(None).ok()?;
        let r = look();
        let _ = CloseClipboard();
        Some(r)
    }
}

unsafe fn look() -> Found {
    unsafe {
        let has = |f: u32| IsClipboardFormatAvailable(f).is_ok();
        if secret() {
            Found::Nothing
        } else if has(CF_HDROP.0 as u32) {
            files().map_or(Found::Nothing, Found::Files)
        } else if has(CF_UNICODETEXT.0 as u32) {
            text().map_or(Found::Nothing, Found::Text)
        } else if has(CF_BITMAP.0 as u32) || has(RegisterClipboardFormatW(w!("PNG"))) {
            Found::Image
        } else {
            Found::Nothing
        }
    }
}

/// Gibt `f` das Bild als PNG (falls vorhanden) und als Bitmap. Prueft vorher alles noch einmal,
/// denn inzwischen kann etwas anderes kopiert worden sein. `None` = belegt
pub fn image<R>(f: impl FnOnce(Option<Vec<u8>>, HBITMAP) -> R) -> Option<Option<R>> {
    unsafe {
        OpenClipboard(None).ok()?;
        let r = (look() == Found::Image).then(|| {
            let png = block(RegisterClipboardFormatW(w!("PNG")), |p, n| std::slice::from_raw_parts(p, n).to_vec());
            let bmp = GetClipboardData(CF_BITMAP.0 as u32).map_or(HBITMAP::default(), |h| HBITMAP(h.0));
            f(png, bmp)
        });
        let _ = CloseClipboard();
        Some(r)
    }
}

unsafe fn files() -> Option<String> {
    unsafe {
        let h = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
        let n = DragQueryFileW(h, u32::MAX, None);
        let mut all = String::new();
        for i in 0..n {
            let mut buf = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
            let len = DragQueryFileW(h, i, Some(&mut buf)) as usize;
            if i > 0 {
                all.push('\n');
            }
            all += &String::from_utf16_lossy(&buf[..len]);
            if all.len() > ONE {
                return None;
            }
        }
        (!all.is_empty()).then_some(all)
    }
}

/// Warum ein Eintrag nicht zurueck in die Zwischenablage kam
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fail {
    Busy,
    /// Datei verschoben oder geloescht
    Missing,
}

/// Legt Dateien oder ein Bild wieder in die Zwischenablage, im Hilfsprozess.
pub fn put(kind: Kind, data: &str) -> std::result::Result<(), Fail> {
    let formats = match kind {
        Kind::Text => return Err(Fail::Missing),
        Kind::Files => {
            let mut paths: Vec<&str> = data.lines().map(bare).collect();
            paths.retain(|p| !local(p) || Path::new(p).exists());
            if paths.is_empty() {
                return Err(Fail::Missing);
            }
            // DROPFILES: Abstand bis zur Liste, Punkt (0, 0), nein, UTF-16
            let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
            for p in paths {
                b.extend(p.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            }
            b.extend([0, 0]);
            // 1 = kopieren, nie verschieben
            vec![(CF_HDROP.0 as u32, b), (unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }, vec![1, 0, 0, 0])]
        }
        Kind::Image => {
            let png = picture(data).and_then(|p| pictures::load(p.0)).ok_or(Fail::Missing)?;
            let dib = pictures::dib(&png).ok_or(Fail::Missing)?;
            vec![(unsafe { RegisterClipboardFormatW(w!("PNG")) }, png), (CF_DIB.0 as u32, dib)]
        }
    };
    if cfg!(feature = "dry") {
        let what: Vec<String> = formats.iter().map(|f| f.1.len().to_string()).collect();
        store::save("kopiert.txt", &format!("{kind:?} {data} [{}]", what.join(",")));
        return Ok(());
    }
    if (0..20).any(|_| {
        let ok = fill(&formats);
        if !ok {
            thread::sleep(Duration::from_millis(30));
        }
        ok
    }) {
        Ok(())
    } else {
        Err(Fail::Busy)
    }
}

fn fill(formats: &[(u32, Vec<u8>)]) -> bool {
    unsafe {
        // Ohne eigenes Fenster nimmt Windows nichts an.
        let Ok(h) = CreateWindowExW(Default::default(), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)
        else {
            return false;
        };
        let mut ok = false;
        if OpenClipboard(Some(h)).is_ok() {
            ok = EmptyClipboard().is_ok();
            for (f, data) in formats.iter().filter(|_| ok) {
                let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else {
                    ok = false;
                    break;
                };
                let p = GlobalLock(g) as *mut u8;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                    let _ = GlobalUnlock(g);
                }
                if p.is_null() || SetClipboardData(*f, Some(HANDLE(g.0))).is_err() {
                    let _ = GlobalFree(Some(g));
                    ok = false;
                    break;
                }
            }
            let _ = CloseClipboard();
        }
        let _ = DestroyWindow(h);
        ok
    }
}

/// So kennzeichnen Passwort-Manager und Browser, was in keinen Verlauf soll.
unsafe fn secret() -> bool {
    unsafe {
        let format = |name| RegisterClipboardFormatW(name);
        let has = |f| IsClipboardFormatAvailable(f).is_ok();
        if has(format(w!("ExcludeClipboardContentFromMonitorProcessing"))) || has(format(w!("Clipboard Viewer Ignore"))) {
            return true;
        }
        let may = format(w!("CanIncludeInClipboardHistory"));
        // Ist die Angabe da, aber unlesbar, gilt der Inhalt vorsichtshalber als geheim.
        has(may) && !block(may, |p, n| n >= 4 && (p as *const u32).read_unaligned() != 0).unwrap_or(false)
    }
}

unsafe fn text() -> Option<String> {
    unsafe {
        block(CF_UNICODETEXT.0 as u32, |p, n| {
            let all = std::slice::from_raw_parts(p as *const u16, n / 2);
            let len = all.iter().position(|c| *c == 0).unwrap_or(all.len());
            (len <= ONE).then(|| String::from_utf16_lossy(&all[..len]))
        })?
    }
}

/// Zugriff auf den Speicherblock eines Formats (Adresse, Bytes)
unsafe fn block<R>(format: u32, f: impl FnOnce(*const u8, usize) -> R) -> Option<R> {
    unsafe {
        let g = HGLOBAL(GetClipboardData(format).ok()?.0);
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return None;
        }
        let r = f(p, GlobalSize(g));
        let _ = GlobalUnlock(g);
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(c: &Clips) -> Vec<(i64, &str)> {
        c.iter().map(|c| (c.at, &*c.text)).collect()
    }
    #[test]
    fn newest_first_without_doubles() {
        let mut c = Clips { days: 7, ..Default::default() };
        for (n, t) in ["a", "b", " \n", "a", &"x".repeat(ONE + 1)].iter().enumerate() {
            c.add(Kind::Text, t, n as i64);
        }
        assert_eq!(all(&c), [(3, "a"), (1, "b")]);
        let id = c.iter().next().unwrap().id;
        c.remove(id);
        assert_eq!((all(&c), c.get(id)), (vec![(1, "b")], None));
    }
    #[test]
    fn limits() {
        let mut c = Clips { days: 2, ..Default::default() };
        c.add(Kind::Text, "alt", 0);
        c.add(Kind::Text, "neu", DAY);
        c.prune(2 * DAY + 1);
        assert_eq!(all(&c), [(DAY, "neu")]);
        for n in 0..300 {
            c.add(Kind::Text, &n.to_string(), DAY);
        }
        assert_eq!((c.list.len(), &*c.list[0].text), (MAX, "299"));
        for n in 0..20 {
            c.add(Kind::Text, &format!("{n}{}", "x".repeat(ONE - 9)), DAY);
        }
        assert!(c.list.iter().map(|c| c.text.len()).sum::<usize>() <= TOTAL && c.list.len() >= 10);
        let mut c = Clips::default();
        c.add(Kind::Text, "bleibt bis zum Ende", 0);
        c.prune(999 * DAY);
        assert_eq!(c.list.len(), 1);
    }
    #[test]
    fn encrypted_roundtrip() {
        let mut c = Clips { days: 1, ..Default::default() };
        c.add(Kind::Text, "Zeile 1\r\n\tZeile 2 😀 ", 5);
        c.add(Kind::Text, "geheim-aber-nicht-markiert", 6);
        c.add(Kind::Files, "C:\\a.txt\nC:\\b\\", 7);
        c.add(Kind::Image, "0123456789abcdef 10 20 300", 8);
        let b = crypt(&c.pack(), true).unwrap();
        assert!(!b.windows(6).any(|w| w == b"geheim"));
        let mut d = Clips::default();
        d.unpack(&crypt(&b, false).unwrap());
        assert_eq!(all(&d), all(&c));
        assert_eq!(d.iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Image, Kind::Files, Kind::Text, Kind::Text]);
        assert!(crypt(b"Unsinn", false).is_none());
        // Abgeschnittenes bringt nichts zum Absturz.
        let raw = c.pack();
        for n in 0..raw.len() {
            Clips::default().unpack(&raw[..n]);
        }
    }
    #[test]
    fn labels() {
        let c = |t: &str| Clip { id: 0, at: 0, kind: Kind::Text, text: t.into() };
        let f = |t: &str| Clip { kind: Kind::Files, ..c(t) };
        assert_eq!((f("D:\\x\\a.txt").title(), f("D:\\x\\").title(), f("D:\\").title()), ("a.txt".into(), "x".into(), "D:".into()));
        assert_eq!((f("D:\\x\\").label(), f("D:\\a\nD:\\b\nD:\\c").title()), ("Ordner", "a und 2 weitere".into()));
        assert_eq!((f("D:\\x\\a.txt").place(), f("D:\\x\\").place()), ("D:\\x".into(), "D:".into()));
        assert!(f("D:\\x\\a.txt").fits(5) && !f("D:\\x\\a.txt").fits(1) && c("https://a.de").fits(2));
        assert!(c("#FF6363 ").fits(3) && !c("#FF6363").fits(1) && c("123456").color().is_none() && c("a").fits(0));
        let i = Clip { kind: Kind::Image, ..c("0123456789abcdef 10 20 300") };
        assert!(i.image().is_some() && i.has(&["bild".into(), "10".into()]) && i.size().is_some_and(|s| (s.0, s.1) == (10, 20)));
        assert!(!local("\\\\server\\x") && !local("") && local("C:\\Windows"));
        assert_eq!(c("\n  Hallo\n\tWelt ").title(), "Hallo Welt");
        assert_eq!(c(&"ä".repeat(5000)).title().chars().count(), 61);
        assert!(c("https://a.de/b").is_link() && !c("https://a.de und mehr").is_link());
        assert!(!c("Größe und Maß").has(&["mass".into()]) && c("Größe und Maß").has(&["größe".into(), "und".into()]));
    }
    #[test]
    fn pictures_have_limits() {
        let mut c = Clips { days: 7, ..Default::default() };
        for n in 0..60 {
            c.add(Kind::Image, &format!("{n:016x} 9 9 1000"), n);
        }
        assert_eq!((c.list.len(), c.pics.len()), (PICS, PICS));
        c.add(Kind::Image, &format!("{:016x} 9 9 {}", 99, PIC_TOTAL - 1000), 99);
        assert_eq!((c.list.len(), c.pics.len()), (2, 2));
        c.refuse(Kind::Image, "00000000000000aa 9 9 9");
        c.clear();
        assert!(c.pics.is_empty());
    }
}
