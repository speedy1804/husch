//! Symbol im Infobereich der Taskleiste.
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub const OPEN: usize = 1;
pub const QUIT: usize = 2;
pub const SETTINGS: usize = 3;

pub fn put(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    dst.fill(0);
    for (d, c) in dst[..n].iter_mut().zip(s.encode_utf16()) {
        *d = c;
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

pub fn add(hwnd: HWND, msg: u32, tip: &str) {
    unsafe {
        let mut d = data(hwnd);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = msg;
        put(&mut d.szTip, tip);
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let size = GetSystemMetrics(SM_CXSMICON);
        if let Ok(i) = LoadImageW(Some(inst.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_SHARED) {
            d.hIcon = HICON(i.0);
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
    }
}

pub fn notify(hwnd: HWND, title: &str, text: &str) {
    let mut d = data(hwnd);
    d.uFlags = NIF_INFO;
    put(&mut d.szInfoTitle, title);
    put(&mut d.szInfo, text);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

pub fn remove(hwnd: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
    }
}

/// Zeigt das Menue und liefert die gewaehlte Nummer (0 = nichts).
pub fn menu(hwnd: HWND) -> usize {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        let _ = AppendMenuW(m, MF_STRING, OPEN, w!("Husch öffnen"));
        let _ = AppendMenuW(m, MF_STRING, SETTINGS, w!("Einstellungen"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, QUIT, w!("Beenden"));
        let _ = SetMenuDefaultItem(m, OPEN as u32, 0);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Noetig, damit sich das Menue beim Klick daneben wieder schliesst.
        let _ = SetForegroundWindow(hwnd);
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(m);
        r.0 as usize
    }
}
