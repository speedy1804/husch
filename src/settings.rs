//! Einstellungsfenster mit Mica. Aenderungen gelten sofort, Textfelder beim
//! Verlassen oder mit Enter.
use crate::{
    autostart,
    config::{Auto, Config, format_time, parse_coord, parse_time, valid_hotkey},
    edit::Edit,
    gfx::{Canvas, Gfx, Layer, rect},
    launcher::attr,
    schedule,
    theme::{Theme, rgba},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::Common::*, DirectComposition::*, DirectWrite::*, Dwm::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::MARGINS, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub const CLASS: PCWSTR = w!("HuschSettings");
const W: f32 = 600.0;
const H: f32 = 548.0;
const M: f32 = 20.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ctl {
    Hotkey,
    Autostart,
    Percent,
    Auto,
    FieldA,
    FieldB,
    Wall(bool),
    Clear(bool),
}

/// Was die App nach einer Eingabe tun soll.
pub enum Reply {
    None,
    Changed,
    /// Hotkey freigeben, damit er neu eingegeben werden kann
    Record,
    Pick(bool),
    Close,
}

pub struct Settings {
    pub hwnd: HWND,
    pub cfg: Config,
    /// Hinweis zum Hotkey, z. B. "belegt"
    pub note: String,
    gfx: Gfx,
    _target: IDCompositionTarget,
    layer: Layer,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    head: IDWriteTextFormat,
    center: IDWriteTextFormat,
    theme: Theme,
    scale: f32,
    focus: Option<Ctl>,
    /// Fokusrahmen erst zeigen, wenn die Tastatur benutzt wird.
    ring: bool,
    recording: bool,
    autostart: bool,
    percent: Edit,
    a: Edit,
    b: Edit,
}

pub fn hotkey_name((m, vk): (u32, u32)) -> String {
    let mut s = String::new();
    for (bit, n) in [(8, "Win"), (2, "Strg"), (1, "Alt"), (4, "Umschalt")] {
        if m & bit != 0 {
            s += n;
            s.push('+');
        }
    }
    if vk == 0x20 {
        return s + "Leertaste";
    }
    let mut buf = [0u16; 40];
    let n = unsafe {
        let ext = matches!(vk, 0x21..=0x2E) as u32;
        GetKeyNameTextW(((MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) << 16) | ext << 24) as i32, &mut buf)
    };
    if n > 0 { s + &String::from_utf16_lossy(&buf[..n as usize]) } else { s + &format!("Taste {vk}") }
}

