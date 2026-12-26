//! Befehle fuer das Fenster, das vor dem Oeffnen von Husch aktiv war.
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::BOOL,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Fit {
    Center,
    /// Anteil der Arbeitsflaeche in Prozent.
    Almost(i32),
}

impl Fit {
    /// Form fuer die Befehlszeile des Helfers
    pub fn arg(self) -> String {
        match self {
            Fit::Center => "center".into(),
            Fit::Almost(p) => p.to_string(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s == "center" {
            return Some(Fit::Center);
        }
        s.parse().ok().filter(|p| (50..=100).contains(p)).map(Fit::Almost)
    }
}

/// Meldung, wenn Windows das Verschieben wegen Adminrechten verbietet
/// Meldungen von `apply`; uebersetzt wird erst beim Anzeigen.
pub const NONE: &str = "Es ist kein passendes Fenster offen.";
pub const ADMIN: &str = "Dieses Programm läuft mit Adminrechten. Dafür braucht Husch den Fenster-Helfer.";
const GONE: &str = "Das Fenster gibt es nicht mehr.";
const HUNG: &str = "Das Programm reagiert gerade nicht.";
const UNREADABLE: &str = "Das Fenster lässt sich nicht lesen.";
const NO_MONITOR: &str = "Der Monitor lässt sich nicht lesen.";
const REFUSED: &str = "Windows hat das Verschieben abgelehnt.";
#[cfg(test)]
pub const TEXTS: [&str; 7] = [NONE, ADMIN, GONE, HUNG, UNREADABLE, NO_MONITOR, REFUSED];

pub fn suitable(h: HWND) -> bool {
    unsafe {
        if h.is_invalid() || !IsWindowVisible(h).as_bool() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        // Unsichtbar geparkte Store-Apps und Fenster auf anderen Desktops
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        if cloaked != 0 {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(h, &mut name) as usize;
        let name = String::from_utf16_lossy(&name[..n]);
        !is_shell(&name)
    }
}

/// Fensterklasse, die zu Desktop und Taskleiste gehoert
pub fn is_shell(class: &str) -> bool {
    matches!(
        class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow" | "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow"
    )
}

/// Aktives Fenster; ist es die Taskleiste oder der Desktop, das oberste normale Fenster.
pub fn previous() -> Option<HWND> {
    unsafe {
        let f = GetForegroundWindow();
        let root = GetAncestor(f, GA_ROOT);
        if suitable(root) {
            return Some(root);
        }
        let mut h = GetTopWindow(None).ok();
        while let Some(w) = h {
            if suitable(w) && !IsIconic(w).as_bool() {
                return Some(w);
            }
            h = GetWindow(w, GW_HWNDNEXT).ok();
        }
        None
    }
}

/// Neue sichtbare Lage innerhalb der Arbeitsflaeche `wa`.
fn place(cur: RECT, wa: RECT, fit: Fit) -> RECT {
    let (ww, wh) = (wa.right - wa.left, wa.bottom - wa.top);
    let (w, h) = match fit {
        Fit::Center => (cur.right - cur.left, cur.bottom - cur.top),
        Fit::Almost(p) => (ww * p / 100, wh * p / 100),
    };
    // Groessere Fenster beginnen oben links, damit die Titelleiste erreichbar bleibt.
    let l = wa.left + ((ww - w) / 2).max(0);
    let t = wa.top + ((wh - h) / 2).max(0);
    RECT { left: l, top: t, right: l + w, bottom: t + h }
}

/// Kleinster Schritt, der bei dieser Skalierung in ganze Bildpunkte UND ganze Einheiten der Programme passt,
/// bei 125 % zum Beispiel 5.
fn step(dpi: u32) -> i32 {
    let (mut a, mut b) = (dpi.max(1), 96);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    // Krumme eigene Skalierungen haetten riesige Schritte.
    Some((dpi / a) as i32).filter(|s| (1..=10).contains(s)).unwrap_or(1)
}

/// Naechste passende Kante, gerechnet ab dem Rand des Monitors. Browser und viele andere Programme merken
/// sich ihre Lage in ganzen Einheiten und kaemen sonst ein paar Bildpunkte groesser wieder.
fn snap(v: i32, origin: i32, step: i32) -> i32 {
    origin + (v - origin + step / 2).div_euclid(step) * step
}

pub fn apply(h: HWND, fit: Fit) -> Result<(), &'static str> {
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return Err(GONE);
        }
        if IsHungAppWindow(h).as_bool() {
            return Err(HUNG);
        }
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let (mut outer, mut seen) = (RECT::default(), RECT::default());
        if GetWindowRect(h, &mut outer).is_err() {
            return Err(UNREADABLE);
        }
        // Windows 11 hat unsichtbare Raender zum Anfassen. Ohne Ausgleich saesse
        // das Fenster einige Pixel daneben.
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as _, size).is_err() {
            seen = outer;
        }
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return Err(NO_MONITOR);
        }
        let resizable = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        let to = place(seen, mi.rcWork, if resizable { fit } else { Fit::Center });
        let (mut l, mut t) = (to.left - (seen.left - outer.left), to.top - (seen.top - outer.top));
        let (mut r, mut b) = (to.right + (outer.right - seen.right), to.bottom + (outer.bottom - seen.bottom));
        // Wer den ganzen Platz nimmt, soll auch genau am Rand anliegen.
        if to != mi.rcWork {
            let (m, s) = (mi.rcMonitor, step(GetDpiForWindow(h)));
            (l, t) = (snap(l, m.left, s), snap(t, m.top, s));
            (r, b) = (snap(r, m.left, s), snap(b, m.top, s));
        }
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if !resizable || fit == Fit::Center {
            flags |= SWP_NOSIZE;
        }
        // Das meldet Windows auch beim Ziehen mit der Maus. Der Explorer merkt sich seine Lage nur danach.
        let _ = SendNotifyMessageW(h, WM_ENTERSIZEMOVE, WPARAM(0), LPARAM(0));
        let done = SetWindowPos(h, None, l, t, r - l, b - t, flags);
        let _ = SendNotifyMessageW(h, WM_EXITSIZEMOVE, WPARAM(0), LPARAM(0));
        match done {
            Ok(()) => Ok(()),
            Err(e) if e.code() == E_ACCESSDENIED => Err(ADMIN),
            Err(_) => Err(REFUSED),
        }
    }
}

