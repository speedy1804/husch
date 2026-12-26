//! Bilder aus dem Zwischenablage-Verlauf. Jedes liegt verschluesselt in einer eigenen Datei, benannt nach
//! seinem Inhalt. Alles hier laeuft im Hilfsprozess, das Hauptprogramm bekommt nur fertige kleine Ansichten.
use crate::{apps::Pixels, clips, store};
use std::{fs, path::PathBuf, thread::sleep, time::Duration};
use windows::{
    Win32::{
        Graphics::{Gdi::*, Imaging::*},
        System::Com::*,
        UI::Shell::SHCreateMemStream,
    },
    core::*,
};

pub const DIR: &str = "clips";
/// Groessere Bilder werden nicht gemerkt (Bytes als PNG, Bildpunkte).
const BYTES: usize = 20_000_000;
const POINTS: u64 = 50_000_000;

/// Heissen so unsere eigenen Dateien? Nur solche werden je gelesen oder geloescht.
pub fn is_name(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn dir() -> Option<PathBuf> {
    // Tests fassen den echten Verlauf nicht an.
    if cfg!(test) { Some(std::env::temp_dir().join("husch-test-clips")) } else { store::path(DIR) }
}

fn file(name: &str) -> Option<PathBuf> {
    is_name(name).then(dir)?.map(|d| d.join(format!("{name}.dat")))
}

/// Namen aller gespeicherten Bilder
pub fn stored() -> Vec<String> {
    let Some(d) = dir().and_then(|d| fs::read_dir(d).ok()) else { return Vec::new() };
    let name = |e: fs::DirEntry| e.path().file_stem().map(|s| s.to_string_lossy().into_owned());
    d.flatten().filter_map(name).filter(|n| is_name(n)).collect()
}

pub fn remove(name: &str) {
    if let Some(p) = file(name) {
        let _ = fs::remove_file(p.with_extension("tmp"));
        let _ = fs::remove_file(p);
    }
}

/// Was in der Zwischenablage liegt: ein fertiges PNG oder rohe Bildpunkte
enum Raw {
    Png(Vec<u8>),
    Points(IWICBitmapSource),
}

/// Speichert das Bild aus der Zwischenablage. Ergebnis: Name, Breite, Hoehe, Bytes
pub fn capture() -> Option<String> {
    if cfg!(feature = "dry") {
        return keep(Raw::Png(fs::read(store::path("kopie.png")?).ok()?));
    }
    for _ in 0..20 {
        let grab = |png: Option<Vec<u8>>, bmp: HBITMAP| {
            if let Some(p) = png.and_then(trim).filter(|p| p.len() <= BYTES && decode(p).is_ok()) {
                return Some(Raw::Png(p));
            }
            let b = unsafe { factory().ok()?.CreateBitmapFromHBITMAP(bmp, HPALETTE::default(), WICBitmapIgnoreAlpha).ok()? };
            Some(Raw::Points(b.cast().ok()?))
        };
        if let Some(found) = clips::image(grab) {
            return found.flatten().and_then(keep);
        }
        sleep(Duration::from_millis(30));
    }
    None
}

fn keep(raw: Raw) -> Option<String> {
    let (png, (w, h)) = match raw {
        Raw::Png(p) => {
            let size = size(&decode(&p).ok()?);
            (p, size)
        }
        Raw::Points(b) => {
            let s = size(&b);
            if s.0 as u64 * s.1 as u64 > POINTS {
                return None;
            }
            (encode(&b).ok()?, s)
        }
    };
    if w == 0 || h == 0 || w as u64 * h as u64 > POINTS || png.len() > BYTES {
        return None;
    }
    // FNV-1a: gleiches Bild, gleicher Name
    let hash = png.iter().fold(0xcbf29ce484222325u64, |x, b| (x ^ *b as u64).wrapping_mul(0x100000001b3));
    let name = format!("{hash:016x}");
    let to = file(&name)?;
    if !to.exists() {
        fs::create_dir_all(to.parent()?).ok()?;
        let tmp = to.with_extension("tmp");
        fs::write(&tmp, clips::crypt(&png, true)?).and_then(|_| fs::rename(&tmp, &to)).ok()?;
    }
    Some(format!("{name} {w} {h} {}", png.len()))
}

pub fn load(name: &str) -> Option<Vec<u8>> {
    clips::crypt(&fs::read(file(name)?).ok()?, false)
}

/// Bilddatei, die Husch in der Vorschau zeigt
pub fn is_picture(path: &str) -> bool {
    let ext = path.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
    ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "ico"].contains(&ext.as_str())
}