fn inside(r: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

impl Settings {
    pub fn open(gfx: Gfx, cfg: Config, theme: Theme, note: String) -> Result<Self> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                w!("Husch – Einstellungen"),
                STYLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                100,
                100,
                None,
                None,
                Some(inst),
                None,
            )?;
            let build = || -> Result<Self> {
                let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
                DwmExtendFrameIntoClientArea(hwnd, &m)?;
                let target = gfx.dcomp.CreateTargetForHwnd(hwnd, true)?;
                let layer = gfx.layer()?;
                target.SetRoot(&layer.visual)?;
                let f = w!("Segoe UI Variable Text");
                let center = gfx.format(f, 13.0, 400)?;
                center.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                let mut s = Self {
                    hwnd,
                    cfg,
                    note,
                    _target: target,
                    layer,
                    body: gfx.format(f, 14.0, 400)?,
                    small: gfx.format(f, 12.0, 400)?,
                    head: gfx.format(f, 14.0, 600)?,
                    center,
                    gfx,
                    theme,
                    scale: 1.0,
                    focus: None,
                    ring: false,
                    recording: false,
                    autostart: autostart::enabled(),
                    percent: Edit::default(),
                    a: Edit::default(),
                    b: Edit::default(),
                };
                s.fill_fields();
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                // Erst auf den Monitor mit dem Mauszeiger, dann dort die Skalierung ablesen.
                SetWindowPos(hwnd, None, p.x, p.y, 100, 100, SWP_NOZORDER | SWP_NOACTIVATE)?;
                s.scale = GetDpiForWindow(hwnd) as f32 / 96.0;
                s.resize(None)?;
                s.set_theme(theme)?;
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                Ok(s)
            };
            let r = build();
            if r.is_err() {
                let _ = DestroyWindow(hwnd);
            }
            r
        }
    }

    fn resize(&mut self, at: Option<(i32, i32)>) -> Result<()> {
        use windows::Win32::Graphics::Gdi::*;
        unsafe {
            let mut r = RECT { left: 0, top: 0, right: self.px(W) as i32, bottom: self.px(H) as i32 };
            AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), (self.scale * 96.0) as u32)?;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (x, y) = at.unwrap_or_else(|| {
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                let a = mi.rcWork;
                (a.left + ((a.right - a.left - w) / 2).max(0), a.top + ((a.bottom - a.top - h) / 2).max(0))
            });
            SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE)
        }
    }

    pub fn dpi_changed(&mut self, dpi: u32, x: i32, y: i32) -> Result<()> {
        self.scale = dpi as f32 / 96.0;
        self.resize(Some((x, y)))?;
        self.paint()
    }

    fn px(&self, v: f32) -> u32 {
        (v * self.scale).round() as u32
    }

    pub fn set_theme(&mut self, t: Theme) -> Result<()> {
        self.theme = t;
        attr(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL(t.dark as i32));
        attr(self.hwnd, DWMWA_SYSTEMBACKDROP_TYPE, if t.transparency { DWMSBT_MAINWINDOW } else { DWMSBT_NONE });
        self.paint()
    }

    fn fill_fields(&mut self) {
        self.percent.set(&self.cfg.percent.to_string());
        let deg = |v: Option<f64>| v.map(|v| v.to_string().replace('.', ",")).unwrap_or_default();
        let (a, b) = match self.cfg.auto {
            Auto::Sun => (deg(self.cfg.lat), deg(self.cfg.lon)),
            _ => (format_time(self.cfg.light_at), format_time(self.cfg.dark_at)),
        };
        self.a.set(&a);
        self.b.set(&b);
    }

    fn field(&mut self, c: Ctl) -> Option<&mut Edit> {
        match c {
            Ctl::Percent => Some(&mut self.percent),
            Ctl::FieldA => Some(&mut self.a),
            Ctl::FieldB => Some(&mut self.b),
            _ => None,
        }
    }

    fn valid(&self, c: Ctl) -> bool {
        let sun = self.cfg.auto == Auto::Sun;
        let ok = |e: &Edit, max| if sun { parse_coord(&e.string(), max).is_some() } else { parse_time(&e.string()).is_some() };
        match c {
            Ctl::Percent => self.percent.string().trim().parse().is_ok_and(|p: i32| (50..=100).contains(&p)),
            Ctl::FieldA => ok(&self.a, 90.0),
            Ctl::FieldB => ok(&self.b, 180.0),
            _ => true,
        }
    }

    /// Uebernimmt gueltige Feldinhalte. Ungueltige bleiben rot markiert stehen.
    pub fn commit(&mut self) -> bool {
        let old = self.cfg.clone();
        if self.valid(Ctl::Percent) {
            self.cfg.percent = self.percent.string().trim().parse().unwrap_or(old.percent);
        }
        let (a, b) = (self.a.string(), self.b.string());
        match self.cfg.auto {
            Auto::Off => {}
            Auto::Times => {
                self.cfg.light_at = parse_time(&a).unwrap_or(old.light_at);
                self.cfg.dark_at = parse_time(&b).unwrap_or(old.dark_at);
            }
            Auto::Sun => {
                self.cfg.lat = parse_coord(&a, 90.0);
                self.cfg.lon = parse_coord(&b, 180.0);
            }
        }
        self.cfg != old
    }

    /// Bedienelemente von oben nach unten; die Reihenfolge gilt auch fuer Tab.
    fn controls(&self) -> Vec<(Ctl, D2D_RECT_F)> {
        let r = W - M - 14.0;
        let mut v = vec![
            (Ctl::Hotkey, rect(r - 200.0, 57.0, r, 89.0)),
            (Ctl::Autostart, rect(r - 44.0, 117.0, r, 137.0)),
            (Ctl::Percent, rect(r - 64.0, 165.0, r, 197.0)),
            (Ctl::Auto, rect(r - 270.0, 269.0, r, 301.0)),
        ];
        let mut y = 323.0;
        if self.cfg.auto != Auto::Off {
            v.push((Ctl::FieldA, rect(M + 90.0, y, M + 200.0, y + 32.0)));
            v.push((Ctl::FieldB, rect(M + 310.0, y, M + 420.0, y + 32.0)));
            y += 54.0;
        }
        for dark in [false, true] {
            v.push((Ctl::Wall(dark), rect(r - 270.0, y, r - 40.0, y + 32.0)));
            v.push((Ctl::Clear(dark), rect(r - 32.0, y, r, y + 32.0)));
            y += 54.0;
        }
        v
    }

    fn status(&self) -> String {
        if self.cfg.auto == Auto::Sun && (self.cfg.lat.is_none() || self.cfg.lon.is_none()) {
            return "Bitte Breiten- und Längengrad eintragen, z. B. 52,5 und 13,4. Bleibt nur auf diesem PC.".into();
        }
        match schedule::around(&self.cfg, schedule::now()).1 {
            Some((t, dark)) => {
                format!("Nächster Wechsel: {} um {} Uhr", if dark { "dunkel" } else { "hell" }, schedule::clock(t))
            }
            None => "Kein automatischer Wechsel. Die Bilder gelten auch beim Umschalten per Befehl.".into(),
        }
    }

    pub fn paint(&mut self) -> Result<()> {
        let (w, h) = (self.px(W), self.px(H));
        let ctl = self.controls();
        let status = self.status();
        let ok = |c| self.valid(c);
        let valid = [ok(Ctl::Percent), ok(Ctl::FieldA), ok(Ctl::FieldB)];
        let (g, t, cfg) = (&self.gfx, self.theme, &self.cfg);
        let card = if t.dark { rgba(0xFFFFFF, 0.05) } else { rgba(0xFFFFFF, 0.65) };
        let box_ = if t.dark { rgba(0xFFFFFF, 0.08) } else { rgba(0xFFFFFF, 0.9) };
        let on_accent = if t.dark { rgba(0, 1.0) } else { rgba(0xFFFFFF, 1.0) };
        let (focus, ring, rec, auto_on) = (self.focus, self.ring, self.recording, self.autostart);
        let (body, small, head, center, note) = (&self.body, &self.small, &self.head, &self.center, &self.note);
        let (ep, ea, eb) = (&self.percent, &self.a, &self.b);

        self.layer.draw(g, w, h, self.scale, |c: &Canvas| {
            if !t.transparency {
                c.fill(rect(0.0, 0.0, W, H), 0.0, if t.dark { rgba(0x202020, 1.0) } else { rgba(0xF3F3F3, 1.0) });
            }
            c.text("Allgemein", head, rect(M, 14.0, W, 42.0), t.text());
            c.text("Dark und Light Mode", head, rect(M, 226.0, W, 254.0), t.text());
            let row = |y: f32, title: &str, sub: &str| {
                let r = rect(M, y, W - M, y + 50.0);
                c.fill(r, 6.0, card);
                if sub.is_empty() {
                    c.text(title, body, rect(M + 14.0, y, 300.0, y + 50.0), t.text());
                } else {
                    c.text(title, body, rect(M + 14.0, y + 5.0, 330.0, y + 27.0), t.text());
                    c.text(sub, small, rect(M + 14.0, y + 25.0, 330.0, y + 45.0), t.text2());
                }
            };
            row(48.0, "Husch öffnen", note);
            row(102.0, "Mit Windows starten", "");
            row(156.0, "Größe bei „Fast maximieren“ in Prozent", "50 bis 100");
            row(260.0, "Automatischer Wechsel", "");
            let mut end = 314.0;
            for (k, r) in &ctl {
                let y = r.top - 9.0;
                match k {
                    Ctl::FieldA => {
                        row(y, if cfg.auto == Auto::Sun { "Breite" } else { "Hell ab" }, "");
                        let l = if cfg.auto == Auto::Sun { "Länge" } else { "Dunkel ab" };
                        c.text(l, body, rect(M + 230.0, y, M + 308.0, y + 50.0), t.text());
                    }
                    Ctl::Wall(d) => {
                        row(y, if *d { "Hintergrundbild dunkel" } else { "Hintergrundbild hell" }, "");
                        end = y + 54.0;
                    }
                    _ => {}
                }
            }
            c.text(&status, small, rect(M + 2.0, end + 2.0, W - M, end + 28.0), t.text2());

            for (k, r) in &ctl {
                match k {
                    Ctl::Hotkey => {
                        c.fill(*r, 4.0, box_);
                        c.stroke(*r, 4.0, 1.0, if rec { t.accent } else { t.line() });
                        let n = if rec { "Tasten drücken …".into() } else { hotkey_name(cfg.hotkey) };
                        c.text(&n, center, *r, t.text());
                    }
                    Ctl::Autostart => {
                        if auto_on {
                            c.fill(*r, 10.0, t.accent);
                            c.fill(rect(r.right - 17.0, r.top + 3.0, r.right - 3.0, r.bottom - 3.0), 7.0, on_accent);
                        } else {
                            c.stroke(*r, 10.0, 1.0, t.text2());
                            c.fill(rect(r.left + 4.0, r.top + 4.0, r.left + 16.0, r.bottom - 4.0), 6.0, t.text2());
                        }
                    }
                    Ctl::Auto => {
                        c.fill(*r, 4.0, box_);
                        for (i, (a, n)) in
                            [(Auto::Off, "Aus"), (Auto::Times, "Uhrzeiten"), (Auto::Sun, "Sonne")].iter().enumerate()
                        {
                            let s = rect(r.left + 90.0 * i as f32, r.top, r.left + 90.0 * (i + 1) as f32, r.bottom);
                            let on = cfg.auto == *a;
                            if on {
                                c.fill(s, 4.0, t.accent);
                            }
                            c.text(n, center, s, if on { on_accent } else { t.text() });
                        }
                    }
                    Ctl::Percent | Ctl::FieldA | Ctl::FieldB => {
                        let (e, good) = match k {
                            Ctl::Percent => (ep, valid[0]),
                            Ctl::FieldA => (ea, valid[1]),
                            _ => (eb, valid[2]),
                        };
                        c.fill(*r, 4.0, box_);
                        let foc = focus == Some(*k);
                        let bad = !good && !e.text.is_empty();
                        let line = if bad { rgba(0xE5484D, 1.0) } else if foc { t.accent } else { t.text3() };
                        c.fill(rect(r.left + 2.0, r.bottom - if foc || bad { 2.0 } else { 1.0 }, r.right - 2.0, r.bottom), 0.0, line);
                        let l = g.layout(&e.text, body, 2000.0, 32.0)?;
                        let at = |i: usize| {
                            let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
                            unsafe {
                                let _ = l.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m);
                            }
                            x
                        };
                        let shift = (at(e.caret) - (r.right - r.left - 22.0)).max(0.0);
                        let x = r.left + 10.0 - shift;
                        c.clip(rect(r.left + 4.0, r.top, r.right - 4.0, r.bottom - 2.0), || {
                            if foc {
                                let (a, b) = e.selection();
                                if a != b {
                                    c.fill(rect(x + at(a), r.top + 7.0, x + at(b), r.bottom - 7.0), 2.0, D2D1_COLOR_F { a: 0.4, ..t.accent });
                                }
                                let cx = x + at(e.caret);
                                c.fill(rect(cx, r.top + 7.0, cx + 1.2, r.bottom - 7.0), 0.0, t.text());
                            }
                            c.layout(&l, x, r.top, t.text());
                        });
                    }
                    Ctl::Wall(d) => {
                        let p = if *d { &cfg.wall_dark } else { &cfg.wall_light };
                        let n = std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned());
                        c.fill(*r, 4.0, box_);
                        c.stroke(*r, 4.0, 1.0, t.line());
                        let inner = rect(r.left + 8.0, r.top, r.right - 8.0, r.bottom);
                        c.text(n.as_deref().unwrap_or("Bild auswählen …"), center, inner, t.text());
                    }
                    Ctl::Clear(d) => {
                        let empty = if *d { &cfg.wall_dark } else { &cfg.wall_light }.is_empty();
                        c.text("✕", center, *r, if empty { t.line() } else { t.text2() });
                    }
                }
                if ring && focus == Some(*k) {
                    c.stroke(rect(r.left - 3.0, r.top - 3.0, r.right + 3.0, r.bottom + 3.0), 6.0, 2.0, t.text());
                }
            }
            Ok(())
        })?;
        self.gfx.commit()
    }

    pub fn picked(&mut self, dark: bool, path: String) {
        if dark {
            self.cfg.wall_dark = path;
        } else {
            self.cfg.wall_light = path;
        }
    }

    fn set_auto(&mut self, a: Auto) -> Reply {
        self.commit();
        self.cfg.auto = a;
        self.fill_fields();
        Reply::Changed
    }

    fn move_focus(&mut self, to: Option<Ctl>) -> Reply {
        let changed = self.commit();
        self.focus = to;
        if let Some(e) = to.and_then(|c| self.field(c)) {
            e.select_all();
        }
        if changed { Reply::Changed } else { Reply::None }
    }

    fn activate(&mut self, c: Ctl) -> Reply {
        match c {
            Ctl::Hotkey => {
                self.recording = true;
                Reply::Record
            }
            Ctl::Autostart => {
                autostart::set(!self.autostart);
                self.autostart = autostart::enabled();
                Reply::None
            }
            Ctl::Wall(d) => Reply::Pick(d),
            Ctl::Clear(d) => {
                self.picked(d, String::new());
                Reply::Changed
            }
            _ => if self.commit() { Reply::Changed } else { Reply::None },
        }
    }

    pub fn click(&mut self, x: i32, y: i32) -> Reply {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        self.ring = false;
        let was = std::mem::take(&mut self.recording);
        let hit = self.controls().into_iter().find(|(_, r)| inside(r, x, y));
        let moved = self.move_focus(hit.map(|h| h.0));
        let r = match hit {
            Some((Ctl::Auto, r)) => {
                let i = ((x - r.left) / 90.0) as usize;
                self.set_auto([Auto::Off, Auto::Times, Auto::Sun][i.min(2)])
            }
            Some((c, _)) if self.field(c).is_none() => self.activate(c),
            _ => Reply::None,
        };
        match r {
            // Nach abgebrochener Aufnahme muss der alte Hotkey wieder scharf werden.
            Reply::None if was => Reply::Changed,
            Reply::None => moved,
            r => r,
        }
    }

    pub fn char(&mut self, c: u16) -> bool {
        match self.focus.and_then(|f| self.field(f)) {
            Some(e) if c > 32 => {
                e.insert(&[c]);
                true
            }
            _ => false,
        }
    }

    pub fn key(&mut self, vk: VIRTUAL_KEY) -> Reply {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let (ctrl, alt, shift) = (down(VK_CONTROL), down(VK_MENU), down(VK_SHIFT));
        if self.recording {
            if vk == VK_ESCAPE {
                self.recording = false;
                return Reply::Changed;
            }
            let win = down(VK_LWIN) || down(VK_RWIN);
            let hk = (alt as u32 | (ctrl as u32) << 1 | (shift as u32) << 2 | (win as u32) << 3, vk.0 as u32);
            if valid_hotkey(hk) {
                self.recording = false;
                self.cfg.hotkey = hk;
                return Reply::Changed;
            }
            return Reply::None;
        }
        self.ring = true;
        let hwnd = self.hwnd;
        let list: Vec<Ctl> = self.controls().into_iter().map(|c| c.0).collect();
        let pos = self.focus.and_then(|f| list.iter().position(|c| *c == f));
        let step = |d: usize| list[pos.map_or(if d == 1 { 0 } else { list.len() - 1 }, |p| (p + d) % list.len())];
        match vk {
            VK_ESCAPE => return Reply::Close,
            VK_TAB => return self.move_focus(Some(step(if shift { list.len() - 1 } else { 1 }))),
            VK_DOWN => return self.move_focus(Some(step(1))),
            VK_UP => return self.move_focus(Some(step(list.len() - 1))),
            VK_RETURN => return self.focus.map_or(Reply::None, |f| self.activate(f)),
            _ => {}
        }
        let Some(f) = self.focus else { return Reply::None };
        if f == Ctl::Auto && (vk == VK_LEFT || vk == VK_RIGHT) {
            let all = [Auto::Off, Auto::Times, Auto::Sun];
            let i = all.iter().position(|a| *a == self.cfg.auto).unwrap_or(0);
            let n = if vk == VK_LEFT { i.saturating_sub(1) } else { (i + 1).min(2) };
            return self.set_auto(all[n]);
        }
        let Some(e) = self.field(f) else {
            return if vk == VK_SPACE { self.activate(f) } else { Reply::None };
        };
        let cmd = ctrl && !alt;
        match vk {
            VK_LEFT => e.arrow(true, ctrl, shift),
            VK_RIGHT => e.arrow(false, ctrl, shift),
            VK_HOME => e.go(0, shift),
            VK_END => e.go(usize::MAX, shift),
            VK_BACK | VK_DELETE => e.delete(vk == VK_BACK, ctrl),
            VK_A if cmd => e.select_all(),
            VK_C if cmd => e.copy(hwnd),
            VK_V if cmd => e.paste(hwnd),
            _ => {}
        }
        Reply::None
    }
}
