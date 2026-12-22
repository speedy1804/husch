//! Bettet Icon und Manifest in die Exe ein. Dafuer reicht `rc.exe` aus dem
//! Windows SDK, das zum Bauen ohnehin noetig ist, also keine Zusatz-Crate.
use std::{env, fs, path::PathBuf, process::Command};

fn find_rc() -> Option<PathBuf> {
    let base = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
    let mut found: Vec<PathBuf> = fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=build.rs");
    let rc = find_rc().expect("rc.exe nicht gefunden: Windows SDK installieren");
    // Versionsnummer aus Cargo.toml, damit sie nur an einer Stelle steht.
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let head = format!("#define VER {},0\n#define VERS \"{v}\"\n", v.replace('.', ","));
    fs::write(dir.join("version.h"), head).unwrap();
    // Der fertige Helfer steckt in husch.exe, damit das Setup eine einzige Datei ist.
    // tools/build.ps1 baut ihn vorher; ohne ihn bleibt der Platz leer.
    println!("cargo:rerun-if-env-changed=HUSCH_HELPER");
    let helper = env::var("HUSCH_HELPER").ok().filter(|p| !p.is_empty());
    if let Some(p) = &helper {
        println!("cargo:rerun-if-changed={p}");
    }
    fs::write(dir.join("helper.bin"), helper.map(|p| fs::read(p).unwrap()).unwrap_or_default()).unwrap();
    // Der Helfer fuer Admin-Fenster braucht ein eigenes Manifest.
    for (bin, name) in [("husch", "husch"), ("husch-fenster", "fenster")] {
        let out = dir.join(format!("{name}.res"));
        let status = Command::new(&rc)
            .current_dir("assets")
            .args(["/nologo", "/i"])
            .arg(&dir)
            .arg("/fo")
            .arg(&out)
            .arg(format!("{name}.rc"))
            .status()
            .expect("rc.exe konnte nicht gestartet werden");
        assert!(status.success(), "rc.exe meldet einen Fehler");
        println!("cargo:rustc-link-arg-bin={bin}={}", out.display());
    }
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    // Gleicher Quelltext ergibt die gleiche Datei, ohne Zeitstempel.
    println!("cargo:rustc-link-arg-bins=/Brepro");
    // Auch fest verknuepfte DLLs nur aus System32 laden (Schutz vor untergeschobenen DLLs).
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
