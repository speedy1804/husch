//! Spiele aus Steam, Epic und anderen Launchern, dazu was selbst als Spiel markiert wurde.
//!
//! Gelesen werden nur Dateien und Registry-Eintraege, die die Launcher auf diesem PC ablegen.
//! Das Einlesen laeuft im Hilfsprozess, die Markierungen (`Marks`) im Hauptprogramm.
use crate::{search::normalize, store};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{Data::Json::JsonObject, Win32::{Foundation::*, System::Registry::*}, core::*};

/// Kennzeichnet Eintraege, die nicht im Startmenue stehen. Dahinter steht, was gestartet wird.
pub const OWN: &str = "G|";

/// Was in der rechten Spalte steht
pub const SOURCES: [&str; 12] = [
    "Steam", "Epic Games", "GOG", "Ubisoft", "Riot Games", "Rockstar Games", "Electronic Arts", "Blizzard Entertainment", "Google Play",
    "Minecraft", "Roblox", "Xbox",
];

/// Ein installiertes Spiel. `id` ist leer, wenn es sich nur ueber das Startmenue starten laesst.
#[derive(Debug)]
pub struct Game {
    id: String,
    name: String,
    source: &'static str,
    icon: String,
}

/// Name zum Vergleichen: "PUBG: BATTLEGROUNDS" und "PUBG BATTLEGROUNDS" sind dasselbe.
fn plain(name: &str) -> String {
    normalize(name).into_iter().filter(|c| c.is_alphanumeric()).collect()
}

/// Unterschluessel der Registry
fn keys(root: HKEY, path: &str) -> Vec<String> {
    let mut v = Vec::new();
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut h) != ERROR_SUCCESS {
            return v;
        }
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut n = buf.len() as u32;
            let r = RegEnumKeyExW(h, i, Some(PWSTR(buf.as_mut_ptr())), &mut n, None, None, None, None);
            if r != ERROR_SUCCESS {
                break;
            }
            v.push(String::from_utf16_lossy(&buf[..n as usize]));
        }
        let _ = RegCloseKey(h);
    }
    v
}

pub fn value(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut n = size_of_val(&buf) as u32;
    let r = unsafe {
        let (path, name) = (HSTRING::from(path), HSTRING::from(name));
        RegGetValueW(root, &path, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut n))
    };
    let text = String::from_utf16_lossy(&buf[..(n as usize / 2).min(buf.len())]);
    let text = text.trim_end_matches('\0').trim();
    (r == ERROR_SUCCESS && !text.is_empty()).then(|| text.into())
}

/// Pfad aus Angaben wie `"C:\a\b.exe",0`
fn file(s: &str) -> String {
    let s = s.trim();
    let s = match s.strip_prefix('"') {
        Some(r) => r.split('"').next().unwrap_or(r),
        None => s.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).map_or(s, |x| x.0),
    };
    s.replace('/', "\\")
}

/// Netzlaufwerke bleiben aussen vor, das waere ein Zugriff ins Netz.
fn there(path: &str) -> bool {
    !path.starts_with("\\\\") && Path::new(path).is_file()
}

/// Eintrag unter "Installierte Apps"
struct Entry {
    key: String,
    name: String,
    publisher: String,
    icon: String,
}

fn installed() -> Vec<Entry> {
    let mut v = Vec::new();
    for (root, path) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
    ] {
        for key in keys(root, path) {
            let at = format!("{path}\\{key}");
            let get = |n| value(root, &at, n).unwrap_or_default();
            let name = get("DisplayName");
            if !name.is_empty() {
                v.push(Entry { name, publisher: get("Publisher"), icon: file(&get("DisplayIcon")), key });
            }
        }
    }
    v
}

/// Alle Texte in Anfuehrungszeichen aus den Dateien von Steam, Schluessel und Werte nacheinander
fn quoted(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut c = text.chars();
    while c.by_ref().any(|c| c == '"') {
        let mut s = String::new();
        while let Some(x) = c.next() {
            match x {
                '"' => break,
                '\\' => s.extend(c.next()),
                x => s.push(x),
            }
        }
        v.push(s);
    }
    v
}

fn after<'a>(all: &'a [String], key: &str) -> Option<&'a str> {
    all.iter().position(|s| s == key).and_then(|i| all.get(i + 1)).map(String::as_str)
}

