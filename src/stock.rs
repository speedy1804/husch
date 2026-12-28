//! Vorrat an Programmsymbolen: eine kleine Datei je Symbolgroesse, damit nach dem Start sofort alle da sind.
use crate::{apps::Pixels, schedule::now, store};
use std::{collections::HashMap, fs};

const MAGIC: &[u8; 4] = b"HUS1";
/// Mehr als das liest Husch nicht ein.
const MOST: u64 = 64 << 20;
/// So lange (in Sekunden) gelten die Symbole, bevor Husch nachsieht, ob sich eins geaendert hat.
const FRESH: i64 = 24 * 3600;

/// Mehr Dateiarten merkt sich Husch nicht, Endungen kann es beliebig viele geben.
pub const KINDS: usize = 200;
/// Gaengige Dateiarten, deren Symbole schon vor der ersten Suche bereitliegen; ":" steht fuer Ordner.
pub const COMMON: [&str; 40] = [
    ":", "", "pdf", "txt", "md", "doc", "docx", "xls", "xlsx", "csv", "ppt", "pptx", "rtf", "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp",
    "mp3", "wav", "flac", "mp4", "mkv", "mov", "avi", "zip", "7z", "rar", "iso", "msi", "dll", "ini", "log", "json", "xml", "html", "ps1", "bat",
];

/// Schluessel eines Symbols: aus "F|Art|Pfad" wird "F|Art".
pub fn key(id: &str) -> &str {
    let file = id.strip_prefix("F|").and_then(|f| f.find('|'));
    file.map_or(id, |n| &id[..n + 2])
}

/// Gilt das Symbol fuer eine ganze Dateiart? Bei einzelnen Dateien steht der Pfad im Schluessel.
pub fn kind(key: &str) -> Option<&str> {
    key.strip_prefix("F|").filter(|k| !k.contains('\\') && k.len() <= 16)
}

/// Programme und Dateiarten gehoeren in den Vorrat, einzelne Dateien und Vorschaubilder nicht.
fn keeps(key: &str) -> bool {
    if key.starts_with("F|") { kind(key).is_some() } else { !key.starts_with("C|") }
}

#[derive(Default)]
pub struct Stock {
    /// Wann zuletzt alle Symbole geprueft wurden
    pub at: i64,
    pub icons: HashMap<String, Vec<u8>>,
}

fn file(size: u32) -> String {
    format!("icons-{size}.dat")
}

pub fn old(at: i64) -> bool {
    !(0..FRESH).contains(&(now() - at))
}

fn read(b: &[u8], size: u32) -> Option<Stock> {
    let (magic, b) = b.split_first_chunk::<4>()?;
    let (s, b) = b.split_first_chunk::<4>()?;
    let (at, mut b) = b.split_first_chunk::<8>()?;
    if magic != MAGIC || u32::from_le_bytes(*s) != size {
        return None;
    }
    let mut icons = HashMap::new();
    while !b.is_empty() {
        let (n, rest) = b.split_first_chunk::<2>()?;
        let (id, rest) = rest.split_at_checked(u16::from_le_bytes(*n) as usize)?;
        let (px, rest) = rest.split_at_checked((size * size * 4) as usize)?;
        icons.insert(std::str::from_utf8(id).ok()?.to_string(), px.to_vec());
        b = rest;
    }
    Some(Stock { at: i64::from_le_bytes(*at), icons })
}

/// Fehlt die Datei oder ist sie beschaedigt, ist der Vorrat leer und wird neu aufgebaut.
pub fn load(size: u32) -> Stock {
    let data = store::path(&file(size)).filter(|p| fs::metadata(p).is_ok_and(|m| m.len() <= MOST)).and_then(|p| fs::read(p).ok());
    data.and_then(|d| read(&d, size)).unwrap_or_default()
}

pub fn save(size: u32, s: &Stock) -> bool {
    let mut b = Vec::with_capacity(16 + s.icons.len() * ((size * size * 4) as usize + 80));
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&size.to_le_bytes());
    b.extend_from_slice(&s.at.to_le_bytes());
    for (id, px) in &s.icons {
        let Ok(n) = u16::try_from(id.len()) else { continue };
        b.extend_from_slice(&n.to_le_bytes());
        b.extend_from_slice(id.as_bytes());
        b.extend_from_slice(px);
    }
    store::save_bytes(&file(size), &b)
}

impl Stock {
    pub fn kinds(&self) -> impl Iterator<Item = &String> {
        self.icons.keys().filter(|k| kind(k).is_some())
    }

    /// Nimmt ein Symbol auf. `false` = genau so war es schon da, oder es gehoert nicht hierher.
    pub fn put(&mut self, id: &str, px: &Pixels) -> bool {
        let id = key(id);
        let full = || kind(id).is_some() && !self.icons.contains_key(id) && self.kinds().count() >= KINDS;
        if !keeps(id) || self.icons.get(id).is_some_and(|old| *old == px.data) || full() {
            return false;
        }
        self.icons.insert(id.into(), px.data.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_the_same() {
        let px = |n: u8| Pixels { size: 3, data: vec![n; 36] };
        let mut s = Stock { at: 77, ..Default::default() };
        assert!(s.put("a", &px(1)) && s.put("Größe!App", &px(2)));
        assert!(!s.put("a", &px(1)) && s.put("a", &px(9)));
        assert!(save(3, &s));
        let back = load(3);
        assert_eq!((back.at, &back.icons), (77, &s.icons));
        // Andere Groesse, abgeschnitten, Unsinn: leer statt Absturz
        assert!(load(4).icons.is_empty());
        let b = fs::read(store::path(&file(3)).unwrap()).unwrap();
        assert!(read(&b, 4).is_none());
        for n in 0..b.len() {
            assert!(read(&b[..n], 3).is_none_or(|s| s.icons.len() < 2), "{n}");
        }
        assert!(read(b"kaputt", 3).is_none());
        let _ = fs::remove_file(store::path(&file(3)).unwrap());
    }

    #[test]
    fn keeps_kinds_not_files() {
        assert_eq!((key(r"F|pdf|C:\a.pdf"), key("F|:|"), key("Name!App")), ("F|pdf", "F|:", "Name!App"));
        let px = Pixels { size: 1, data: vec![1; 4] };
        let mut s = Stock::default();
        assert!(s.put(r"F|pdf|C:\a.pdf", &px) && !s.put(r"F|pdf|C:\b.pdf", &px));
        assert!(!s.put(r"F|C:\a.exe|C:\a.exe", &px) && !s.put("C|bild", &px) && !s.put("F|eine-ziemlich-lange-endung|x", &px));
        for i in 0..2 * KINDS {
            s.put(&format!("F|x{i}|"), &px);
        }
        assert_eq!(s.kinds().count(), KINDS);
        assert!(s.put("App", &px) && s.icons.contains_key("F|pdf"));
    }

    #[test]
    fn checked_once_a_day() {
        assert!(old(0) && old(now() - FRESH - 1) && old(now() + 1000));
        assert!(!old(now()) && !old(now() - 3600));
    }
}
