//! Farben und Anzeige-Einstellungen, wie Windows sie vorgibt.
use crate::anim::mix;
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

/// Farben zur Auswahl; daneben geht jede andere als Hex-Wert.
pub const COLORS: [(&str, u32); 8] = [
    ("Blau", 0x3B82F6),
    ("Violett", 0x8B5CF6),
    ("Pink", 0xEC4899),
    ("Rot", 0xEF4444),
    ("Orange", 0xF97316),
    ("Gelb", 0xEAB308),
    ("Grün", 0x22C55E),
    ("Grau", 0x8E8E93),
];

/// Helligkeit nach WCAG, 0 bis 1
fn light(c: D2D1_COLOR_F) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
}

/// Eine selbst gewaehlte Farbe, falls noetig so weit aufgehellt oder abgedunkelt, dass sie sich
/// vom Fenster abhebt und Zeichen darauf lesbar sind (Kontrast mindestens 3 zu 1).
pub fn seen(dark: bool, rgb: u32) -> D2D1_COLOR_F {
    let (c, to, back) = (rgba(rgb, 1.0), rgba(if dark { 0xFFFFFF } else { 0 }, 1.0), light(rgba(if dark { 0x2B2B2B } else { 0xF6F6F6 }, 1.0)));
    (0..=20).map(|i| mix(c, to, i as f32 / 20.0)).find(|c| {
        let l = light(*c);
        (l.max(back) + 0.05) / (l.min(back) + 0.05) >= 3.0 && (l > back) == dark
    }).unwrap_or(to)
}

/// Eigene Akzentfarbe oder, ohne eine, die von Windows
pub fn accent(dark: bool, own: Option<u32>) -> D2D1_COLOR_F {
    own.map_or_else(|| windows_accent(dark), |c| seen(dark, c))
}

/// Akzentfarbe: Windows legt acht Abstufungen ab. Im Dark Mode ist eine
/// hellere, im Light Mode eine dunklere Stufe gut lesbar.
fn windows_accent(dark: bool) -> D2D1_COLOR_F {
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
    /// `own`: eigene Akzentfarbe
    pub fn read(own: Option<u32>) -> Self {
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
            accent: accent(dark, own),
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
    /// Hintergrund ueber dem Acrylic von Windows. `glass` in Prozent: 0 = deckend, 50 = ein
    /// Hauch Farbe fuer mehr Kontrast, 100 = nur noch das Acrylic selbst.
    pub fn back(&self, glass: u32) -> D2D1_COLOR_F {
        let solid = self.pick(rgba(0x262626, 1.0), rgba(0xF6F6F6, 1.0));
        if !self.transparency {
            return solid;
        }
        let tint = self.pick(rgba(0x0A0A0A, 0.35), rgba(0xF9F9F9, 0.82));
        let g = glass.min(100) as f32 / 50.0;
        if g >= 1.0 {
            return D2D1_COLOR_F { a: tint.a * (2.0 - g), ..tint };
        }
        // Zwischen den fertigen Bildern ueberblenden, sonst waere die Mitte dunkler als beide Enden.
        let a = 1.0 - g + g * tint.a;
        D2D1_COLOR_F { a, ..mix(solid, tint, g * tint.a / a) }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accents_stay_visible() {
        for c in COLORS.map(|c| c.1).into_iter().chain([0, 0xFFFFFF, 0x202020, 0x0000FF, 0xFFFF00]) {
            assert!(light(seen(true, c)) > 0.17 && light(seen(false, c)) < 0.275, "{c:06X}");
        }
        // Was passt, bleibt genau so.
        assert_eq!(accent(true, Some(0x3B82F6)), rgba(0x3B82F6, 1.0));
        assert_eq!(accent(false, None), windows_accent(false));
    }
    #[test]
    fn glass_steps() {
        for dark in [true, false] {
            let t = Theme { dark, transparency: true, animations: true, accent: rgba(0, 1.0) };
            let a: Vec<f32> = (0..=100).map(|g| t.back(g).a).collect();
            assert!(a[0] == 1.0 && a[100] == 0.0 && a.windows(2).all(|w| w[1] < w[0]), "{a:?}");
            assert_eq!(a[50], if dark { 0.35 } else { 0.82 });
            assert_eq!(Theme { transparency: false, ..t }.back(100).a, 1.0);
        }
    }
}