/// Kopierte Bilddatei. Was nur in der Cloud liegt, bleibt dort: Lesen wuerde es herunterladen.
fn read_file(path: &str) -> Option<Vec<u8>> {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_OFFLINE, _RECALL_ON_OPEN, _RECALL_ON_DATA_ACCESS
    const AWAY: u32 = 0x1000 | 0x40000 | 0x400000;
    if !is_picture(path) || !clips::local(path) {
        return None;
    }
    let m = fs::metadata(path).ok()?;
    if !m.is_file() || m.len() > 50_000_000 || m.file_attributes() & AWAY != 0 {
        return None;
    }
    fs::read(path).ok()
}

/// Windows rundet Speicherbloecke auf. Das PNG endet mit seinem Block IEND, der Rest gehoert nicht dazu.
fn trim(mut b: Vec<u8>) -> Option<Vec<u8>> {
    if !b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut at = 8usize;
    loop {
        let head = b.get(at..at + 8)?;
        let len = u32::from_be_bytes(head[..4].try_into().ok()?) as usize;
        let end = &head[4..] == b"IEND";
        at = at.checked_add(len)?.checked_add(12)?;
        if at > b.len() {
            return None;
        }
        if end {
            b.truncate(at);
            return Some(b);
        }
    }
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn decode(png: &[u8]) -> Result<IWICBitmapSource> {
    unsafe {
        let s = SHCreateMemStream(Some(png)).ok_or_else(Error::empty)?;
        factory()?.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?.cast()
    }
}

fn size(b: &IWICBitmapSource) -> (u32, u32) {
    let (mut w, mut h) = (0, 0);
    let ok = unsafe { b.GetSize(&mut w, &mut h) };
    if ok.is_ok() { (w, h) } else { (0, 0) }
}

fn convert(b: &IWICBitmapSource, to: &GUID) -> Result<IWICBitmapSource> {
    unsafe {
        let c = factory()?.CreateFormatConverter()?;
        c.Initialize(b, to, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        c.cast()
    }
}

fn encode(b: &IWICBitmapSource) -> Result<Vec<u8>> {
    unsafe {
        let (w, h) = size(b);
        let s = SHCreateMemStream(None).ok_or_else(Error::empty)?;
        let e = factory()?.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut f = None;
        e.CreateNewFrame(&mut f, std::ptr::null_mut())?;
        let f = f.ok_or_else(Error::empty)?;
        f.Initialize(None)?;
        f.SetSize(w, h)?;
        let mut kind = GUID_WICPixelFormat24bppBGR;
        f.SetPixelFormat(&mut kind)?;
        f.WriteSource(&convert(b, &kind)?, std::ptr::null())?;
        f.Commit()?;
        e.Commit()?;
        let mut len = 0;
        s.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut v = vec![0u8; len as usize];
        let mut got = 0;
        s.Read(v.as_mut_ptr() as _, v.len() as u32, Some(&mut got)).ok()?;
        v.truncate(got as usize);
        Ok(v)
    }
}

/// Bildpunkte als BGRA mit vormultipliziertem Alpha
fn points(b: &IWICBitmapSource) -> Result<Vec<u8>> {
    let (w, h) = size(b);
    let mut v = vec![0u8; w as usize * h as usize * 4];
    unsafe { convert(b, &GUID_WICPixelFormat32bppPBGRA)?.CopyPixels(std::ptr::null(), w * 4, &mut v)? };
    Ok(v)
}

/// Verkleinerte Ansicht, die in `w` mal `h` passt; kleine Bilder bleiben wie sie sind.
pub fn view(name: &str, w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    let b = decode(&if is_name(name) { load(name)? } else { read_file(name)? }).ok()?;
    let (bw, bh) = size(&b);
    if bw == 0 || bh == 0 || bw as u64 * bh as u64 > POINTS {
        return None;
    }
    let k = (w as f64 / bw as f64).min(h as f64 / bh as f64).min(1.0);
    let fit = |v: u32| ((v as f64 * k).round() as u32).max(1);
    let (w, h) = (fit(bw), fit(bh));
    unsafe {
        let s = factory().ok()?.CreateBitmapScaler().ok()?;
        s.Initialize(&convert(&b, &GUID_WICPixelFormat32bppPBGRA).ok()?, w, h, WICBitmapInterpolationModeFant).ok()?;
        Some((w, h, points(&s.cast().ok()?).ok()?))
    }
}

/// Quadratisches Vorschaubild fuer die Liste
pub fn thumb(name: &str, size: u32) -> Option<Pixels> {
    let (w, h, px) = view(name, size, size)?;
    let mut data = vec![0u8; (size * size * 4) as usize];
    let (x, y) = ((size - w) / 2, (size - h) / 2);
    for (n, row) in px.chunks_exact(w as usize * 4).enumerate() {
        let at = ((y as usize + n) * size as usize + x as usize) * 4;
        data[at..at + row.len()].copy_from_slice(row);
    }
    debug_assert_eq!(px.len(), (w * h * 4) as usize);
    Some(Pixels { size, data })
}

/// Das Bild als CF_DIB fuer Programme, die kein PNG kennen. Durchsichtiges wird weiss.
pub fn dib(png: &[u8]) -> Option<Vec<u8>> {
    let b = decode(png).ok()?;
    let (w, h) = size(&b);
    let px = points(&b).ok()?;
    let head = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w as i32,
        biHeight: h as i32,
        biPlanes: 1,
        biBitCount: 32,
        biSizeImage: px.len() as u32,
        ..Default::default()
    };
    let raw = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<BITMAPINFOHEADER>()) };
    let mut v = Vec::with_capacity(raw.len() + px.len());
    v.extend(raw);
    // Dieses Format beginnt mit der untersten Zeile.
    for row in px.chunks_exact(w as usize * 4).rev() {
        for p in row.as_chunks::<4>().0 {
            let white = 255 - p[3];
            v.extend([p[0].saturating_add(white), p[1].saturating_add(white), p[2].saturating_add(white), 255]);
        }
    }
    Some(v)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// Testbild mit Farbverlauf
    pub fn sample(w: u32, h: u32) -> Vec<u8> {
        let px: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| [x as u8, y as u8, 200, 255])).collect();
        unsafe {
            let b = factory().unwrap().CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &px).unwrap();
            encode(&b.cast().unwrap()).unwrap()
        }
    }
    #[test]
    fn store_and_view() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let png = sample(300, 100);
        let mut padded = png.clone();
        padded.extend([0; 7]);
        assert_eq!(trim(padded).as_ref(), Some(&png));
        assert!(trim(png[..png.len() - 5].to_vec()).is_none() && trim(b"GIF".to_vec()).is_none());
        let info = keep(Raw::Png(png.clone())).unwrap();
        let name = &info[..16];
        assert_eq!(info, format!("{name} 300 100 {}", png.len()));
        assert!(!fs::read(file(name).unwrap()).unwrap().windows(4).any(|w| w == b"IHDR"));
        assert_eq!(load(name), Some(png.clone()));
        let (w, h, px) = view(name, 60, 60).unwrap();
        assert_eq!((w, h, px.len()), (60, 20, 60 * 20 * 4));
        assert_eq!(view(name, 900, 900).map(|v| (v.0, v.1)), Some((300, 100)));
        let t = thumb(name, 30).unwrap();
        assert!(t.data[..30 * 4].iter().all(|b| *b == 0) && t.data[15 * 30 * 4 + 3] == 255);
        // Unterste Zeile zuerst: x = 0, y = 99
        assert_eq!(&dib(&png).unwrap()[40..44], [0, 99, 200, 255]);
        remove(name);
        assert!(load(name).is_none() && load("..\\..\\x").is_none());
        let own = std::env::temp_dir().join("husch-test-bild.PNG");
        fs::write(&own, &png).unwrap();
        assert_eq!(view(own.to_str().unwrap(), 30, 30).map(|v| (v.0, v.1)), Some((30, 10)));
        fs::remove_file(&own).unwrap();
        assert!(view(own.to_str().unwrap(), 30, 30).is_none() && view(r"\\server\x\y.png", 9, 9).is_none());
        assert!(!is_picture(r"C:\a.png\b.txt"));
    }
}
