//! Textbausteine: kurze Texte, die Husch per eigenem Hotkey oder aus der Suche heraus eintippt.
//! Husch liest dafuer keine Tastatureingaben mit. Es wartet nur, bis die Tasten des Hotkeys
//! wieder los sind, und schickt den Text dann als Eingabe an das Fenster im Vordergrund.
use crate::apps::{Event, Out};
use std::{rc::Rc, thread, time::Duration};
use windows::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow},
};

pub const MAX: usize = 50;
/// Auswahl oben rechts auf der Seite
pub const FILTERS: [&str; 4] = ["Alle Snippets", "Angepinnt", "Mit Tasten", "Ohne Tasten"];
/// So steht ein Zeilenumbruch im einzeiligen Eingabefeld.
pub const BREAK: char = '↵';

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Snippet {
    /// Umschalttasten und Taste, (0, 0) = keine
    pub hotkey: (u32, u32),
    pub name: String,
    pub text: String,
}

/// Textbaustein, der im Suchfenster gerade Schritt fuer Schritt entsteht oder geaendert wird
#[derive(Default)]
pub struct Draft {
    /// Bisheriger Stand, `None` = neu
    pub old: Option<Snippet>,
    pub new: Snippet,
    /// 0 = Text, 1 = Name, 2 = Tasten
    pub step: u8,
}

fn escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            c if c.is_control() => {}
            c => o.push(c),
        }
    }
    // Leerzeichen am Ende gingen beim Lesen der Datei verloren.
    if o.ends_with(' ') {
        o.pop();
        o += "\\s";
    }
    o
}

fn unescape(s: &str) -> String {
    let (mut o, mut it) = (String::new(), s.chars());
    while let Some(c) = it.next() {
        o.push(match c {
            '\\' => match it.next() {
                Some('n') => '\n',
                Some('s') => ' ',
                Some(c) => c,
                None => break,
            },
            c => c,
        });
    }
    o
}

impl Snippet {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.name.is_empty() && self.hotkey == (0, 0)
    }
    /// Zeile fuer die Einstellungsdatei
    pub fn line(&self) -> String {
        format!("{},{}\t{}\t{}", self.hotkey.0, self.hotkey.1, escape(&self.name), escape(&self.text))
    }
    pub fn parse(s: &str) -> Option<Self> {
        let mut p = s.splitn(3, '\t');
        let (m, vk) = p.next()?.split_once(',')?;
        let hk = (m.trim().parse().ok()?, vk.trim().parse().ok()?);
        let hotkey = if crate::config::valid_hotkey(hk) { hk } else { (0, 0) };
        Some(Self { hotkey, name: unescape(p.next()?), text: unescape(p.next()?) }).filter(|s| !s.is_empty())
    }
    /// Ohne Namen steht der Text selbst da.
    pub fn title(&self) -> String {
        if self.name.is_empty() { self.preview() } else { self.name.clone() }
    }
    pub fn preview(&self) -> String {
        self.text.replace('\n', " ")
    }
    /// Kennung fuer Angepinntes und Nutzung
    pub fn id(&self) -> Rc<str> {
        format!("text:{}", escape(if self.name.is_empty() { &self.text } else { &self.name })).into()
    }
}

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, ..Default::default() } },
    }
}

const DOWN: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(0);

/// Laesst Umschalttasten los, die noch gedrueckt sind.
fn release(held: &[VIRTUAL_KEY]) -> Vec<INPUT> {
    let mut v = Vec::new();
    if !held.is_empty() {
        // Eine Taste ohne Bedeutung dazwischen, sonst oeffnet Alt die Menueleiste und Win das Startmenue.
        v.extend([key(VIRTUAL_KEY(0xE8), 0, DOWN), key(VIRTUAL_KEY(0xE8), 0, KEYEVENTF_KEYUP)]);
        for k in held {
            // Rechtes Strg, rechtes Alt und die Windows-Tasten sind "erweiterte" Tasten.
            let ext = matches!(*k, VK_RCONTROL | VK_RMENU | VK_LWIN | VK_RWIN);
            v.push(key(*k, 0, if ext { KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY } else { KEYEVENTF_KEYUP }));
        }
    }
    v
}

/// Alle Eingaben fuer einen Text, ohne Text Strg+V
fn inputs(text: Option<&str>, held: &[VIRTUAL_KEY]) -> Vec<INPUT> {
    let none = VIRTUAL_KEY(0);
    let mut v = release(held);
    let Some(text) = text else {
        v.extend([
            key(VK_CONTROL, 0x1D, DOWN),
            key(VK_V, 0x2F, DOWN),
            key(VK_V, 0x2F, KEYEVENTF_KEYUP),
            key(VK_CONTROL, 0x1D, KEYEVENTF_KEYUP),
        ]);
        return v;
    };
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            // Umschalt+Enter: in Chats eine neue Zeile, statt die Nachricht abzuschicken
            v.extend([
                key(VK_SHIFT, 0, DOWN),
                key(VK_RETURN, 0x1C, DOWN),
                key(VK_RETURN, 0x1C, KEYEVENTF_KEYUP),
                key(VK_SHIFT, 0, KEYEVENTF_KEYUP),
            ]);
        }
        for c in line.encode_utf16() {
            v.extend([key(none, c, KEYEVENTF_UNICODE), key(none, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
        }
    }
    v
}

fn send(text: Option<&str>) -> bool {
    let down = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) < 0 };
    let mut held = vec![VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];
    held.retain(|k| down(*k));
    let all = inputs(text, &held);
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) as usize == all.len() }
}

