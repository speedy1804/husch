//! Einstellungen als einfache Textdatei (`name = wert`) in %APPDATA%\Husch.
//! Unbekanntes oder Kaputtes wird durch den Standardwert ersetzt.
use crate::store;

const FILE: &str = "settings.ini";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Auto {
    Off,
    Times,
    Sun,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    /// Umschalttasten (MOD_*) und virtuelle Taste
    pub hotkey: (u32, u32),
    pub percent: i32,
    /// Beim Oeffnen nur das Suchfeld zeigen
    pub compact: bool,
    /// Angepinntes dann als Symbole im Suchfeld
    pub favorites: bool,
    pub auto: Auto,
    /// Minuten seit Mitternacht
    pub light_at: u32,
    pub dark_at: u32,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub wall_light: String,
    pub wall_dark: String,
    /// Zeitpunkt des letzten ausgefuehrten Wechsels (Unix-Sekunden)
    pub applied: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: (1, 0x20), // Alt+Leertaste
            percent: 90,
            compact: false,
            favorites: true,
            auto: Auto::Off,
            light_at: 7 * 60,
            dark_at: 19 * 60,
            lat: None,
            lon: None,
            wall_light: String::new(),
            wall_dark: String::new(),
            applied: 0,
        }
    }
}

pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once([':', '.'])?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn format_time(t: u32) -> String {
    format!("{:02}:{:02}", t / 60, t % 60)
}

/// Koordinate in Grad, mit Punkt oder Komma.
pub fn parse_coord(s: &str, max: f64) -> Option<f64> {
    let v: f64 = s.trim().trim_end_matches('°').replace(',', ".").parse().ok()?;
    (v.abs() <= max).then_some(v)
}

/// Erlaubt sind Tasten mit Strg, Alt oder Win (Umschalt allein wuerde normales Tippen stoeren).
pub fn valid_hotkey((m, vk): (u32, u32)) -> bool {
    m < 16 && m & 0b1011 != 0 && (8..255).contains(&vk) && !matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for l in text.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "hotkey" => {
                    let hk = v.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.trim().parse().ok()?)));
                    c.hotkey = hk.filter(|h| valid_hotkey(*h)).unwrap_or(c.hotkey);
                }
                "percent" => c.percent = v.parse().ok().filter(|p| (50..=100).contains(p)).unwrap_or(c.percent),
                "compact" => c.compact = v == "1",
                "favorites" => c.favorites = v != "0",
                "auto" => {
                    c.auto = match v {
                        "times" => Auto::Times,
                        "sun" => Auto::Sun,
                        _ => Auto::Off,
                    }
                }
                "light_at" => c.light_at = parse_time(v).unwrap_or(c.light_at),
                "dark_at" => c.dark_at = parse_time(v).unwrap_or(c.dark_at),
                "lat" => c.lat = parse_coord(v, 90.0),
                "lon" => c.lon = parse_coord(v, 180.0),
                "wall_light" => c.wall_light = v.into(),
                "wall_dark" => c.wall_dark = v.into(),
                "applied" => c.applied = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        c
    }

    fn text(&self) -> String {
        let auto = match self.auto {
            Auto::Off => "off",
            Auto::Times => "times",
            Auto::Sun => "sun",
        };
        let deg = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
        let path = |s: &str| s.replace(['\n', '\r'], "");
        format!(
            "hotkey = {},{}\npercent = {}\ncompact = {}\nfavorites = {}\nauto = {auto}\nlight_at = {}\ndark_at = {}\nlat = {}\nlon = {}\nwall_light = {}\nwall_dark = {}\napplied = {}\n",
            self.hotkey.0, self.hotkey.1, self.percent, self.compact as u8, self.favorites as u8, format_time(self.light_at), format_time(self.dark_at),
            deg(self.lat), deg(self.lon), path(&self.wall_light), path(&self.wall_dark), self.applied
        )
    }

    pub fn is_first_run() -> bool {
        !store::exists(FILE)
    }
    pub fn load() -> Self {
        Self::parse(&store::load(FILE))
    }
    pub fn save(&self) -> bool {
        store::save(FILE, &self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_garbage() {
        let c = Config {
            hotkey: (3, 0x43),
            compact: true,
            favorites: false,
            auto: Auto::Sun,
            lat: Some(-12.5),
            lon: Some(100.25),
            wall_dark: "D:\\Bilder\\a = b ü.jpg".into(),
            applied: 5,
            ..Default::default()
        };
        assert_eq!(Config::parse(&c.text()), c);
        let d = Config::parse("percent=900\nhotkey=0,65\nlat=91\nlight_at=25:00\nMuell\n=\nauto=xyz");
        assert_eq!(d, Config::default());
        assert_eq!(parse_coord("48,137", 90.0), Some(48.137));
        assert_eq!(parse_coord("NaN", 90.0), None);
        assert_eq!(parse_time("7:05"), Some(425));
    }
}