/// Nummer und Name eines installierten Spiels aus seiner `appmanifest_….acf`
fn manifest(text: &str) -> Option<(u32, String)> {
    let all = quoted(text);
    let id: u32 = after(&all, "appid")?.parse().ok()?;
    let state: u32 = after(&all, "StateFlags")?.parse().ok()?;
    let name = after(&all, "name")?.to_string();
    // Hilfspakete, die Steam wie Spiele fuehrt
    let tool = ["Steamworks Common", "Proton ", "Steam Linux Runtime"].iter().any(|t| name.starts_with(t));
    (state & 4 != 0 && !tool && !name.is_empty()).then_some((id, name))
}

fn steam(apps: &[Entry]) -> Vec<Game> {
    let Some(home) = value(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath") else { return Vec::new() };
    let home = PathBuf::from(home.replace('/', "\\"));
    let list = quoted(&fs::read_to_string(home.join(r"steamapps\libraryfolders.vdf")).unwrap_or_default());
    let mut libs: Vec<PathBuf> = list.windows(2).filter(|w| w[0] == "path").map(|w| PathBuf::from(&w[1])).collect();
    if libs.is_empty() {
        libs.push(home);
    }
    let mut v = Vec::new();
    for lib in libs.iter().filter(|l| !l.starts_with("\\\\")) {
        for f in fs::read_dir(lib.join("steamapps")).into_iter().flatten().flatten() {
            let name = f.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            if let Some((id, name)) = fs::read_to_string(f.path()).ok().and_then(|t| manifest(&t)) {
                let icon = apps.iter().find(|a| a.key == format!("Steam App {id}")).map(|a| a.icon.clone());
                v.push(Game { id: format!("steam://rungameid/{id}"), name, source: "Steam", icon: icon.unwrap_or_default() });
            }
        }
    }
    v
}

/// Spiel aus einer `.item`-Datei von Epic. Erweiterungen und Programme wie die Unreal Engine zaehlen nicht.
fn epic_item(text: &str) -> Option<Game> {
    let j = JsonObject::Parse(&HSTRING::from(text.trim_start_matches('\u{FEFF}'))).ok()?;
    let get = |k: &str| j.GetNamedString(&HSTRING::from(k)).map(|s| s.to_string_lossy()).unwrap_or_default();
    let on = |k: &str| j.GetNamedBoolean(&HSTRING::from(k)).unwrap_or(false);
    let kinds = j.GetNamedArray(h!("AppCategories")).ok()?;
    let game = (0..kinds.Size().ok()?).any(|i| kinds.GetStringAt(i).is_ok_and(|s| s == "games"));
    let (app, main) = (get("AppName"), get("MainGameAppName"));
    if !game || !on("bIsApplication") || on("bIsIncompleteInstall") || !(main.is_empty() || main == app) {
        return None;
    }
    let (space, item) = (get("CatalogNamespace"), get("CatalogItemId"));
    let safe = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if !safe(&app) {
        return None;
    }
    let path = if safe(&space) && safe(&item) { format!("{space}%3A{item}%3A{app}") } else { app };
    let icon = Path::new(&get("InstallLocation").replace('/', "\\")).join(get("LaunchExecutable").replace('/', "\\"));
    let name = get("DisplayName");
    (!name.is_empty()).then(|| Game {
        id: format!("com.epicgames.launcher://apps/{path}?action=launch&silent=true"),
        name,
        source: "Epic Games",
        icon: icon.to_string_lossy().into_owned(),
    })
}

fn epic() -> Vec<Game> {
    let Some(data) = std::env::var_os("ProgramData") else { return Vec::new() };
    let dir = PathBuf::from(data).join(r"Epic\EpicGamesLauncher\Data\Manifests");
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
    files.filter(|p| p.extension().is_some_and(|e| e == "item")).filter_map(|p| epic_item(&fs::read_to_string(p).ok()?)).collect()
}

fn gog() -> Vec<Game> {
    let root = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    let one = |key: String| {
        let at = format!("{root}\\{key}");
        let get = |n| value(HKEY_LOCAL_MACHINE, &at, n);
        let exe = file(&get("exe")?);
        // Erweiterungen haengen von einem anderen Spiel ab.
        (get("dependsOn").is_none() && there(&exe)).then_some(())?;
        Some(Game { id: exe.clone(), name: get("gameName")?, source: "GOG", icon: exe })
    };
    keys(HKEY_LOCAL_MACHINE, root).into_iter().filter_map(one).collect()
}

fn ubisoft(apps: &[Entry]) -> Vec<Game> {
    let list = keys(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs");
    let one = |key: String| {
        let a = apps.iter().find(|a| a.key == format!("Uplay Install {key}"))?;
        key.parse::<u32>().ok()?;
        Some(Game { id: format!("uplay://launch/{key}/0"), name: a.name.clone(), source: "Ubisoft", icon: a.icon.clone() })
    };
    list.into_iter().filter_map(one).collect()
}

/// Launcher ohne eigene Liste: ihre Spiele stehen unter "Installierte Apps".
fn listed(a: &Entry) -> Option<Game> {
    if a.key.starts_with("Riot Game ") && a.key.contains(".live") {
        // Braucht zum Starten Angaben, die nur die Verknuepfung im Startmenue kennt.
        return Some(Game { id: String::new(), name: a.name.clone(), source: "Riot Games", icon: String::new() });
    }
    let source = ["Rockstar Games", "Electronic Arts", "Blizzard Entertainment"].into_iter().find(|p| a.publisher.starts_with(p))?;
    let other = ["launcher", "ea app", "ea desktop", "origin", "battle.net", "sdk", "social club", "redistributable"];
    let name = a.name.to_lowercase();
    if other.iter().any(|o| name.contains(o)) || !a.icon.to_lowercase().ends_with(".exe") || !there(&a.icon) {
        return None;
    }
    // GTA V startet ueber eine eigene Datei daneben.
    let play = Path::new(&a.icon).with_file_name("PlayGTAV.exe").to_string_lossy().into_owned();
    let id = if name.contains("grand theft auto v") && there(&play) { play } else { a.icon.clone() };
    Some(Game { id, name: a.name.clone(), source, icon: a.icon.clone() })
}

fn all() -> Vec<Game> {
    let apps = installed();
    let mut v = steam(&apps);
    v.extend(epic());
    v.extend(gog());
    v.extend(ubisoft(&apps));
    v.extend(apps.iter().filter_map(listed));
    // Manches steht doppelt da, etwa ein bei Steam gekauftes Spiel von Rockstar.
    let mut seen = HashSet::new();
    v.retain(|g| seen.insert(plain(&g.name)));
    v
}

/// Store-Apps, die als Spiel gebaut sind (Xbox, Game Pass)
fn xbox() -> HashSet<String> {
    let root = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let one = |key: String| {
        let dir = value(HKEY_CURRENT_USER, &format!("{root}\\{key}"), "PackageRootFolder")?;
        there(&format!("{dir}\\MicrosoftGame.config")).then_some(())?;
        Some(format!("{}_{}", key.split_once('_')?.0, key.rsplit_once('_')?.1))
    };
    keys(HKEY_CURRENT_USER, root).into_iter().filter_map(one).collect()
}

/// Woran man ein Spiel schon an seinem Eintrag im Startmenue erkennt
fn known(id: &str, xbox: &HashSet<String>) -> Option<&'static str> {
    for (start, source) in [
        ("steam://rungameid/", "Steam"),
        ("com.epicgames.launcher://apps/", "Epic Games"),
        ("uplay://launch/", "Ubisoft"),
        ("googleplaygames://launch/", "Google Play"),
        ("Microsoft.4297127D64EC6_", "Minecraft"),
        ("Microsoft.MinecraftUWP_", "Minecraft"),
    ] {
        if id.starts_with(start) {
            return Some(source);
        }
    }
    if id.ends_with("\\RobloxPlayerBeta.exe") {
        return Some("Roblox");
    }
    id.split_once('!').filter(|(f, _)| xbox.contains(*f)).map(|_| "Xbox")
}

/// Ergaenzt die Apps um ihre Herkunft als Spiel und um Spiele, die nicht im Startmenue stehen.
fn merge(apps: Vec<(String, String)>, games: Vec<Game>, xbox: &HashSet<String>) -> Vec<(String, String, String)> {
    let mut found = HashSet::new();
    let mut v: Vec<(String, String, String)> = apps
        .into_iter()
        .map(|(id, name)| {
            let same = plain(&name);
            let game = games.iter().position(|g| g.id == id || plain(&g.name) == same);
            found.extend(game);
            let source = game.map(|g| games[g].source).or_else(|| known(&id, xbox)).unwrap_or_default();
            (id, name, source.into())
        })
        .collect();
    let rest = games.into_iter().enumerate().filter(|(i, g)| !found.contains(i) && !g.id.is_empty());
    v.extend(rest.map(|(_, g)| (format!("{OWN}{}", g.id), g.name, g.source.into())));
    v
}

pub fn add_to(apps: Vec<(String, String)>) -> Vec<(String, String, String)> {
    merge(apps, all(), &xbox())
}

/// Datei mit dem Symbol zu einem Eintrag, der nicht im Startmenue steht (ohne `OWN`)
pub fn icon(target: &str) -> Option<String> {
    static ALL: OnceLock<Vec<Game>> = OnceLock::new();
    if !target.contains("://") {
        return Some(target.into());
    }
    let g = ALL.get_or_init(all).iter().find(|g| g.id == target)?;
    there(&g.icon).then(|| g.icon.clone())
}

/// Name ohne Ordner und Endung
pub fn stem(path: &str) -> &str {
    Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path)
}

