//! Farben und Anzeige-Einstellungen, wie Windows sie vorgibt.
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Direct2D::Common::D2D1_COLOR_F,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    pub accent: D2D1_COLOR_F,
}

pub const fn rgba(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 255) as f32 / 255.0,
        g: ((rgb >> 8) & 255) as f32 / 255.0,
        b: (rgb & 255) as f32 / 255.0,
        a,
    }
}

pub fn read_dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n))
    };
    (r == ERROR_SUCCESS).then_some(v)
}

/// Akzentfarbe: Windows legt acht Abstufungen ab. Im Dark Mode ist eine
/// hellere, im Light Mode eine dunklere Stufe gut lesbar.
fn accent(dark: bool) -> D2D1_COLOR_F {
    let (mut p, mut n) = ([0u8; 32], 32u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(p.as_mut_ptr() as _),
            Some(&mut n),
        )
    };
    if r != ERROR_SUCCESS || n < 32 {
        return if dark { rgba(0x4CC2FF, 1.0) } else { rgba(0x005FB8, 1.0) };
    }
    let i = if dark { 4 } else { 16 };
    rgba(u32::from_be_bytes([0, p[i], p[i + 1], p[i + 2]]), 1.0)
}

impl Theme {
    pub fn read() -> Self {
        let dark = read_dword(PERSONALIZE, w!("AppsUseLightTheme")) == Some(0);
        let mut anim = BOOL(1);
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut anim as *mut _ as _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        Self {
            dark,
            transparency: read_dword(PERSONALIZE, w!("EnableTransparency")) != Some(0),
            animations: anim.as_bool(),
            accent: accent(dark),
        }
    }
    fn pick(&self, dark: D2D1_COLOR_F, light: D2D1_COLOR_F) -> D2D1_COLOR_F {
        if self.dark { dark } else { light }
    }
    pub fn text(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0xFFFFFF, 1.0), rgba(0x000000, 0.90))
    }
    pub fn text2(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0xFFFFFF, 0.70), rgba(0x000000, 0.62))
    }
    pub fn text3(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0xFFFFFF, 0.54), rgba(0x000000, 0.50))
    }
    pub fn line(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0xFFFFFF, 0.09), rgba(0x000000, 0.09))
    }
    pub fn select(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0xFFFFFF, 0.10), rgba(0x000000, 0.07))
    }
    pub fn key(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0xFFFFFF, 0.10), rgba(0x000000, 0.07))
    }
    /// Deckender Grund der Aktionsliste, denn darunter steht Text.
    pub fn panel(&self) -> D2D1_COLOR_F {
        self.pick(rgba(0x2C2C2E, 1.0), rgba(0xFBFBFC, 1.0))
    }
    /// Hintergrund: mit Acrylic nur ein Hauch fuer mehr Kontrast, sonst deckend.
    pub fn back(&self) -> D2D1_COLOR_F {
        if self.transparency {
            self.pick(rgba(0x1C1C1C, 0.35), rgba(0xFFFFFF, 0.65))
        } else {
            self.pick(rgba(0x262626, 1.0), rgba(0xF6F6F6, 1.0))
        }
    }
}

/// Schaltet Windows um. Laeuft im Hilfsprozess, weil das Benachrichtigen aller
/// Programme und das Setzen des Bildes dauern koennen.
pub fn switch(dark: bool, wallpaper: &str) -> Result<()> {
    unsafe {
        if !wallpaper.is_empty() {
            let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            let old = d.GetWallpaper(None).map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                s
            });
            if !old.is_ok_and(|o| o.eq_ignore_ascii_case(wallpaper)) {
                d.SetWallpaper(None, &HSTRING::from(wallpaper))?;
            }
        }
        let light = !dark as u32;
        let names = [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")];
        if names.iter().all(|n| read_dword(PERSONALIZE, *n) == Some(light)) {
            return Ok(());
        }
        for n in names {
            let r = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, n, REG_DWORD.0, Some(&light as *const _ as _), 4);
            if r != ERROR_SUCCESS {
                return Err(r.to_hresult().into());
            }
        }
        // Allen Programmen Bescheid geben; wer nicht antwortet, wird uebersprungen.
        let area = w!("ImmersiveColorSet");
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(area.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            500,
            None,
        );
    }
    Ok(())
}
