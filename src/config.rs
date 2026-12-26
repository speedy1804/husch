//! Einstellungen als einfache Textdatei (`name = wert`) in %APPDATA%\Husch.
//! Unbekanntes oder Kaputtes wird durch den Standardwert ersetzt.
use crate::{actions::{GROUPS, Group}, lang::{LANGS, Lang}, names::{self, Name}, snippets::{self, Snippet}, store};

/// Transparenz, mit der Husch ausgeliefert wird
pub const GLASS: u32 = 50;
/// Eckenradius des Suchfensters, mit dem Husch ausgeliefert wird, und der groesste. Bei 30 ist
/// das Suchfeld im Kompakt-Modus links und rechts ein Halbkreis.
pub const ROUND: u32 = 20;
pub const ROUNDEST: u32 = 30;
/// Breite und Hoehe des Suchfensters, mit der Husch ausgeliefert wird
pub const SIZE: (u32, u32) = (750, 474);
pub const WIDE: std::ops::RangeInclusive<u32> = 600..=1600;
pub const HIGH: std::ops::RangeInclusive<u32> = 320..=1200;

const FILE: &str = "settings.ini";

/// Erste Zeile einer exportierten Datei, daran wird sie beim Import erkannt.
const HEADER: &str = "# Husch-Einstellungen";
/// Mehr Bytes kann ein Export nicht haben, auch mit den laengsten Snippets, Kuerzeln und Spielen.
pub const LARGEST: u64 = 1 << 20;
/// Gilt nur fuer dieses Geraet und wandert deshalb nicht mit: Ort, Bilder, letzter Wechsel.
const LOCAL: [&str; 5] = ["lat", "lon", "wall_light", "wall_dark", "applied"];

fn shared(line: &str) -> bool {
    line.split_once('=').is_some_and(|(k, _)| !LOCAL.contains(&k.trim()))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Auto {
    Off,
    Times,
    Sun,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub lang: Lang,
    /// Umschalttasten (MOD_*) und virtuelle Taste
    pub hotkey: (u32, u32),
    pub percent: i32,
    /// Beim Oeffnen nur das Suchfeld zeigen
    pub compact: bool,
    /// Angepinntes dann als Symbole im Suchfeld
    pub favorites: bool,
    /// Transparenz des Suchfensters in Prozent, 0 = deckend
    pub glass: u32,
    /// Eigene Akzentfarbe, `None` = die von Windows
    pub accent: Option<u32>,
    /// Eckenradius des Suchfensters, 0 = eckig
    pub round: u32,
    /// Breite und Hoehe des Suchfensters
    pub size: (u32, u32),
    /// Kuerzel, das im Suchfeld die Dateisuche oeffnet
    pub file_key: String,
    /// Wort, das mit der Leertaste die Seite zum Beenden von Programmen oeffnet
    pub kill_key: String,
    /// Sofort oeffnen statt erst nach der Leertaste
    pub file_now: bool,
    /// So viele Sekunden nach dem Schliessen geht es in der Dateisuche weiter, 0 = nie
    pub resume: u32,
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
    pub snippets: Vec<Snippet>,
    /// Eigene Namen fuer Programme und Befehle
    pub names: Vec<Name>,
    /// Kopierten Text merken
    pub clips: bool,
    /// So viele Tage, 0 = nur bis Husch beendet wird
    pub clip_days: u32,
    /// Eigener Hotkey fuer den Verlauf, (0, 0) = keiner
    pub clip_key: (u32, u32),
    /// Spiele aus Steam, Epic und anderen Launchern von allein erkennen
    pub games: bool,
    /// Fragen nach Kursen im Browser oeffnen
    pub quotes: bool,
    /// Im Web suchen, wenn Husch nichts findet
    pub web: bool,
    /// Eigener Hotkey fuer die Seite "Spiele"
    pub games_key: (u32, u32),
    /// Aktionen der Programme zeigen, je Gruppe
    pub acts: [bool; GROUPS.len()],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: Lang::Auto,
            hotkey: (1, 0x20), // Alt+Leertaste
            percent: 90,
            compact: false,
            favorites: true,
            glass: GLASS,
            round: ROUND,
            accent: None,
            size: SIZE,
            file_key: "'".into(),
            kill_key: "kill".into(),
            file_now: false,
            resume: 60,
            auto: Auto::Off,
            light_at: 7 * 60,
            dark_at: 19 * 60,
            lat: None,
            lon: None,
            wall_light: String::new(),
            wall_dark: String::new(),
            applied: 0,
            snippets: Vec::new(),
            names: Vec::new(),
            clips: true,
            clip_days: 7,
            clip_key: (0, 0),
            games: true,
            quotes: true,
            web: true,
            games_key: (0, 0),
            acts: [true; GROUPS.len()],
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

pub fn parse_resume(s: &str) -> Option<u32> {
    s.trim().parse().ok().filter(|s| *s <= 120)
}

/// "#3B82F6" oder kurz "#38f"
pub fn parse_color(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    if !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(n),
        3 => Some((n >> 8) * 0x110000 + (n >> 4 & 15) * 0x1100 + (n & 15) * 0x11),
        _ => None,
    }
}

pub fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

pub fn parse_round(s: &str) -> Option<u32> {
    let s = s.trim();
    s.strip_suffix("px").unwrap_or(s).trim_end().parse().ok().filter(|p| *p <= ROUNDEST)
}

pub fn parse_glass(s: &str) -> Option<u32> {
    s.trim().trim_end_matches('%').trim_end().parse().ok().filter(|p| *p <= 100)
}

/// "900 x 600", auch mit × oder nur einem Leerzeichen
pub fn parse_size(s: &str) -> Option<(u32, u32)> {
    let mut n = s.split(|c: char| c.is_whitespace() || "xX×*,".contains(c)).filter(|p| !p.is_empty()).map(|p| p.parse().ok());
    let size = (n.next()??, n.next()??);
    (n.next().is_none() && WIDE.contains(&size.0) && HIGH.contains(&size.1)).then_some(size)
}

pub fn parse_days(s: &str) -> Option<u32> {
    s.trim().parse().ok().filter(|d| *d <= 90)
}

/// Kurz und ohne Leerzeichen, denn die Leertaste schliesst das Kuerzel ab.
pub fn valid_key(s: &str) -> bool {
    (1..=5).contains(&s.chars().count()) && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Was hinter dem Kuerzel steht, Gross- und Kleinschreibung egal
fn after<'a>(key: &str, text: &'a str) -> Option<&'a str> {
    // Das typografische Apostroph zaehlt wie das gerade.
    let same = |a: char, b: char| a == b || (a == '’' && b == '\'');
    let mut rest = text.chars();
    for k in crate::index::lower(key).chars() {
        let c = rest.next()?;
        if !same(crate::index::lower(c.encode_utf8(&mut [0; 4])).chars().next()?, k) {
            return None;
        }
    }
    Some(rest.as_str())
}