const FILE: &str = "games.txt";
const MAX: usize = 300;

/// Selbst entschieden: `on` = ist ein Spiel, sonst ausdruecklich keins
#[derive(Clone, PartialEq, Debug)]
struct Mark {
    on: bool,
    id: String,
    name: String,
}

#[derive(Default)]
pub struct Marks {
    list: Vec<Mark>,
    /// Spiele aus den Launchern von allein erkennen
    pub auto: bool,
}

impl Marks {
    fn parse(lines: &str) -> Vec<Mark> {
        let one = |l: &str| {
            let (id, name) = l.trim_end().split_once('\t')?;
            let on = id.starts_with('+');
            let id = id.strip_prefix(['+', '-'])?;
            (!id.is_empty() && !name.is_empty()).then(|| Mark { on, id: id.into(), name: name.into() })
        };
        lines.lines().filter_map(one).take(MAX).collect()
    }

    pub fn load(auto: bool) -> Self {
        Self { list: Self::parse(&store::load(FILE)), auto }
    }

    /// Zeilen der Datei, auch fuer den Export
    pub fn lines(&self) -> impl Iterator<Item = String> {
        self.list.iter().map(|m| format!("{}{}\t{}", if m.on { '+' } else { '-' }, m.id, m.name))
    }

    fn save(&self) {
        store::save(FILE, &self.lines().map(|l| l + "\n").collect::<String>());
    }

