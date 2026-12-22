//! Dateisuche: haelt den Index aktuell und beantwortet Anfragen in einem eigenen Thread,
//! damit Tippen und Animationen nie warten.
use crate::{
    apps::{Event, Out, index_helper},
    index::{self, Found, Index, Query},
    store,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::windows::{fs::MetadataExt, io::AsRawHandle, io::FromRawHandle},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::HANDLE, Storage::FileSystem::*},
    core::HSTRING,
};

const FILE: &str = "files.idx";
const NEW: &str = "files.new";
/// So viele Treffer zeigt die Liste.
const SHOW: usize = 50;
/// Wird es mehr, lohnt sich ein neuer Index.
const MAX_FRESH: usize = 20_000;
const MAX_AGE: Duration = Duration::from_secs(24 * 3600);

/// Was seit dem letzten Index dazugekommen ist. Geloeschtes faellt beim Pruefen der Treffer weg.
#[derive(Default)]
struct Fresh {
    paths: Mutex<HashMap<String, (Instant, bool)>>,
    /// Es ging etwas verloren, ein neuer Index ist noetig.
    stale: AtomicBool,
}

impl Fresh {
    fn add(&self, path: String, dir: bool) {
        let mut p = self.paths.lock().unwrap();
        if p.len() >= MAX_FRESH {
            self.stale.store(true, Ordering::Relaxed);
        } else {
            p.insert(path, (Instant::now(), dir));
        }
    }
    fn remove(&self, path: &str) {
        self.paths.lock().unwrap().remove(path);
    }
    /// Verschobene Ordner bringen ihren Inhalt mit, Windows meldet aber nur den Ordner selbst.
    fn add_tree(&self, path: String) {
        let mut todo = vec![path];
        while let Some(p) = todo.pop() {
            if self.stale.load(Ordering::Relaxed) {
                return;
            }
            for e in fs::read_dir(&p).into_iter().flatten().flatten() {
                let Ok(t) = e.file_type() else { continue };
                let Some(name) = e.file_name().to_str().map(|n| format!("{p}\\{n}")) else { continue };
                if t.is_dir() {
                    todo.push(name.clone());
                }
                self.add(name, t.is_dir());
            }
        }
    }
}

/// Meldet neue und umbenannte Dateien eines Laufwerks. Der Thread schlaeft, bis etwas passiert.
fn watch(drive: String, fresh: Arc<Fresh>) {
    let h = unsafe {
        CreateFileW(
            &HSTRING::from(format!("{drive}\\")),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    };
    let Ok(h) = h else { return };
    // Schliesst das Handle am Ende von selbst.
    let h = unsafe { fs::File::from_raw_handle(h.0) };
    // u32, weil Windows eine auf 4 Byte ausgerichtete Adresse verlangt
    let mut buf = vec![0u32; 16 * 1024];
    loop {
        let mut got = 0;
        let r = unsafe {
            ReadDirectoryChangesW(
                HANDLE(h.as_raw_handle()),
                buf.as_mut_ptr() as _,
                (buf.len() * 4) as u32,
                true,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME,
                Some(&mut got),
                None,
                None,
            )
        };
        if r.is_err() {
            return;
        }
        if got == 0 {
            // Zu viel auf einmal, Windows hat Meldungen verworfen.
            fresh.stale.store(true, Ordering::Relaxed);
            continue;
        }
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, (got as usize).min(buf.len() * 4)) };
        for (action, name) in changes(bytes) {
            let path = format!("{drive}\\{name}");
            // 1 = neu, 5 = neuer Name; 2 = geloescht, 4 = alter Name
            if matches!(action, 2 | 4) {
                fresh.remove(&path);
            } else if matches!(action, 1 | 5)
                && !index::lower(&name).split('\\').any(index::skipped)
                && let Ok(m) = fs::symlink_metadata(&path)
            {
                let dir = m.file_attributes() & 0x10 != 0;
                fresh.add(path.clone(), dir);
                if dir && !m.file_type().is_symlink() {
                    fresh.add_tree(path);
                }
            }
        }
    }
}

