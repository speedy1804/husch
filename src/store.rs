//! Dateien unter %APPDATA%\Husch. Nur hier liegen persoenliche Daten.
use std::{fs, path::PathBuf};

pub fn path(name: &str) -> Option<PathBuf> {
    // Tests bekommen einen eigenen Ordner.
    let base = if cfg!(test) { std::env::temp_dir().join("husch-test") } else { std::env::var_os("APPDATA")?.into() };
    let dir = base.join("Husch");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(name))
}

pub fn exists(name: &str) -> bool {
    path(name).is_some_and(|p| p.exists())
}

pub fn load(name: &str) -> String {
    path(name).and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default()
}

/// Erst daneben schreiben, dann austauschen: bei Stromausfall bleibt die alte Datei heil.
pub fn save(name: &str, text: &str) -> bool {
    save_bytes(name, text.as_bytes())
}

pub fn save_bytes(name: &str, data: &[u8]) -> bool {
    let Some(p) = path(name) else { return false };
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, &p)).is_ok()
}