    /// Ersetzt alles, etwa beim Import oder zum Zuruecksetzen.
    pub fn replace(&mut self, lines: &[String]) {
        self.list = Self::parse(&lines.join("\n"));
        self.save();
    }

    /// Hinzugefuegt und ausgeblendet
    pub fn count(&self) -> (usize, usize) {
        let on = self.list.iter().filter(|m| m.on).count();
        (on, self.list.len() - on)
    }

    /// Der Name zaehlt auch, denn manche Programme aendern bei Updates ihren Pfad.
    fn verdict(&self, id: &str, name: &str) -> Option<bool> {
        let m = self.list.iter().find(|m| m.id == id).or_else(|| self.list.iter().find(|m| m.name == name))?;
        Some(m.on)
    }

    pub fn is(&self, id: &str, name: &str, detected: bool) -> bool {
        self.verdict(id, name).unwrap_or(self.auto && detected)
    }

    /// Steht genau dieser Eintrag als Spiel da?
    pub fn has(&self, id: &str) -> bool {
        self.list.iter().any(|m| m.on && m.id == id)
    }

    /// Selbst hinzugefuegte Dateien, die nicht im Startmenue stehen
    pub fn files(&self) -> impl Iterator<Item = (&str, &str)> {
        let own = |m: &&Mark| m.on && m.id.starts_with(OWN) && !m.id.contains("://");
        self.list.iter().filter(own).map(|m| (m.id.as_str(), m.name.as_str()))
    }

    fn change(&mut self, id: &str, name: &str, detected: bool, on: bool) {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let (id, name) = (clean(id), clean(name));
        self.list.retain(|m| m.id != id && m.name != name);
        // Was ohnehin so waere, braucht keinen Eintrag.
        if self.is(&id, &name, detected) != on && self.list.len() < MAX {
            self.list.push(Mark { on, id, name });
        }
    }

    pub fn set(&mut self, id: &str, name: &str, detected: bool, on: bool) {
        self.change(id, name, detected, on);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, name: &str, source: &'static str) -> Game {
        Game { id: id.into(), name: name.into(), source, icon: String::new() }
    }

