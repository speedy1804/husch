//! Kleines einzeiliges Eingabefeld: Text, Cursor, Markierung, Zwischenablage.
use windows::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
};

#[derive(Default)]
pub struct Edit {
    pub text: Vec<u16>,
    pub caret: usize,
    pub anchor: usize,
    /// Laengerer Text, Zeilenumbrueche stehen als sichtbares Zeichen darin
    pub lines: bool,
}

const MAX: usize = 256;
const MAX_LINES: usize = 1000;

impl Edit {
    fn max(&self) -> usize {
        if self.lines { MAX_LINES } else { MAX }
    }
    pub fn string(&self) -> String {
        String::from_utf16_lossy(&self.text)
    }
    pub fn set(&mut self, s: &str) {
        self.text = s.encode_utf16().take(self.max()).collect();
        self.caret = self.text.len();
        self.anchor = self.caret;
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn insert(&mut self, s: &[u16]) {
        let (a, b) = self.selection();
        let room = self.max().saturating_sub(self.text.len() - (b - a));
        let new: Vec<u16> = s.iter().copied().filter(|c| *c >= 32 && *c != 127).take(room).collect();
        self.caret = a + new.len();
        self.anchor = self.caret;
        self.text.splice(a..b, new);
    }
    fn step(&self, back: bool, word: bool) -> usize {
        let t = &self.text;
        let space = |i: usize| t[i] == 32;
        let mut i = self.caret;
        if back {
            if word {
                while i > 0 && space(i - 1) { i -= 1 }
                while i > 0 && !space(i - 1) { i -= 1 }
            } else if i > 0 {
                i -= 1;
                // Emoji bestehen aus zwei Einheiten und duerfen nicht zerteilt werden.
                if i > 0 && (0xDC00..0xE000).contains(&t[i]) { i -= 1 }
            }
        } else if word {
            while i < t.len() && !space(i) { i += 1 }
            while i < t.len() && space(i) { i += 1 }
        } else if i < t.len() {
            i += 1;
            if i < t.len() && (0xDC00..0xE000).contains(&t[i]) { i += 1 }
        }
        i
    }
    pub fn go(&mut self, to: usize, extend: bool) {
        self.caret = to.min(self.text.len());
        if !extend {
            self.anchor = self.caret;
        }
    }
    pub fn arrow(&mut self, back: bool, word: bool, extend: bool) {
        let (a, b) = self.selection();
        let to = if a != b && !extend && !word { if back { a } else { b } } else { self.step(back, word) };
        self.go(to, extend);
    }
    pub fn delete(&mut self, back: bool, word: bool) {
        if self.caret == self.anchor {
            self.anchor = self.step(back, word);
        }
        self.insert(&[]);
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }
    pub fn copy(&self, hwnd: HWND) {
        let (a, b) = self.selection();
        if a == b {
            return;
        }
        copy_text(hwnd, &self.text[a..b]);
    }
    pub fn paste(&mut self, hwnd: HWND) {
        unsafe {
            if OpenClipboard(Some(hwnd)).is_err() {
                return;
            }
            let mut got = Vec::new();
            if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                let g = HGLOBAL(h.0);
                let p = GlobalLock(g) as *const u16;
                if !p.is_null() {
                    // Hoechstens MAX Zeichen und nie ueber den Speicherblock hinaus lesen.
                    let max = (GlobalSize(g) / 2).min(self.max());
                    for i in 0..max {
                        let c = *p.add(i);
                        if c == 0 { break }
                        if self.lines && c == 13 { continue }
                        if self.lines && c == 10 {
                            got.push(crate::snippets::BREAK as u16);
                            continue;
                        }
                        got.push(if c == 10 || c == 13 || c == 9 { 32 } else { c });
                    }
                    let _ = GlobalUnlock(g);
                }
            }
            let _ = CloseClipboard();
            self.insert(&got);
        }
    }
}