/// Tippt den Text ein, sobald die Taste `vk` los ist; ohne Text fuegt es die Zwischenablage ein. `target`: vorher muss dieses Fenster vorne sein.
pub fn insert(out: Out, text: Option<String>, vk: u32, target: Option<HWND>) {
    let target = target.map(|h| h.0 as isize);
    thread::spawn(move || {
        let wait = |ready: &dyn Fn() -> bool| {
            (0..200).any(|_| {
                let r = ready();
                if !r {
                    thread::sleep(Duration::from_millis(10));
                }
                r
            })
        };
        // Sonst wiederholt Windows die noch gedrueckte Taste mitten im Text.
        let ok = wait(&|| unsafe { GetAsyncKeyState(vk as i32) >= 0 })
            && target.is_none_or(|t| wait(&|| unsafe { GetForegroundWindow().0 as isize == t }));
        if cfg!(feature = "dry") {
            let _ = crate::store::path("getippt.txt").map(|p| std::fs::write(p, text.as_deref().unwrap_or("Strg+V")));
            return;
        }
        if !ok || !send(text.as_deref()) {
            out.send(Event::InsertFailed);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(hotkey: (u32, u32), name: &str, text: &str) -> Snippet {
        Snippet { hotkey, name: name.into(), text: text.into() }
    }
    #[test]
    fn roundtrip() {
        for x in [s((6, 69), "Mail", "a@b.de"), s((0, 0), "", "Hallo\nWelt = \\n ü😀 "), s((1, 65), "", "")] {
            assert_eq!(Snippet::parse(&x.line()), Some(x));
        }
        // Umschalt allein ist kein erlaubter Hotkey, der Text bleibt trotzdem.
        assert_eq!(Snippet::parse("4,65\ta\tb"), Some(s((0, 0), "a", "b")));
        for bad in ["", "x", "1,2", "1,65\tnur name", "a,b\tc\td", "0,0\t\t"] {
            assert_eq!(Snippet::parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn input_order() {
        let get = |i: &INPUT| unsafe { (i.Anonymous.ki.wVk, i.Anonymous.ki.wScan, i.Anonymous.ki.dwFlags) };
        let v = inputs(Some("a\n😀"), &[VK_LMENU]);
        assert_eq!(v.len(), 2 + 1 + 2 + 4 + 4);
        assert_eq!(get(&v[2]), (VK_LMENU, 0, KEYEVENTF_KEYUP));
        assert_eq!(get(&v[3]), (VIRTUAL_KEY(0), 97, KEYEVENTF_UNICODE));
        assert_eq!(get(&v[6]).0, VK_RETURN);
        let v: Vec<_> = inputs(None, &[]).iter().map(|i| (get(i).0, get(i).2 == KEYEVENTF_KEYUP)).collect();
        assert_eq!(v, [(VK_CONTROL, false), (VK_V, false), (VK_V, true), (VK_CONTROL, true)]);
    }
    /// Tippt wirklich, in ein eigenes kleines Fenster. Nur von Hand starten.
    #[test]
    #[ignore]
    fn types_for_real() {
        use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
        unsafe {
            let style = WS_POPUP | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32);
            let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("EDIT"), None, style, 20, 20, 300, 80, None, None, None, None).unwrap();
            crate::window::focus_own(h);
            let _ = SetFocus(Some(h));
            let pump = || {
                for _ in 0..30 {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            };
            pump();
            assert_eq!(GetForegroundWindow(), h, "Testfenster ist nicht vorne");
            // Strg, Umschalt und Alt sind noch gedrueckt, wie direkt nach dem Hotkey.
            let hold = [VK_LCONTROL, VK_LSHIFT, VK_LMENU].map(|k| key(k, 0, KEYBD_EVENT_FLAGS(0)));
            SendInput(&hold, size_of::<INPUT>() as i32);
            pump();
            let long = "max.muster+test@example.com äöüß€ 😀 ".repeat(8);
            let text = format!("{long}\nZeile 2");
            assert!(send(Some(&text)));
            pump();
            let mut buf = [0u16; 2000];
            let n = GetWindowTextW(h, &mut buf) as usize;
            let still = [VK_CONTROL, VK_SHIFT, VK_MENU].map(|k| GetAsyncKeyState(k.0 as i32) < 0);
            let _ = DestroyWindow(h);
            assert_eq!(String::from_utf16_lossy(&buf[..n]).replace("\r\n", "\n"), text);
            assert_eq!(still, [false; 3]);
        }
    }
}