impl Config {
    pub fn shows(&self, g: Group) -> bool {
        self.acts[g as usize]
    }

    /// Nimmt eine Kombination allen weg, die sie bisher hatten. Die neue Zuordnung gewinnt.
    pub fn free(&mut self, hk: (u32, u32)) {
        for k in self.snippets.iter_mut().map(|s| &mut s.hotkey).chain([&mut self.clip_key, &mut self.games_key]) {
            if *k == hk {
                *k = (0, 0);
            }
        }
    }

    /// Text hinter dem Kuerzel, wenn die Eingabe damit die Dateisuche oeffnet.
    pub fn file_search<'a>(&self, text: &'a str) -> Option<&'a str> {
        let rest = after(&self.file_key, text)?;
        if self.file_now { Some(rest) } else { rest.strip_prefix(' ') }
    }

    /// Dasselbe fuer die Seite zum Beenden: "kill discord"
    pub fn kill_search<'a>(&self, text: &'a str) -> Option<&'a str> {
        after(&self.kill_key, text)?.strip_prefix(' ')
    }

    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        let keys = |v: &str| {
            let hk = v.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
            hk.filter(|h| valid_hotkey(*h))
        };
        for l in text.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "hotkey" => c.hotkey = keys(v).unwrap_or(c.hotkey),
                "language" => c.lang = LANGS.iter().find(|l| l.1 == v).map_or(Lang::Auto, |l| l.0),
                "clips" => c.clips = v != "0",
                "clip_days" => c.clip_days = parse_days(v).unwrap_or(c.clip_days),
                "clip_key" => c.clip_key = keys(v).unwrap_or((0, 0)),
                "games" => c.games = v != "0",
                "quotes" => c.quotes = v != "0",
                "web" => c.web = v != "0",
                "games_key" => c.games_key = keys(v).unwrap_or((0, 0)),
                "actions_off" => {
                    let off: Vec<&str> = v.split(',').map(str::trim).collect();
                    c.acts = GROUPS.map(|g| !off.contains(&g.1));
                }
                "percent" => c.percent = v.parse().ok().filter(|p| (50..=100).contains(p)).unwrap_or(c.percent),
                "compact" => c.compact = v == "1",
                "favorites" => c.favorites = v != "0",
                "accent" => c.accent = parse_color(v),
                "round" => c.round = parse_round(v).unwrap_or(c.round),
                "glass" => c.glass = parse_glass(v).unwrap_or(c.glass),
                "size" => c.size = parse_size(v).unwrap_or(c.size),
                "file_key" if valid_key(v) => c.file_key = v.into(),
                "kill_key" if valid_key(v) => c.kill_key = v.into(),
                "file_now" => c.file_now = v == "1",
                "resume" => c.resume = parse_resume(v).unwrap_or(c.resume),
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
                "snippet" if c.snippets.len() < snippets::MAX => c.snippets.extend(Snippet::parse(v)),
                "name" if c.names.len() < names::MAX => c.names.extend(Name::parse(v)),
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
        let off: Vec<&str> = GROUPS.iter().filter(|g| !self.shows(g.0)).map(|g| g.1).collect();
        let lang = LANGS.iter().find(|l| l.0 == self.lang).map_or("auto", |l| l.1);
        let deg = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
        let path = |s: &str| s.replace(['\n', '\r'], "");
        let snippets: String =
            self.snippets.iter().filter(|s| !s.is_empty()).map(|s| format!("snippet = {}\n", s.line())).collect();
        let names: String = self.names.iter().filter(|n| !n.own.is_empty()).map(|n| format!("name = {}\n", n.line())).collect();
        format!(
            "language = {lang}\nhotkey = {},{}\npercent = {}\ncompact = {}\nfavorites = {}\nglass = {}\nround = {}\naccent = {}\nsize = {}x{}\nfile_key = {}\nkill_key = {}\nfile_now = {}\nresume = {}\nauto = {auto}\nlight_at = {}\ndark_at = {}\nlat = {}\nlon = {}\nwall_light = {}\nwall_dark = {}\napplied = {}\nclips = {}\nclip_days = {}\nclip_key = {},{}\ngames = {}\ngames_key = {},{}\nquotes = {}\nweb = {}\nactions_off = {}\n{snippets}{names}",
            self.hotkey.0, self.hotkey.1, self.percent, self.compact as u8, self.favorites as u8, self.glass, self.round, self.accent.map(hex).unwrap_or_default(), self.size.0, self.size.1, self.file_key, self.kill_key, self.file_now as u8, self.resume, format_time(self.light_at), format_time(self.dark_at),
            deg(self.lat), deg(self.lon), path(&self.wall_light), path(&self.wall_dark), self.applied,
            self.clips as u8, self.clip_days, self.clip_key.0, self.clip_key.1, self.games as u8, self.games_key.0, self.games_key.1, self.quotes as u8, self.web as u8, off.join(",")
        )
    }

    /// Text zum Mitnehmen auf ein anderes Geraet. `games`: eigene Markierungen
    pub fn export<'a>(&self, pins: impl Iterator<Item = &'a str>, games: impl Iterator<Item = String>) -> String {
        let mut s = format!("{HEADER}\n");
        let text = self.text();
        let pins = pins.map(|p| format!("pin = {p}"));
        for l in text.lines().filter(|l| shared(l)).map(String::from).chain(pins).chain(games.map(|g| format!("game = {g}"))) {
            s += &l;
            s.push('\n');
        }
        s
    }

    /// Uebernimmt eine exportierte Datei, `None` = das ist keine. Was fehlt oder
    /// ungueltig ist, bleibt wie es war. Dazu Angepinntes und als Spiel Markiertes.
    pub fn import(&self, text: &str) -> Option<(Self, Vec<String>, Vec<String>)> {
        let mut lines = text.trim_start_matches('\u{FEFF}').lines();
        if lines.next()?.trim() != HEADER {
            return None;
        }
        let lines: Vec<&str> = lines.filter(|l| shared(l)).collect();
        // Bringt die Datei Textbausteine oder Namen mit, ersetzen sie die eigenen.
        let brings = |key: &str| lines.iter().any(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key));
        let mut own = self.clone();
        if brings("snippet") {
            own.snippets.clear();
        }
        if brings("name") {
            own.names.clear();
        }
        let (mut all, mut pins, mut games) = (own.text(), Vec::new(), Vec::new());
        for l in lines {
            match l.split_once('=') {
                Some((k, v)) if k.trim() == "pin" => pins.push(v.trim().into()),
                Some((k, v)) if k.trim() == "game" => games.push(v.trim().into()),
                _ => {
                    all += l;
                    all.push('\n');
                }
            }
        }
        Some((Self::parse(&all), pins, games))
    }

    /// Stand vor einem Import, falls man zurueck moechte.
    pub fn backup(text: &str) -> bool {
        store::save("vor-import.ini", text)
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
    fn export_and_import() {
        let there = Config { percent: 80, compact: true, file_key: "=".into(), auto: Auto::Sun, lat: Some(1.0), lon: Some(2.0), wall_dark: "C:\\a.jpg".into(), applied: 5, names: vec![Name::new("a=b!App", "A", "DC")], ..Default::default() };
        let text = there.export(["husch:center", "a=b!App"].into_iter(), ["+a=b\tA".to_string()].into_iter());
        assert!(!text.contains("a.jpg") && !text.contains("lat") && !text.contains("applied"), "{text}");
        let here = Config { lat: Some(9.0), wall_light: "D:\\b.png".into(), applied: 7, percent: 70, names: vec![Name::new("x", "X", "weg")], ..Default::default() };
        let (new, pins, games) = here.import(&format!("\u{FEFF}{}", text.replace('\n', "\r\n"))).unwrap();
        let want = Config { lat: Some(9.0), lon: None, wall_light: "D:\\b.png".into(), wall_dark: String::new(), applied: 7, ..there };
        assert_eq!(games, ["+a=b\tA"]);
        assert_eq!((new, pins), (want, vec!["husch:center".to_string(), "a=b!App".to_string()]));
        // Fremde Dateien ablehnen, Unsinn und Oertliches ueberspringen
        assert!(here.import("").is_none() && here.import("percent = 80").is_none());
        let (same, pins, _) = here.import(&format!("{HEADER}\npercent = 900\nhotkey = 0,65\nlat = 3\nwall_light = x\nMuell")).unwrap();
        assert!(same == here && pins.is_empty());
    }
    /// Alle Felder stehen hier einzeln: Kommt eine Einstellung dazu, faellt sie beim Uebersetzen auf.
    #[test]
    fn everything_travels() {
        let full = Config {
            lang: Lang::En,
            hotkey: (3, 0x43),
            percent: 80,
            compact: true,
            favorites: false,
            glass: 70,
            accent: Some(0x12AB34),
            round: 12,
            size: (900, 600),
            file_key: "=ß".into(),
            kill_key: "weg".into(),
            file_now: true,
            resume: 30,
            auto: Auto::Times,
            light_at: 400,
            dark_at: 1300,
            lat: None,
            lon: None,
            wall_light: String::new(),
            wall_dark: String::new(),
            applied: 0,
            snippets: (0..snippets::MAX).map(|i| Snippet { hotkey: (1, 0x70 + i as u32 % 12), name: format!("{i} {}", "€".repeat(250)), text: "€\n".repeat(500) }).collect(),
            names: (0..names::MAX).map(|i| Name::new(&format!("{i}{}", "ü".repeat(260)), &"T".repeat(100), &format!("K{i}"))).collect(),
            clips: false,
            clip_days: 3,
            clip_key: (1, 0x56),
            games: false,
            quotes: false,
            web: false,
            games_key: (1, 0x47),
            acts: [true, false, true, true, true, false],
        };
        let (d, changed) = (Config::default().text(), full.text());
        for l in d.lines().filter(|l| shared(l)) {
            assert!(!changed.lines().any(|x| x == l), "noch wie ausgeliefert, sagt also nichts aus: {l}");
        }
        let pins = ["husch:center", "text:A = b\\s", "act:word-new", "a!App"];
        let games: Vec<String> = (0..300).map(|i| format!("-{i}{}\tSpiel = {i}", "x".repeat(260))).collect();
        let text = full.export(pins.into_iter(), games.iter().cloned());
        assert!(text.len() > 65536 && (text.len() as u64) < LARGEST, "{}", text.len());
        let (new, p, g) = Config::default().import(&text).unwrap();
        assert!(new == full && p == pins && g == games);
    }
    #[test]
    fn snippets_travel() {
        let s = |t: &str| Snippet { hotkey: (6, 69), name: "N".into(), text: t.into() };
        let there = Config { snippets: vec![s("a = b\nc "), Snippet::default(), s("2")], ..Default::default() };
        assert_eq!(Config::parse(&there.text()).snippets, [s("a = b\nc "), s("2")]);
        let here = Config { snippets: vec![s("alt")], ..Default::default() };
        let get = |t: String| here.import(&t).unwrap().0.snippets;
        assert_eq!(get(there.export([].into_iter(), [].into_iter())), [s("a = b\nc "), s("2")]);
        assert_eq!(get(Config::default().export([].into_iter(), [].into_iter())), [s("alt")]);
        let many = "snippet = 0,0\ta\tb\n".repeat(99);
        assert_eq!(Config::parse(&many).snippets.len(), snippets::MAX);
    }
    #[test]
    fn file_shortcut() {
        let mut c = Config::default();
        assert_eq!(c.file_search("' "), Some(""));
        assert_eq!(c.file_search("’ abc"), Some("abc"));
        assert_eq!((c.file_search("'"), c.file_search("'a"), c.file_search("a ' ")), (None, None, None));
        c.file_now = true;
        assert_eq!((c.file_search("'"), c.file_search("'a"), c.file_search("")), (Some(""), Some("a"), None));
        (c.file_key, c.file_now) = ("Äf".into(), false);
        assert_eq!((c.file_search("äF x"), c.file_search("äfx")), (Some("x"), None));
        assert_eq!((c.kill_search("Kill disc"), c.kill_search("kill"), c.kill_search("killer x")), (Some("disc"), None, None));
        assert!(valid_key("ß") && !valid_key("") && !valid_key("a b") && !valid_key("123456"));
        assert_eq!(Config::parse("file_key = \n").file_key, "'");
    }
    #[test]
    fn roundtrip_and_garbage() {
        let c = Config {
            hotkey: (3, 0x43),
            compact: true,
            favorites: false,
            glass: 0,
            round: 0,
            accent: Some(0x00FF1A),
            size: (900, 600),
            file_key: "=ß".into(),
            kill_key: "weg".into(),
            file_now: true,
            resume: 0,
            auto: Auto::Sun,
            lat: Some(-12.5),
            lon: Some(100.25),
            wall_dark: "D:\\Bilder\\a = b ü.jpg".into(),
            applied: 5,
            clips: false,
            clip_days: 0,
            clip_key: (1, 0x56),
            games: false,
            quotes: false,
            web: false,
            games_key: (1, 0x47),
            acts: [true, false, true, true, true, false],
            ..Default::default()
        };
        assert_eq!(Config::parse(&c.text()), c);
        let d = Config::parse("percent=900\nsize=100x100\nglass=101\nround=31\naccent=#12\nresume=121\nclip_days=91\nclip_key=4,65\nhotkey=0,65\nlat=91\nlight_at=25:00\nMuell\n=\nauto=xyz");
        assert_eq!(d, Config::default());
        assert_eq!(parse_coord("48,137", 90.0), Some(48.137));
        assert_eq!(parse_coord("NaN", 90.0), None);
        assert_eq!(parse_time("7:05"), Some(425));
        assert_eq!([parse_size("900 x 600"), parse_size("900×600"), parse_size("900 600"), parse_size("900"), parse_size("9000x600"), parse_size("900x600x3")], [Some((900, 600)), Some((900, 600)), Some((900, 600)), None, None, None]);
        assert_eq!([parse_color("#3b82F6"), parse_color("38f"), parse_color("#38ff"), parse_color("rot"), parse_color("+12345"), parse_color("")], [Some(0x3B82F6), Some(0x3388FF), None, None, None, None]);
        assert_eq!((parse_round("12"), parse_round("30 px"), parse_round("31"), parse_round("-1")), (Some(12), Some(30), None, None));
        assert_eq!((parse_glass("30 %"), parse_glass("100"), parse_glass("101"), parse_glass("-1")), (Some(30), Some(100), None, None));
    }
    #[test]
    fn language() {
        assert_eq!(Config::parse("").lang, Lang::Auto);
        assert_eq!(Config::parse("language = klingonisch").lang, Lang::Auto);
        for (l, ..) in LANGS {
            let c = Config { lang: l, ..Default::default() };
            assert_eq!(Config::parse(&c.text()).lang, l);
        }
    }
}