    #[test]
    fn steam_files() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"12\"\n\t\"name\"\t\t\"Ein \\\"Spiel\\\"\"\n\t\"StateFlags\"\t\t\"4\"\n}";
        assert_eq!(manifest(text), Some((12, "Ein \"Spiel\"".into())));
        assert_eq!(manifest(&text.replace("\"4\"", "\"1026\"")), None);
        assert_eq!(manifest(&text.replace("Ein ", "Proton 9 ")), None);
        assert_eq!(manifest("\"appid\" \"x"), None);
        assert_eq!(quoted(r#""path" "D:\\Spiele\\Steam""#), ["path", r"D:\Spiele\Steam"]);
    }

    #[test]
    fn epic_files() {
        let text = r#"{"DisplayName":"Spiel™","AppName":"abc","MainGameAppName":"","CatalogNamespace":"ns","CatalogItemId":"it",
            "bIsApplication":true,"bIsIncompleteInstall":false,"AppCategories":["public","games"],"InstallLocation":"C:/S","LaunchExecutable":"b/s.exe"}"#;
        let g = epic_item(text).unwrap();
        assert_eq!(g.id, "com.epicgames.launcher://apps/ns%3Ait%3Aabc?action=launch&silent=true");
        assert_eq!((g.name.as_str(), g.icon.as_str()), ("Spiel™", r"C:\S\b\s.exe"));
        for (a, b) in [("\"games\"", "\"addons\""), ("\"MainGameAppName\":\"\"", "\"MainGameAppName\":\"x\""), ("\"abc\"", "\"a&b\""), ("lication\":true", "lication\":false")] {
            assert!(epic_item(&text.replace(a, b)).is_none(), "{b}");
        }
        assert!(epic_item("kaputt").is_none());
    }

    #[test]
    fn icon_paths() {
        assert_eq!(file("\"C:\\a, b\\c.exe\",0"), "C:\\a, b\\c.exe");
        assert_eq!((file("C:/a/b.exe, 0").as_str(), file("C:\\a,b.ico").as_str()), ("C:\\a\\b.exe", "C:\\a,b.ico"));
    }

    #[test]
    fn merging() {
        let apps = [("steam://rungameid/5", "PUBG BATTLEGROUNDS"), ("x.lnk", "VALORANT"), ("Fam_1!App", "Forza"), ("Editor", "Editor")];
        let apps = apps.map(|(a, b)| (a.to_string(), b.to_string())).to_vec();
        let games = vec![game("steam://rungameid/5", "PUBG: BATTLEGROUNDS", "Steam"), game("", "VALORANT ", "Riot Games"), game("", "Nur Riot", "Riot Games"), game(r"C:\g.exe", "GTA", "Rockstar Games")];
        let got = merge(apps, games, &HashSet::from(["Fam_1".to_string()]));
        let short: Vec<_> = got.iter().map(|g| (g.0.as_str(), g.2.as_str())).collect();
        assert_eq!(short, [("steam://rungameid/5", "Steam"), ("x.lnk", "Riot Games"), ("Fam_1!App", "Xbox"), ("Editor", ""), (r"G|C:\g.exe", "Rockstar Games")]);
    }

    #[test]
    fn marking() {
        let mut m = Marks { auto: true, ..Default::default() };
        assert!(m.is("a", "A", true) && !m.is("b", "B", false));
        m.change("a", "A", true, false);
        m.change("b", "B", false, true);
        assert!(!m.is("a", "A", true) && m.is("b", "B", false) && m.is("neuer Pfad", "B", false));
        assert_eq!(m.count(), (1, 1));
        let again = Marks { list: Marks::parse(&m.lines().collect::<Vec<_>>().join("\r\n")), auto: true };
        assert_eq!(again.list, m.list);
        // Zurueck zum Ausgangszustand: kein Eintrag bleibt uebrig.
        m.change("a", "A", true, true);
        m.change("neuer Pfad", "B", false, false);
        assert_eq!(m.count(), (0, 0));
        m.change(r"G|C:\s.exe", "S", false, true);
        assert_eq!(m.files().collect::<Vec<_>>(), [(r"G|C:\s.exe", "S")]);
        assert!(Marks::parse("kaputt\n+\tx\n+id\t\n*a\tb\n").is_empty());
    }
}
