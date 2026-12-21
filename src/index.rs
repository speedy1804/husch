//! Index aller Datei- und Ordnernamen fuer die Dateisuche.
//!
//! Ein Hilfsprozess laeuft einmal ueber alle festen Laufwerke und schreibt eine kompakte Datei.
//! Beim Suchen wird sie nur eingeblendet (Memory Mapping), belegt also keinen eigenen Speicher.
//! Gelesen werden ausschliesslich Namen und Aenderungsdatum, nie Inhalte.
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    fs::{self, File},
    io::{BufWriter, Write},
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::Path,
    sync::{Condvar, Mutex},
    thread,
};
use windows::{
    Win32::{Foundation::*, Storage::FileSystem::*, System::Memory::*},
    core::*,
};

const MAGIC: u32 = u32::from_le_bytes(*b"HSX1");
const DIR: u8 = 1;
/// Systemordner, Programme, Zwischenspeicher: werden gefunden, stehen aber weiter unten.
const LOW: u8 = 2;
const NONE: u32 = u32::MAX;
/// So viele der besten Kandidaten werden geprueft, bis genug vorhandene Dateien da sind.
const KEEP: usize = 400;

/// Kleinschreibung, bei der jedes Zeichen gleich viele Bytes behaelt.
pub fn lower(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) if x.len_utf8() == c.len_utf8() => x,
                _ => c,
            }
        })
        .collect()
}

/// Feste Laufwerke wie "C:". Netz- und Wechsellaufwerke bleiben aussen vor.
pub fn drives() -> Vec<String> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:", (b'A' + i) as char))
        .filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(format!("{d}\\"))) } == 3)
        .collect()
}

pub fn skipped(low: &str) -> bool {
    matches!(low, "$recycle.bin" | "system volume information" | "winsxs")
}

fn minor(low: &str) -> bool {
    low.starts_with(['.', '$'])
        || matches!(
            low,
            "windows" | "program files" | "program files (x86)" | "programdata" | "appdata" | "node_modules" | "__pycache__"
        )
}

/// Tage seit 1601, passt bis zum Jahr 1780 + 1601 in 16 Bit.
fn days(filetime: u64) -> u16 {
    (filetime / 864_000_000_000).min(u16::MAX as u64) as u16
}

fn today() -> u16 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (unix / 86400 + 134_774) as u16
}

struct Entry {
    end: u32,
    /// Nummer im Ordnerverzeichnis oder NONE
    dir: u32,
    days: u16,
    flags: u8,
}

/// Inhalt eines Ordners
struct Block {
    dir: u32,
    names: String,
    entries: Vec<Entry>,
}

#[derive(Default)]
struct Queue {
    todo: Vec<(u32, String, bool)>,
    dirs: u32,
    busy: usize,
}

fn read(path: &str, low: bool, dir: u32, q: &Mutex<Queue>, wake: &Condvar) -> Block {
    let mut b = Block { dir, names: String::new(), entries: Vec::new() };
    let mut sub = Vec::new();
    let Ok(list) = fs::read_dir(format!("{path}\\")) else { return b };
    for e in list.flatten() {
        // Die Angaben stammen aus der Ordnerliste selbst, die Datei wird nicht geoeffnet.
        let (name, Ok(m)) = (e.file_name(), e.metadata()) else { continue };
        let Some(name) = name.to_str() else { continue };
        let key = lower(name);
        // Verknuepfte Ordner (Junctions) nicht betreten, sonst gaebe es Schleifen. OneDrive zaehlt nicht dazu.
        let link = m.file_type().is_symlink();
        let is_dir = m.file_attributes() & 0x10 != 0;
        if is_dir && skipped(&key) {
            continue;
        }
        let hidden = m.file_attributes() & 0x6 != 0;
        let minor = low || hidden || (is_dir && minor(&key));
        if is_dir && !link {
            sub.push((b.entries.len(), format!("{path}\\{name}"), minor));
        }
        b.names.push_str(name);
        b.entries.push(Entry {
            end: b.names.len() as u32,
            dir: NONE,
            days: days(m.last_write_time()),
            flags: if is_dir { DIR } else { 0 } | if minor { LOW } else { 0 },
        });
    }
    if !sub.is_empty() {
        let mut q = q.lock().unwrap();
        for (i, p, l) in sub {
            b.entries[i].dir = q.dirs;
            let id = q.dirs;
            q.todo.push((id, p, l));
            q.dirs += 1;
        }
        wake.notify_all();
    }
    b
}

