//! Husch: schlanker Launcher fuer Windows 11.
#![windows_subsystem = "windows"]

mod edit;
mod gfx;
mod launcher;
mod theme;
mod tray;

use launcher::{Action, Item, Launcher, Next};
use std::cell::RefCell;
use theme::Theme;
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

const CLASS: PCWSTR = w!("HuschLauncher");
const M_TRAY: u32 = WM_APP + 1;
const M_HIDE: u32 = WM_APP + 2;
const M_THEME: u32 = WM_APP + 3;
const M_OPEN: u32 = WM_APP + 4;
const HK_OPEN: i32 = 1;

struct App {
    ui: Launcher,
    taskbar_created: u32,
}

thread_local! {
    // Alles laeuft in einem Thread. Trifft eine Nachricht ein, waehrend schon
    // eine bearbeitet wird, ist die App "geborgt" und Windows' Standard greift.
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

impl App {
    fn search(&mut self) -> Result<()> {
        let q = self.ui.edit.string().to_lowercase();
        let all = [("Husch beenden", '\u{E7E8}', Action::Quit)];
        let items = all
            .into_iter()
            .filter(|a| a.0.to_lowercase().contains(q.trim()))
            .map(|(t, glyph, action)| Item { section: "Befehle", title: t.into(), kind: "Befehl", glyph, action })
            .collect();
        self.ui.set_items(items)
    }

    fn open(&mut self) -> Result<()> {
        if self.ui.visible {
            return self.ui.hide(false);
        }
        self.ui.edit.set("");
        self.search()?;
        self.ui.show()
    }

    fn next(&mut self, n: Next) -> Result<()> {
        match n {
            Next::Nothing => Ok(()),
            Next::Search => self.search(),
            Next::Hide => self.ui.hide(false),
            Next::Run => {
                let Some(a) = self.ui.selected() else { return Ok(()) };
                self.ui.hide(true)?;
                match a {
                    Action::Quit => unsafe { PostMessageW(Some(self.ui.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) },
                }
            }
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let post = |m| unsafe {
        let _ = PostMessageW(Some(hwnd), m, WPARAM(0), LPARAM(0));
    };
    let y = (lp.0 >> 16) as i16 as i32;
    let r = match msg {
        // Kein Fensterrahmen: die ganze Flaeche gehoert uns.
        WM_NCCALCSIZE if wp.0 != 0 => return LRESULT(0),
        // Kein Ziehen am unsichtbaren Rand.
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        WM_ERASEBKGND => return LRESULT(1),
        // Windows schickt diese Nachrichten mitten in andere Aufrufe hinein, deshalb erst einreihen.
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 => {
            post(M_HIDE);
            None
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            post(M_THEME);
            None
        }
        M_HIDE => with(|a| if unsafe { GetForegroundWindow() } != hwnd { a.ui.hide(false) } else { Ok(()) }),
        M_THEME => with(|a| {
            let t = Theme::read();
            a.ui.set_theme(t)
        }),
        WM_HOTKEY if wp.0 as i32 == HK_OPEN => with(App::open),
        M_OPEN => with(|a| if a.ui.visible { Ok(()) } else { a.open() }),
        WM_CHAR => with(|a| {
            let n = a.ui.char(wp.0 as u16);
            a.next(n)
        }),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = VIRTUAL_KEY(wp.0 as u16);
            if msg == WM_SYSKEYDOWN && vk != VK_LEFT && vk != VK_RIGHT {
                None
            } else {
                with(|a| a.ui.key(vk).and_then(|n| a.next(n)))
            }
        }
        // Verhindert das Systemmenue auf Alt+Leertaste im eigenen Fenster.
        WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize => return LRESULT(0),
        WM_MOUSEMOVE => with(|a| a.ui.mouse_move(y)),
        WM_LBUTTONUP => with(|a| a.ui.click(y).and_then(|n| a.next(n))),
        WM_MOUSEWHEEL => with(|a| a.ui.wheel((wp.0 >> 16) as i16)),
        WM_TIMER => with(|a| a.ui.timer(wp.0)),
        M_TRAY => {
            match (lp.0 & 0xFFFF) as u32 {
                // NIN_SELECT (Klick) und NIN_KEYSELECT (Tastatur)
                0x400 | 0x401 => post(M_OPEN),
                WM_CONTEXTMENU => match tray::menu(hwnd) {
                    tray::OPEN => post(M_OPEN),
                    tray::QUIT => post(WM_CLOSE),
                    _ => {}
                },
                _ => {}
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            tray::remove(hwnd);
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {
            // Nach einem Neustart des Explorers muss das Tray-Icon neu angemeldet werden.
            if with(|a| a.taskbar_created == msg) == Some(true) {
                tray::add(hwnd, M_TRAY, "Husch");
            }
            None
        }
    };
    match r {
        Some(Err(e)) if device_lost(&e) => {
            // Grafiktreiber neu gestartet: Fenster-Oberflaeche frisch aufbauen.
            rebuild(hwnd);
            LRESULT(0)
        }
        Some(_) => LRESULT(0),
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Die alte Oberflaeche muss weg sein, bevor das Fenster eine neue bekommt.
fn rebuild(hwnd: HWND) {
    let Some(old) = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())) else { return };
    let (taskbar_created, hint) = (old.taskbar_created, old.ui.hint.clone());
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    drop(old);
    match Launcher::new(hwnd, Theme::read()) {
        Ok(mut ui) => {
            ui.hint = hint;
            APP.with(|a| *a.borrow_mut() = Some(App { ui, taskbar_created }));
        }
        Err(_) => unsafe { PostQuitMessage(1) },
    }
}

fn device_lost(e: &Error) -> bool {
    // DXGI_ERROR_DEVICE_REMOVED, _HUNG, _RESET, D2DERR_RECREATE_TARGET
    [0x887A0005u32, 0x887A0006, 0x887A0007, 0x8899000C].contains(&(e.code().0 as u32))
}

fn hotkeys(hwnd: HWND) -> &'static str {
    let reg = |m| unsafe { RegisterHotKey(Some(hwnd), HK_OPEN, m | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok() };
    if reg(MOD_ALT) {
        "Alt+Leertaste"
    } else if reg(MOD_CONTROL | MOD_ALT) {
        tray::notify(hwnd, "Alt+Leertaste ist belegt", "Husch öffnet sich stattdessen mit Strg+Alt+Leertaste.");
        "Strg+Alt+Leertaste"
    } else {
        tray::notify(hwnd, "Hotkey belegt", "Husch lässt sich über das Tray-Symbol öffnen.");
        "kein Hotkey frei"
    }
}

fn run() -> Result<()> {
    unsafe {
        // DLLs nur aus dem Windows-Ordner laden, nie aus dem Ordner der Exe.
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let _one = CreateMutexW(None, false, w!("Local\\HuschLauncherInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Laeuft schon: das vorhandene Fenster oeffnen und beenden.
            if let Ok(h) = FindWindowW(CLASS, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(h), M_OPEN, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Husch"),
            // Ohne WS_THICKFRAME zeigt DWM statt Acrylic nur eine einfarbige Flaeche.
            WS_POPUP | WS_THICKFRAME,
            0,
            0,
            750,
            474,
            None,
            None,
            Some(inst),
            None,
        )?;
        let ui = Launcher::new(hwnd, Theme::read())?;
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        APP.with(|a| *a.borrow_mut() = Some(App { ui, taskbar_created }));
        tray::add(hwnd, M_TRAY, "Husch");
        let key = hotkeys(hwnd);
        with(|a| a.ui.hint = format!("Husch  ·  {key}"));
        // Beim Autostart unsichtbar bleiben, beim Doppelklick sofort zeigen.
        if !std::env::args().any(|a| a == "--hidden") {
            PostMessageW(Some(hwnd), M_OPEN, WPARAM(0), LPARAM(0))?;
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        APP.with(|a| a.borrow_mut().take());
        Ok(())
    }
}

fn main() {
    if let Err(e) = run() {
        let t = HSTRING::from(format!("Husch konnte nicht starten.\n\n{e}"));
        unsafe {
            MessageBoxW(None, &t, w!("Husch"), MB_ICONERROR);
        }
    }
}