/// Legt Text in die Zwischenablage. `false` = ein anderes Programm haelt sie gerade fest.
pub fn copy_text(hwnd: HWND, text: &[u16]) -> bool {
    if cfg!(feature = "dry") {
        return crate::store::save("kopiert.txt", &String::from_utf16_lossy(text));
    }
    let mut data = text.to_vec();
    data.push(0);
    let mut done = false;
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2) {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                let _ = GlobalUnlock(h);
                done = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(h.0))).is_ok();
            }
            if !done {
                let _ = GlobalFree(Some(h));
            }
        }
        let _ = CloseClipboard();
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, sa: *const u8) -> isize;
        fn SetProcessWindowStation(h: isize) -> i32;
        fn GetProcessWindowStation() -> isize;
        fn CreateDesktopW(n: *const u16, d: usize, m: usize, f: u32, access: u32, sa: *const u8) -> isize;
        fn SetThreadDesktop(h: isize) -> i32;
        fn GetClipboardSequenceNumber() -> u32;
    }
    /// Laeuft in einer eigenen Window Station, die echte Zwischenablage bleibt unberuehrt.
    #[test]
    fn clipboard() {
        use crate::{clips::{self, Found, Kind}, pictures};
        use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
        let job = std::thread::spawn(|| unsafe {
            let old = GetProcessWindowStation();
            let before = GetClipboardSequenceNumber();
            let own = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(own != 0 && SetProcessWindowStation(own) != 0);
            let desk = CreateDesktopW(w!("HuschTest").as_ptr(), 0, 0, 0, 0x1FF, std::ptr::null());
            assert!(desk != 0 && SetThreadDesktop(desk) != 0);
            let style = WINDOW_STYLE(0);
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, style, 0, 0, 1, 1, None, None, None, None);
            let h = h.unwrap();
            let mut e = Edit::default();
            for t in ["2469", "3,937007874"] {
                copy_text(h, &t.encode_utf16().collect::<Vec<_>>());
                e.set("");
                e.paste(h);
                assert_eq!(e.string(), t);
                assert_eq!(clips::read(), Some(Found::Text(t.into())));
            }
            // Windows meldet jede Aenderung, und Geheimes bleibt draussen.
            AddClipboardFormatListener(h).unwrap();
            for (name, secret) in [
                (w!("ExcludeClipboardContentFromMonitorProcessing"), true),
                (w!("Clipboard Viewer Ignore"), true),
                (w!("CanIncludeInClipboardHistory"), true),
                (w!("Irgendwas"), false),
            ] {
                assert!(copy_text(h, &[65]));
                let mut m = MSG::default();
                assert!(PeekMessageW(&mut m, Some(h), WM_CLIPBOARDUPDATE, WM_CLIPBOARDUPDATE, PM_REMOVE).as_bool());
                OpenClipboard(Some(h)).unwrap();
                let zero = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 4).unwrap();
                SetClipboardData(RegisterClipboardFormatW(name), Some(HANDLE(zero.0))).unwrap();
                CloseClipboard().unwrap();
                assert_eq!(clips::read(), Some(if secret { Found::Nothing } else { Found::Text("A".into()) }));
            }
            // Dateien und Bilder: hineinlegen und genauso wieder herausbekommen
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            clips::put(Kind::Files, "C:\\Windows\\\nC:\\gibt es nicht\nC:\\Windows\\win.ini").unwrap();
            assert_eq!(clips::read(), Some(Found::Files("C:\\Windows\nC:\\Windows\\win.ini".into())));
            assert_eq!(clips::put(Kind::Files, "C:\\gibt es nicht"), Err(clips::Fail::Missing));
            // Nur Bildpunkte, wie von der Drucken-Taste
            let dib = pictures::dib(&pictures::tests::sample(123, 45)).unwrap();
            OpenClipboard(Some(h)).unwrap();
            EmptyClipboard().unwrap();
            let g = GlobalAlloc(GMEM_MOVEABLE, dib.len()).unwrap();
            std::ptr::copy_nonoverlapping(dib.as_ptr(), GlobalLock(g) as *mut u8, dib.len());
            let _ = GlobalUnlock(g);
            SetClipboardData(8, Some(HANDLE(g.0))).unwrap();
            CloseClipboard().unwrap();
            assert_eq!(clips::read(), Some(Found::Image));
            let info = pictures::capture().unwrap();
            assert!(info.contains(" 123 45 "), "{info}");
            // Wieder eingefuegt ist es dasselbe Bild, der Verlauf zeigt es also nicht doppelt.
            clips::put(Kind::Image, &info).unwrap();
            assert_eq!((clips::read(), pictures::capture()), (Some(Found::Image), Some(info.clone())));
            pictures::remove(&info[..16]);
            let _ = DestroyWindow(h);
            assert!(SetProcessWindowStation(old) != 0);
            assert_eq!(GetClipboardSequenceNumber(), before);
        });
        job.join().unwrap();
    }
    #[test]
    fn editing() {
        let mut e = Edit::default();
        e.set("hallo schöne welt");
        e.delete(true, true);
        assert_eq!(e.string(), "hallo schöne ");
        e.arrow(true, true, true);
        e.insert(&"x".encode_utf16().collect::<Vec<_>>());
        assert_eq!(e.string(), "hallo x");
        e.set("a😀");
        e.delete(true, false);
        assert_eq!(e.string(), "a");
        e.select_all();
        e.delete(false, false);
        assert!(e.text.is_empty());
        e.delete(true, false);
        e.insert(&vec![65; 999]);
        assert_eq!(e.text.len(), MAX);
    }
}