/// Laeuft im Hilfsprozess. Liefert die Zahl der Eintraege.
pub fn build(roots: &[String], file: &Path, threads: usize) -> std::io::Result<usize> {
    let mut first = Queue::default();
    for r in roots {
        first.todo.push((first.dirs, r.clone(), false));
        first.dirs += 1;
    }
    let (queue, wake) = (Mutex::new(first), Condvar::new());
    let work = || {
        let mut out = Vec::new();
        let mut q = queue.lock().unwrap();
        loop {
            if let Some((id, path, low)) = q.todo.pop() {
                q.busy += 1;
                drop(q);
                out.push(read(&path, low, id, &queue, &wake));
                q = queue.lock().unwrap();
                q.busy -= 1;
                if q.busy == 0 && q.todo.is_empty() {
                    wake.notify_all();
                }
            } else if q.busy == 0 {
                return out;
            } else {
                q = wake.wait(q).unwrap();
            }
        }
    };
    let blocks: Vec<Block> = thread::scope(|s| {
        let all: Vec<_> = (0..threads.max(1)).map(|_| s.spawn(work)).collect();
        all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    let dirs = queue.into_inner().unwrap().dirs as usize;
    let n = roots.len() + blocks.iter().map(|b| b.entries.len()).sum::<usize>();

    // Ordnerverzeichnis: Elternordner und eigener Eintrag. Eltern haben immer die kleinere Nummer.
    let mut table = vec![[NONE; 2]; dirs];
    let (mut ends, mut parents) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut dates, mut flags) = (Vec::with_capacity(n * 2), Vec::with_capacity(n));
    let mut size = 0u32;
    for (i, r) in roots.iter().enumerate() {
        table[i][1] = i as u32;
        size += r.len() as u32;
        ends.push(size);
        parents.push(NONE);
        dates.extend(0u16.to_le_bytes());
        flags.push(DIR | LOW);
    }
    for b in &blocks {
        for e in &b.entries {
            if e.dir != NONE {
                table[e.dir as usize] = [b.dir, ends.len() as u32];
            }
            ends.push(size + e.end);
            parents.push(b.dir);
            dates.extend(e.days.to_le_bytes());
            flags.push(e.flags);
        }
        size += b.names.len() as u32;
    }
    let mut f = BufWriter::with_capacity(1 << 20, File::create(file)?);
    for v in [MAGIC, n as u32, dirs as u32, size] {
        f.write_all(&v.to_le_bytes())?;
    }
    for v in table.iter().flatten().chain(&ends).chain(&parents) {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(&dates)?;
    f.write_all(&flags)?;
    for low in [true, false] {
        for s in roots.iter().chain(blocks.iter().map(|b| &b.names)) {
            if low { f.write_all(lower(s).as_bytes())? } else { f.write_all(s.as_bytes())? }
        }
    }
    f.into_inner()?.sync_all()?;
    Ok(n)
}

/// Eingeblendete Indexdatei.
pub struct Index {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
    pub count: usize,
    dirs: usize,
    names: usize,
}

impl Drop for Index {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
        }
    }
}
// Die Datei wird nur gelesen und waehrenddessen nie veraendert.
unsafe impl Sync for Index {}
unsafe impl Send for Index {}

#[derive(Clone, Debug)]
pub struct Found {
    pub path: String,
    pub dir: bool,
}

enum Token {
    Part(String),
    /// "*.pdf"
    End(String),
}

pub struct Query(Vec<Token>);