/// Gibt den Fokus an das vorherige Fenster zurueck.
pub fn focus(h: HWND) -> BOOL {
    unsafe { SetForegroundWindow(h) }
}

/// Zeigt ein eigenes Fenster und holt es nach vorn.
pub fn show_own(h: HWND) {
    unsafe {
        // Acrylic und Mica zeigt Windows nur bei aktiven Fenstern. Ohne das hier waere das Fenster
        // erst grau und wuerde fast 300 ms lang ueberblenden.
        DefWindowProcW(h, WM_NCACTIVATE, WPARAM(1), LPARAM(0));
        let _ = ShowWindow(h, SW_SHOW);
    }
    focus_own(h);
}

/// Holt ein eigenes Fenster sicher nach vorn. Ohne Fokus wuerde es Tasten verpassen und
/// beim Klick daneben offen bleiben. Windows erlaubt den Wechsel nur dem Programm mit der
/// letzten Eingabe; ein leeres Mausereignis (keine Bewegung, keine Taste) genuegt dafuer.
pub fn focus_own(h: HWND) {
    unsafe {
        let _ = SetForegroundWindow(h);
        if GetForegroundWindow() != h {
            let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
            SendInput(&[nothing], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }
    #[test]
    fn helper_arguments() {
        for f in [Fit::Center, Fit::Almost(50), Fit::Almost(100)] {
            assert!(Fit::parse(&f.arg()) == Some(f));
        }
        for bad in ["", "49", "101", "-90", "Center", "90 ", "9e1"] {
            assert!(Fit::parse(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn edges_fit_whole_units() {
        assert_eq!([96, 120, 144, 168, 192, 216, 106].map(step), [1, 5, 3, 7, 2, 9, 1]);
        assert_eq!((snap(69, 0, 5), snap(1319, 0, 5), snap(-8, 0, 5), snap(-1912, -1920, 5)), (70, 1320, -10, -1910));
    }
    /// Von Hand: HUSCH_FENSTER=<Nummer> HUSCH_FIT=90 cargo test real_window -- --ignored
    #[test]
    #[ignore]
    fn real_window() {
        let var = |n| std::env::var(n).unwrap();
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        apply(HWND(var("HUSCH_FENSTER").parse::<isize>().unwrap() as _), Fit::parse(&var("HUSCH_FIT")).unwrap()).unwrap();
    }
    #[test]
    fn placement() {
        let wa = r(2560, 0, 4480, 1040);
        assert_eq!(place(r(0, 0, 800, 600), wa, Fit::Center), r(3120, 220, 3920, 820));
        assert_eq!(place(r(0, 0, 1, 1), wa, Fit::Almost(90)), r(2656, 52, 4384, 988));
        // groesser als der Monitor: oben links anlegen
        assert_eq!(place(r(0, 0, 3000, 2000), wa, Fit::Center), r(2560, 0, 5560, 2000));
        // Monitor links vom Hauptmonitor hat negative Koordinaten
        assert_eq!(place(r(0, 0, 100, 100), r(-1000, 0, 0, 1000), Fit::Center), r(-550, 450, -450, 550));
    }
}
