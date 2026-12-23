//! Tray-Menue im Stil von Windows 11: Acrylic, runde Ecken, Symbole.
use crate::lang::tr;
use crate::{
    gfx::{Canvas, Gfx, Layer, rect},
    launcher::attr,
    theme::Theme,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{DirectComposition::*, DirectWrite::*, Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::MARGINS,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

pub const CLASS: PCWSTR = w!("HuschMenu");
const W: f32 = 270.0;
const PAD: f32 = 4.0;
const ITEM: f32 = 36.0;
const SEP: f32 = 9.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Entry {
    Open,
    Theme,
    Settings,
    Quit,
}

const ENTRIES: [(Entry, char, &str); 4] = [
    (Entry::Open, '\u{E721}', "Husch öffnen"),
    (Entry::Theme, '\u{E793}', "Dark/Light Mode"),
    (Entry::Settings, '\u{E713}', "Einstellungen"),
    (Entry::Quit, '\u{E7E8}', "Beenden"),
];

#[cfg(test)]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    ENTRIES.iter().map(|e| e.2)
}

pub enum Pick {
    Nothing,
    Close,
    Run(Entry),
}

pub struct Menu {
    pub hwnd: HWND,
    gfx: Gfx,
    _target: IDCompositionTarget,
    layer: Layer,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    theme: Theme,
    scale: f32,
    sel: Option<usize>,
    pressed: bool,
    hotkey: String,
}

/// Oberkante jedes Eintrags; vor "Beenden" steht eine Trennlinie.
fn top(i: usize) -> f32 {
    PAD + ITEM * i as f32 + if i == ENTRIES.len() - 1 { SEP } else { 0.0 }
}

const H: f32 = PAD * 2.0 + ITEM * ENTRIES.len() as f32 + SEP;

/// Neben den Mauszeiger, aber immer ganz auf den Bildschirm.
fn position(x: i32, y: i32, w: i32, h: i32, a: RECT) -> (i32, i32) {
    let px = if x + w > a.right { x - w } else { x };
    let py = if y + h > a.bottom { y - h } else { y };
    (px.min(a.right - w).max(a.left), py.min(a.bottom - h).max(a.top))
}

impl Menu {
    pub fn open(gfx: Gfx, theme: Theme, hotkey: String, x: i32, y: i32) -> Result<Self> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS,
                w!("Husch-Menü"),
                WS_POPUP | WS_THICKFRAME,
                x,
                y,
                1,
                1,
                None,
                None,
                Some(inst),
                None,
            )?;
            let r = Self::build(hwnd, gfx, theme, hotkey, x, y);
            if r.is_err() {
                let _ = DestroyWindow(hwnd);
            }
            r
        }
    }

    unsafe fn build(hwnd: HWND, gfx: Gfx, theme: Theme, hotkey: String, x: i32, y: i32) -> Result<Self> {
        unsafe {
            let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            DwmExtendFrameIntoClientArea(hwnd, &m)?;
            attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            attr(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL(theme.dark as i32));
            attr(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, if theme.transparency { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_NONE });
            attr(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, BOOL(!theme.animations as i32));

            let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let scale = dx as f32 / 96.0;

            let target = gfx.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let layer = gfx.layer()?;
            target.SetRoot(&layer.visual)?;
            let text = w!("Segoe UI Variable Text");
            let small = gfx.format(text, 12.0, 400)?;
            small.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let icon = gfx.format(w!("Segoe Fluent Icons"), 16.0, 400)?;
            icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let mut s = Self {
                hwnd,
                _target: target,
                layer,
                body: gfx.format(text, 14.0, 400)?,
                small,
                icon,
                gfx,
                theme,
                scale,
                sel: None,
                pressed: false,
                hotkey,
            };
            s.paint()?;
            let (w, h) = ((W * scale).round() as i32, (H * scale).round() as i32);
            let (px, py) = position(x, y, w, h, mi.rcWork);
            if theme.animations {
                // Kommt wie in Windows 11 aus der Richtung der Taskleiste.
                let from = if py < y { 24.0 } else { -24.0 } * scale;
                s.layer.visual.SetOffsetY(&s.gfx.ease(from, 0.0, 0.18)?)?;
                s.layer.animate_opacity(&s.gfx.ease(0.0, 1.0, 0.12)?)?;
                s.gfx.commit()?;
            }
            SetWindowPos(hwnd, Some(HWND_TOPMOST), px, py, w, h, SWP_NOACTIVATE)?;
            crate::window::show_own(hwnd);
            Ok(s)
        }
    }

    pub fn paint(&mut self) -> Result<()> {
        let (w, h) = ((W * self.scale).round() as u32, (H * self.scale).round() as u32);
        let (t, sel, pressed) = (self.theme, self.sel, self.pressed);
        let (body, small, icon, hotkey) = (&self.body, &self.small, &self.icon, &self.hotkey);
        self.layer.draw(&self.gfx, w, h, self.scale, |c: &Canvas| {
            if !t.transparency {
                c.fill(rect(0.0, 0.0, W, H), 0.0, t.back(0));
            }
            for (i, (e, glyph, name)) in ENTRIES.iter().enumerate() {
                let y = top(i);
                if *e == Entry::Quit {
                    c.fill(rect(0.0, y - 5.0, W, y - 4.0), 0.0, t.line());
                }
                if sel == Some(i) {
                    let mut hl = t.select();
                    hl.a *= if pressed { 0.6 } else { 1.0 };
                    c.fill(rect(PAD, y + 1.0, W - PAD, y + ITEM - 1.0), 4.0, hl);
                }
                let col = if pressed && sel == Some(i) { t.text2() } else { t.text() };
                let mut b = [0u8; 4];
                c.text(glyph.encode_utf8(&mut b), icon, rect(12.0, y, 36.0, y + ITEM), col);
                c.text(tr(name), body, rect(46.0, y, W, y + ITEM), col);
                if *e == Entry::Open {
                    c.text(hotkey, small, rect(100.0, y, W - 16.0, y + ITEM), t.text2());
                }
            }
            Ok(())
        })?;
        self.gfx.commit()
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        (0..ENTRIES.len()).find(|i| (PAD..W - PAD).contains(&x) && (top(*i)..top(*i) + ITEM).contains(&y))
    }

    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let h = self.hit(x, y);
        std::mem::replace(&mut self.sel, h) != h
    }
    pub fn press(&mut self, x: i32, y: i32) {
        self.sel = self.hit(x, y);
        self.pressed = self.sel.is_some();
    }
    pub fn release(&mut self, x: i32, y: i32) -> Pick {
        self.pressed = false;
        self.hit(x, y).map_or(Pick::Nothing, |i| Pick::Run(ENTRIES[i].0))
    }

    pub fn key(&mut self, vk: VIRTUAL_KEY) -> Pick {
        let n = ENTRIES.len();
        match vk {
            VK_ESCAPE | VK_MENU => return Pick::Close,
            VK_DOWN | VK_TAB => self.sel = Some(self.sel.map_or(0, |i| (i + 1) % n)),
            VK_UP => self.sel = Some(self.sel.map_or(n - 1, |i| (i + n - 1) % n)),
            VK_RETURN | VK_SPACE => return self.sel.map_or(Pick::Nothing, |i| Pick::Run(ENTRIES[i].0)),
            _ => {}
        }
        Pick::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stays_on_screen() {
        let a = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        assert_eq!(position(100, 100, 200, 150, a), (100, 100));
        assert_eq!(position(990, 795, 200, 150, a), (790, 645));
        // Klick in der Taskleiste unterhalb der Arbeitsflaeche
        assert_eq!(position(990, 840, 200, 150, a), (790, 650));
        assert_eq!(position(-20, -5, 200, 150, a), (0, 0));
    }
}