impl Query {
    pub fn new(s: &str) -> Self {
        let part = |t: &str| match t.strip_prefix('*') {
            Some(e) => Token::End(e.replace('*', "")),
            None => Token::Part(t.replace('*', "").replace('/', "\\")),
        };
        let full = |t: &Token| !matches!(t, Token::Part(s) | Token::End(s) if s.is_empty());
        // Hoechstens acht Woerter, je ein Bit in der Trefferliste
        Self(lower(s).split_whitespace().map(part).filter(full).take(8).collect())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn all(&self) -> u8 {
        ((1u16 << self.0.len()) - 1) as u8
    }

    /// Welche Woerter kommen im Namen vor?
    fn mask(&self, name: &[u8]) -> u8 {
        let hit = |t: &Token| match t {
            Token::Part(p) => find(name, p.as_bytes()).is_some(),
            Token::End(e) => name.ends_with(e.as_bytes()),
        };
        self.0.iter().enumerate().fold(0, |m, (i, t)| m | (hit(t) as u8) << i)
    }

    fn score(&self, name: &[u8], days: u16, flags: u8, today: u16) -> i32 {
        let stem = name.iter().rposition(|c| *c == b'.').filter(|i| *i > 0).map_or(name, |i| &name[..i]);
        let one = |t: &Token| {
            let Token::Part(p) = t else { return 50 };
            let p = p.as_bytes();
            if name == p || stem == p {
                return 110;
            }
            match find(name, p) {
                Some(0) => 85,
                Some(i) if !name[i - 1].is_ascii_alphanumeric() && name[i - 1] < 128 => 70,
                Some(_) => 50,
                None => 25,
            }
        };
        let sum: i32 = self.0.iter().map(one).sum();
        let age = match today.saturating_sub(days) {
            0..=1 => 16,
            2..=7 => 12,
            8..=30 => 8,
            31..=365 => 3,
            _ => 0,
        };
        sum / self.0.len().max(1) as i32 + age + if flags & DIR != 0 { 4 } else { 0 }
            - if flags & LOW != 0 { 65 } else { 0 }
            - (name.len() as i32 / 4).min(15)
    }

    /// Bewertet einen einzelnen Pfad, der noch nicht im Index steht.
    pub fn path(&self, path: &str, dir: bool) -> Option<i32> {
        let p = lower(path);
        let (parent, name) = p.rsplit_once('\\')?;
        let own = self.mask(name.as_bytes());
        let flags = if dir { DIR } else { 0 } | if parent.split('\\').any(minor) { LOW } else { 0 };
        let t = today();
        (own != 0 && own | self.mask(parent.as_bytes()) == self.all()).then(|| self.score(name.as_bytes(), t, flags, t))
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    let first = *n.first()?;
    let last = h.len().checked_sub(n.len())?;
    (0..=last).find(|&i| h[i] == first && h[i..i + n.len()] == *n)
}

impl Index {
    pub fn open(file: &Path) -> Option<Self> {
        let f = File::open(file).ok()?;
        let len = f.metadata().ok()?.len() as usize;
        if len < 16 {
            return None;
        }
        let view = unsafe {
            let map = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READONLY, 0, 0, None).ok()?;
            let v = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
            let _ = CloseHandle(map);
            v
        };
        if view.Value.is_null() {
            return None;
        }
        let mut s = Self { view, len, count: 0, dirs: 0, names: 0 };
        let head: Vec<usize> = (0..4).map(|i| s.u32(i) as usize).collect();
        (s.count, s.dirs, s.names) = (head[1], head[2], head[3]);
        let want = 16 + s.dirs * 8 + s.count * 11 + s.names * 2;
        (head[0] == MAGIC as usize && want == len).then_some(s)
    }

    fn data(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.view.Value as *const u8, self.len) }
    }
    fn u32(&self, i: usize) -> u32 {
        self.data().get(i * 4..i * 4 + 4).map_or(NONE, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn dir(&self, d: usize) -> (u32, u32) {
        (self.u32(4 + d * 2), self.u32(5 + d * 2))
    }
    fn range(&self, i: usize) -> std::ops::Range<usize> {
        let at = 4 + self.dirs * 2;
        let from = if i == 0 { 0 } else { self.u32(at + i - 1) as usize };
        from..self.u32(at + i) as usize
    }
    fn parent(&self, i: usize) -> u32 {
        self.u32(4 + self.dirs * 2 + self.count + i)
    }
    fn tail(&self) -> usize {
        16 + self.dirs * 8 + self.count * 8
    }
    fn days(&self, i: usize) -> u16 {
        let at = self.tail() + i * 2;
        self.data().get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn flags(&self, i: usize) -> u8 {
        self.data().get(self.tail() + self.count * 2 + i).copied().unwrap_or(0)
    }
    fn blob(&self, original: bool) -> &[u8] {
        let at = self.tail() + self.count * 3 + if original { self.names } else { 0 };
        self.data().get(at..at + self.names).unwrap_or(&[])
    }

    fn path(&self, i: usize) -> String {
        let names = self.blob(true);
        let name = |i: usize| String::from_utf8_lossy(names.get(self.range(i)).unwrap_or(&[]));
        let mut parts = vec![name(i)];
        let mut d = self.parent(i);
        // Die Grenze schuetzt vor Schleifen in einer beschaedigten Datei.
        while d != NONE && parts.len() < 512 {
            let (up, entry) = self.dir(d as usize);
            parts.push(name(entry as usize));
            d = up;
        }
        parts.reverse();
        parts.join("\\")
    }

    /// Die besten Kandidaten, beste zuerst. Ob es sie noch gibt, prueft der Aufrufer.
    pub fn search(&self, q: &Query, threads: usize) -> Vec<(i32, Found)> {
        let (names, all, today) = (self.blob(false), q.all(), today());
        // Pro Ordner: welche Woerter stehen schon irgendwo im Pfad?
        let mut dirs = vec![0u8; self.dirs];
        if q.0.len() > 1 {
            for d in 0..self.dirs {
                let (up, entry) = self.dir(d);
                let own = q.mask(names.get(self.range(entry as usize)).unwrap_or(&[]));
                dirs[d] = own | dirs.get(up as usize).copied().unwrap_or(0);
            }
        }
        let part = |from: usize, to: usize| {
            let mut best = BinaryHeap::with_capacity(KEEP + 1);
            for i in from..to {
                let Some(name) = names.get(self.range(i)) else { continue };
                let own = q.mask(name);
                if own == 0 || own | dirs.get(self.parent(i) as usize).copied().unwrap_or(0) != all {
                    continue;
                }
                let s = q.score(name, self.days(i), self.flags(i), today);
                if best.len() < KEEP {
                    best.push(Reverse((s, i)));
                } else if best.peek().is_some_and(|Reverse(w)| s > w.0) {
                    best.pop();
                    best.push(Reverse((s, i)));
                }
            }
            best.into_vec()
        };
        let size = self.count.div_ceil(threads.max(1)).max(1);
        let mut best: Vec<_> = thread::scope(|s| {
            let jobs: Vec<_> = (0..self.count)
                .step_by(size)
                .map(|from| {
                    let part = &part;
                    s.spawn(move || part(from, (from + size).min(self.count)))
                })
                .collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).map(|r| r.0).collect()
        });
        best.sort_unstable_by_key(|(s, i)| (Reverse(*s), *i));
        best.truncate(KEEP);
        best.into_iter().map(|(s, i)| (s, Found { path: self.path(i), dir: self.flags(i) & DIR != 0 })).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(i: &Index, q: &str) -> Vec<String> {
        let v = i.search(&Query::new(q), 3);
        v.into_iter().map(|f| f.1.path.rsplit('\\').next().unwrap().to_string()).collect()
    }
    #[test]
    fn build_and_search() {
        let root = std::env::temp_dir().join(format!("husch-index-{}", std::process::id()));
        let dir = root.join("Projekte").join("Übung");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        for f in ["Rechnung 2026.pdf", "meine-rechnung.txt", "abrechnung.pdf"] {
            fs::write(dir.join(f), "").unwrap();
        }
        fs::write(root.join("node_modules").join("rechnung.js"), "").unwrap();
        let file = root.join("test.idx");
        let base = root.to_str().unwrap().to_string();
        // Projekte, node_modules, Übung, vier Dateien, dazu die Wurzel
        assert_eq!(build(&[base.clone()], &file, 4).unwrap(), 8);
        let i = Index::open(&file).unwrap();
        let v = names(&i, "RECHNUNG");
        assert_eq!(v[..3], ["Rechnung 2026.pdf", "meine-rechnung.txt", "abrechnung.pdf"]);
        assert_eq!(v[3], "rechnung.js");
        assert_eq!(names(&i, "rechnung *.pdf"), ["Rechnung 2026.pdf", "abrechnung.pdf"]);
        assert_eq!(names(&i, "übung meine"), ["meine-rechnung.txt"]);
        assert_eq!(names(&i, "projekte"), ["Projekte"]);
        assert!(names(&i, "gibtsnicht").is_empty() && names(&i, "projekte gibtsnicht").is_empty());
        let p = &i.search(&Query::new("meine"), 1)[0].1.path;
        assert!(Path::new(p).exists() && p.starts_with(&base));
        assert!(Query::new("übung meine").path("C:\\Übung\\Meine.txt", false).is_some());
        drop(i);
        // Beschaedigte Dateien werden abgelehnt.
        let data = fs::read(&file).unwrap();
        fs::write(&file, &data[..data.len() - 1]).unwrap();
        assert!(Index::open(&file).is_none());
        // Kaputte Nummern duerfen nicht abstuerzen.
        let mut bad = data.clone();
        bad[16..200].fill(0x55);
        fs::write(&file, &bad).unwrap();
        names(&Index::open(&file).unwrap(), "e");
        fs::remove_dir_all(&root).unwrap();
    }
    /// Messung am echten Rechner: cargo test --release -- --ignored --nocapture speed
    #[test]
    #[ignore]
    fn speed() {
        use std::time::Instant;
        let file = std::env::temp_dir().join("husch-speed.idx");
        for t in [4, 8, 12] {
            let s = Instant::now();
            let n = build(&drives(), &file, t).unwrap();
            println!("{t} Threads: {n} Eintraege in {:.1} s", s.elapsed().as_secs_f32());
        }
        println!("{} MB", fs::metadata(&file).unwrap().len() >> 20);
        let i = Index::open(&file).unwrap();
        for q in ["e", "re", "husch", "husch rs", "*.pdf", "gibtsnicht", "cargo toml husch"] {
            for t in [1, 4, 8] {
                let s = Instant::now();
                let n = i.search(&Query::new(q), t).len();
                print!("{q}: {n} in {:.1} ms ({t}T)  ", s.elapsed().as_secs_f32() * 1000.0);
            }
            println!();
        }
        drop(i);
        fs::remove_file(&file).unwrap();
    }
}