/// Zerlegt FILE_NOTIFY_INFORMATION: naechster Versatz, Aktion, Laenge, Name in UTF-16.
fn changes(b: &[u8]) -> Vec<(u32, String)> {
    let int = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let (mut v, mut at) = (Vec::new(), 0usize);
    while let (Some(next), Some(action), Some(len)) = (int(at), int(at + 4), int(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len as usize) else { break };
        let wide: Vec<u16> = name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        v.push((action, String::from_utf16_lossy(&wide)));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    v
}

/// Index und Neues zusammen, geprueft und sortiert.
fn find(index: Option<&Index>, fresh: &Fresh, text: &str) -> Vec<Found> {
    let q = Query::new(text);
    if q.is_empty() {
        return Vec::new();
    }
    let threads = thread::available_parallelism().map_or(2, |n| n.get()).min(6);
    let mut all = index.map(|i| i.search(&q, threads)).unwrap_or_default();
    {
        let p = fresh.paths.lock().unwrap();
        all.extend(p.iter().filter_map(|(p, (_, dir))| Some((q.path(p, *dir)?, Found { path: p.clone(), dir: *dir }))));
    }
    // Bei gleicher Guete immer dieselbe Reihenfolge, auch nach einem neuen Index
    all.sort_by(|a, b| (b.0, a.1.path.len(), &a.1.path).cmp(&(a.0, b.1.path.len(), &b.1.path)));
    let mut seen = HashSet::new();
    all.into_iter()
        .map(|a| a.1)
        .filter(|f| seen.insert(f.path.clone()) && fs::symlink_metadata(&f.path).is_ok())
        .take(SHOW)
        .collect()
}

enum Ask {
    Find(u64, String),
    /// Neuen Index uebernehmen
    Swap,
}

pub struct Files {
    out: Out,
    fresh: Arc<Fresh>,
    ask: Option<Sender<Ask>>,
    building: Option<Instant>,
    built: Option<Instant>,
    /// Wann der vorhandene Index entstand, Unixzeit
    pub stamp: Option<i64>,
    /// Jemand hat den Neuaufbau selbst ausgeloest und wartet auf eine Meldung.
    pub asked: bool,
    /// Nummer der letzten Anfrage und des letzten Ergebnisses
    want: u64,
    pub shown: u64,
}

impl Files {
    pub fn new(out: Out) -> Self {
        let fresh = Arc::new(Fresh::default());
        for d in index::drives() {
            let f = fresh.clone();
            let _ = thread::Builder::new().stack_size(256 * 1024).spawn(move || watch(d, f));
        }
        let made = store::path(FILE).and_then(|p| fs::metadata(p).ok()?.modified().ok());
        let stamp = made.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
        Self { out, fresh, ask: None, building: None, built: None, stamp, asked: false, want: 0, shown: 0 }
    }

    pub fn ready(&self) -> bool {
        store::exists(FILE)
    }

    /// Baut den Index neu, wenn er fehlt, aelter als ein Tag oder unvollstaendig ist.
    pub fn refresh(&mut self) {
        let missing = !self.ready();
        let old = self.built.is_none_or(|t| t.elapsed() > MAX_AGE) || self.fresh.stale.load(Ordering::Relaxed);
        if missing || old {
            // Beim ersten Mal wartet jemand darauf, sonst laeuft es mit niedrigster Prioritaet.
            self.start(missing);
        }
    }

    pub fn building(&self) -> bool {
        self.building.is_some()
    }

    /// Baut den Index sofort neu. Laeuft das schon, bleibt es dabei.
    pub fn rebuild(&mut self) {
        self.asked = true;
        self.start(true);
    }

    fn start(&mut self, fast: bool) {
        if self.building() {
            return;
        }
        let Some(file) = store::path(NEW) else { return };
        self.building = Some(Instant::now());
        self.fresh.stale.store(false, Ordering::Relaxed);
        let out = self.out.clone();
        thread::spawn(move || {
            let ok = index_helper(&file, fast);
            out.send(Event::Indexed(ok));
        });
    }

    pub fn finished(&mut self, ok: bool) {
        let Some(start) = self.building.take() else { return };
        if !ok {
            return;
        }
        self.built = Some(Instant::now());
        self.stamp = Some(crate::schedule::now());
        self.fresh.paths.lock().unwrap().retain(|_, v| v.0 >= start);
        match &self.ask {
            Some(a) => {
                let _ = a.send(Ask::Swap);
            }
            None => swap(),
        }
    }

    /// Dateisuche geoeffnet: Index einblenden und auf Anfragen warten.
    pub fn open(&mut self) {
        let (tx, rx) = channel();
        let (out, fresh) = (self.out.clone(), self.fresh.clone());
        thread::spawn(move || {
            let load = || store::path(FILE).and_then(|p| Index::open(&p));
            let mut index = load();
            while let Ok(mut a) = rx.recv() {
                let mut find_next = None;
                // Schnelles Tippen: nur die neueste Anfrage zaehlt.
                loop {
                    match a {
                        Ask::Find(n, t) => find_next = Some((n, t)),
                        Ask::Swap => {
                            // Eine eingeblendete Datei laesst sich nicht ersetzen.
                            drop(index.take());
                            swap();
                            index = load();
                        }
                    }
                    match rx.try_recv() {
                        Ok(b) => a = b,
                        Err(_) => break,
                    }
                }
                if let Some((n, t)) = find_next {
                    let hits = find(index.as_ref(), &fresh, &t);
                    out.send(Event::Files(n, index.as_ref().map_or(0, |i| i.count), hits));
                }
            }
        });
        self.ask = Some(tx);
    }

    /// Beendet den Such-Thread, der Index verschwindet damit wieder aus dem Speicher.
    pub fn close(&mut self) {
        self.ask = None;
    }

    pub fn find(&mut self, text: &str) {
        self.want += 1;
        if let Some(a) = &self.ask {
            let _ = a.send(Ask::Find(self.want, text.into()));
        }
    }

    /// Gehoert das Gezeigte noch nicht zum aktuellen Text?
    pub fn pending(&self) -> bool {
        self.shown != self.want
    }
}

fn swap() {
    if let (Some(new), Some(file)) = (store::path(NEW), store::path(FILE)) {
        let _ = fs::rename(new, file);
    }
}

/// Im Hilfsprozess
pub fn build(file: &str, fast: bool) -> bool {
    use windows::Win32::System::Threading::*;
    let cores = thread::available_parallelism().map_or(4, |n| n.get());
    let threads = if fast {
        cores.clamp(2, 8)
    } else {
        unsafe {
            let _ = SetPriorityClass(GetCurrentProcess(), PROCESS_MODE_BACKGROUND_BEGIN);
        }
        2
    };
    index::build(&index::drives(), Path::new(file), threads).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_changes() {
        let mut b = Vec::new();
        for (i, (a, n)) in [(1u32, "neü.txt"), (4, "x")].iter().enumerate() {
            let w: Vec<u8> = n.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let size = (12 + w.len()).next_multiple_of(4);
            for v in [if i == 0 { size as u32 } else { 0 }, *a, w.len() as u32] {
                b.extend(v.to_le_bytes());
            }
            b.extend(&w);
            b.resize(b.len().next_multiple_of(4), 0);
        }
        assert_eq!(changes(&b), [(1, "neü.txt".to_string()), (4, "x".to_string())]);
        assert!(changes(&b[..10]).is_empty() && changes(&[]).is_empty());
    }
    #[test]
    fn deleted_files_disappear() {
        let f = Fresh::default();
        let p = std::env::temp_dir().join(format!("husch-frisch-{}.txt", std::process::id()));
        fs::write(&p, "").unwrap();
        let s = p.to_str().unwrap().to_string();
        f.add(s.clone(), false);
        assert_eq!(find(None, &f, "husch-frisch")[0].path, s);
        fs::remove_file(&p).unwrap();
        assert!(find(None, &f, "husch-frisch").is_empty());
    }
}
