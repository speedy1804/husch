//! Zwischenablage-Verlauf: merkt sich kopierten Text. Windows meldet jede Aenderung von selbst,
//! es laeuft also nichts im Hintergrund mit. Gespeichert wird nur verschluesselt (DPAPI),
//! lesbar ist die Datei nur fuer das eigene Windows-Konto auf diesem PC.
use crate::{
    apps::{Event, Out},
    index::lower,
    store,
};
use std::{rc::Rc, thread, time::Duration};
use windows::{
    Win32::{
        Foundation::*,
        Security::Cryptography::*,
        System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
    },
    core::*,
};

const FILE: &str = "clips.dat";
const MAX: usize = 200;
/// Laengere Texte werden nicht gemerkt, zusammen gilt die zweite Grenze (beides in Bytes).
const ONE: usize = 100_000;
const TOTAL: usize = 1_000_000;
const DAY: i64 = 86400;

pub struct Clip {
    pub id: u64,
    /// Zeitpunkt des Kopierens (Unix-Sekunden)
    pub at: i64,
    pub text: Rc<str>,
}

impl Clip {
    /// Anfang des Textes in einer Zeile
    pub fn title(&self) -> String {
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

    pub fn note(&self, now: i64) -> String {
        let s = (now - self.at).max(0);
        let ago = match s {
            0..60 => "gerade eben".into(),
            60..3600 => format!("vor {} Min.", s / 60),
            3600..DAY => format!("vor {} Std.", s / 3600),
            _ if s < 2 * DAY => "vor 1 Tag".into(),
            _ => format!("vor {} Tagen", s / DAY),
        };
        match self.text.trim().lines().count() {
            0 | 1 => ago,
            n => format!("{ago}  ·  {n} Zeilen"),
        }
    }

    /// Alle Woerter der Suche kommen irgendwo im Text vor.
    pub fn has(&self, words: &[String]) -> bool {
        let text = lower(&self.text);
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
}

impl Clips {
    pub fn load(days: u32, now: i64) -> Self {
        let mut c = Self { days, ..Default::default() };
        if days == 0 {
            c.dirty = store::exists(FILE);
        } else if let Some(raw) = store::path(FILE).and_then(|p| std::fs::read(p).ok()).and_then(|b| crypt(&b, false)) {
            c.unpack(&raw);
            c.prune(now);
        }
        c
    }

    pub fn iter(&self) -> impl Iterator<Item = &Clip> {
        self.list.iter()
    }

    pub fn get(&self, id: u64) -> Option<Rc<str>> {
        self.list.iter().find(|c| c.id == id).map(|c| c.text.clone())
    }

    /// Dasselbe noch einmal kopiert rueckt nur nach oben.
    pub fn add(&mut self, text: &str, now: i64) {
        if text.trim().is_empty() || text.len() > ONE {
            return;
        }
        self.list.retain(|c| *c.text != *text);
        self.next += 1;
        self.list.insert(0, Clip { id: self.next, at: now, text: text.into() });
        self.dirty = true;
        self.prune(now);
    }

    pub fn remove(&mut self, id: u64) {
        self.list.retain(|c| c.id != id);
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.dirty = true;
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
        let (before, mut size) = (self.list.len(), 0);
        let oldest = if self.days == 0 { i64::MIN } else { now - self.days as i64 * DAY };
        self.list.truncate(MAX);
        self.list.retain(|c| {
            size += c.text.len();
            c.at >= oldest && size <= TOTAL
        });
        self.dirty |= self.list.len() != before;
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
            v.extend((c.text.len() as u32).to_le_bytes());
            v.extend(c.text.as_bytes());
        }
        v
    }

    fn unpack(&mut self, mut b: &[u8]) {
        while let Some((at, rest)) = b.split_first_chunk() {
            let Some((len, rest)) = rest.split_first_chunk() else { return };
            let Some((text, rest)) = rest.split_at_checked(u32::from_le_bytes(*len) as usize) else { return };
            let Ok(text) = std::str::from_utf8(text) else { return };
            self.next += 1;
            self.list.push(Clip { id: self.next, at: i64::from_le_bytes(*at), text: text.into() });
            b = rest;
        }
    }
}

/// Ver- oder entschluesselt mit dem Schluessel des Windows-Kontos.
fn crypt(data: &[u8], lock: bool) -> Option<Vec<u8>> {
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

/// Holt den kopierten Text. Das laeuft nebenher, denn ein haengendes Programm kann dabei bremsen.
pub fn fetch(out: Out) {
    thread::spawn(move || {
        if cfg!(feature = "dry") {
            // Tests fassen die echte Zwischenablage nicht an.
            out.send(Event::Clip(store::load("kopie.txt")));
            return;
        }
        for _ in 0..20 {
            if let Some(found) = read() {
                if let Some(t) = found {
                    out.send(Event::Clip(t));
                }
                return;
            }
            thread::sleep(Duration::from_millis(30));
        }
    });
}

/// `None` = gerade belegt, `Some(None)` = kein Text oder als geheim markiert
pub fn read() -> Option<Option<String>> {
    unsafe {
        OpenClipboard(None).ok()?;
        let r = if secret() { None } else { text() };
        let _ = CloseClipboard();
        Some(r)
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
            c.add(t, n as i64);
        }
        assert_eq!(all(&c), [(3, "a"), (1, "b")]);
        let id = c.iter().next().unwrap().id;
        c.remove(id);
        assert_eq!((all(&c), c.get(id)), (vec![(1, "b")], None));
    }
    #[test]
    fn limits() {
        let mut c = Clips { days: 2, ..Default::default() };
        c.add("alt", 0);
        c.add("neu", DAY);
        c.prune(2 * DAY + 1);
        assert_eq!(all(&c), [(DAY, "neu")]);
        for n in 0..300 {
            c.add(&n.to_string(), DAY);
        }
        assert_eq!((c.list.len(), &*c.list[0].text), (MAX, "299"));
        for n in 0..20 {
            c.add(&format!("{n}{}", "x".repeat(ONE - 9)), DAY);
        }
        assert!(c.list.iter().map(|c| c.text.len()).sum::<usize>() <= TOTAL && c.list.len() >= 10);
        let mut c = Clips::default();
        c.add("bleibt bis zum Ende", 0);
        c.prune(999 * DAY);
        assert_eq!(c.list.len(), 1);
    }
    #[test]
    fn encrypted_roundtrip() {
        let mut c = Clips { days: 1, ..Default::default() };
        c.add("Zeile 1\r\n\tZeile 2 😀 ", 5);
        c.add("geheim-aber-nicht-markiert", 6);
        let b = crypt(&c.pack(), true).unwrap();
        assert!(!b.windows(6).any(|w| w == b"geheim"));
        let mut d = Clips::default();
        d.unpack(&crypt(&b, false).unwrap());
        assert_eq!(all(&d), all(&c));
        assert!(crypt(b"Unsinn", false).is_none());
        // Abgeschnittenes bringt nichts zum Absturz.
        let raw = c.pack();
        for n in 0..raw.len() {
            Clips::default().unpack(&raw[..n]);
        }
    }
    #[test]
    fn labels() {
        let c = |t: &str| Clip { id: 0, at: 0, text: t.into() };
        assert_eq!(c("\n  Hallo\n\tWelt ").title(), "Hallo Welt");
        assert_eq!(c(&"ä".repeat(5000)).title().chars().count(), 61);
        assert_eq!(c("a\r\nb").note(59), "gerade eben  ·  2 Zeilen");
        assert_eq!([60, 7200, DAY, 3 * DAY].map(|t| c("a").note(t)), ["vor 1 Min.", "vor 2 Std.", "vor 1 Tag", "vor 3 Tagen"]);
        assert!(c("https://a.de/b").is_link() && !c("https://a.de und mehr").is_link());
        assert!(!c("Größe und Maß").has(&["mass".into()]) && c("Größe und Maß").has(&["größe".into(), "und".into()]));
    }
}
