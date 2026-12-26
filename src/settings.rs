//! Einstellungsfenster mit Mica. Aenderungen gelten sofort, Textfelder beim
//! Verlassen oder mit Enter. Bewegungen und Farben folgen den Vorbildern aus WinUI.
use crate::{lang::{self, LANGS, Lang, tr}, say};
use crate::{
    actions::{self, GROUPS},
    bar::Bar,
    anim::{Anim, mix},
    autostart,
    config::{Auto, Config, GLASS, ROUND, ROUNDEST, HIGH, SIZE, WIDE, format_time, hex, parse_color, parse_coord, parse_days, parse_resume, parse_time, valid_hotkey, valid_key},
    edit::Edit,
    gfx::{Canvas, Gfx, Layer, rect},
    launcher::attr,
    schedule,
    apps::Pixels,
    launcher::{self, Icon},
    names::{self, Name},
    search,
    snippets::{self, Snippet},
    theme::{self, COLORS, Theme, rgba},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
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
/// Leiste mit den Kategorien links
const SIDE: f32 = 204.0;
/// Rand rechts und links vom Inhalt
const EDGE: f32 = 24.0;
const W: f32 = SIDE + 720.0;
const H: f32 = 600.0;
const M: f32 = SIDE + EDGE;
/// Ueberschrift der Kategorie, darunter beginnen die Zeilen.
const BAR: f32 = 56.0;
const TOP: f32 = BAR + 4.0;
const ROW: f32 = 56.0;
const STEP: f32 = ROW + 6.0;
/// Hoehe der Zeile mit den Vorschaubildern
const MODE_H: f32 = 110.0;
/// Abstand der Kategorien in der Leiste
const TAB_H: f32 = 40.0;
/// Suchfeld ueber den Kategorien, dahinter beginnt die Leiste.
const FIND: D2D_RECT_F = rect(10.0, 10.0, SIDE - 4.0, 42.0);
const TABS_TOP: f32 = 52.0;
/// So viele Treffer passen auf die Seite.
const HITS: usize = 8;
/// Zeilen der Textbausteine: so viele passen auf die Seite, der Rest laesst sich scrollen.
const SHOWN: usize = 12;
const T_TOP: f32 = BAR + 28.0;
const T_STEP: f32 = 38.0;
/// Symbole der Programme
const ICON: f32 = 22.0;
/// Erste Zeile unter dem Suchfeld der Kuerzel
const N_TOP: f32 = BAR + 48.0;
const FAST: f32 = 0.12;
const NORMAL: f32 = 0.22;
const T_BLINK: usize = 1;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);

/// Kategorien von links nach rechts
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    General,
    View,
    Windows,
    Files,
    Calc,
    Design,
    Texts,
    Clips,
    Games,
    Names,
    Acts,
}

const TABS: [(Tab, char, &str); 11] = [
    (Tab::General, '\u{E713}', "Allgemein"),
    (Tab::View, '\u{E8A9}', "Ansicht"),
    (Tab::Windows, '\u{E7C4}', "Fenstermanagement"),
    (Tab::Files, '\u{E8B7}', "Dateisuche"),
    (Tab::Calc, '\u{E8EF}', "Rechner"),
    (Tab::Design, '\u{E793}', "Dark Mode"),
    (Tab::Texts, '\u{E8D2}', "Snippets"),
    (Tab::Clips, '\u{F0E3}', "Zwischenablage"),
    (Tab::Games, '\u{E7FC}', "Spiele"),
    (Tab::Names, '\u{E8EC}', "Kürzel"),
    (Tab::Acts, '\u{E945}', "Aktionen"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ctl {
    Tab(Tab),
    /// Suche nach Einstellungen
    Find,
    /// Treffer der Suche
    Hit(u8),
    Hotkey,
    Autostart,
    Percent,
    /// Wort fuer "Programm beenden"
    KillKey,
    /// Fenstermodus, `true` = kompakt
    Mode(bool),
    Favorites,
    /// Regler fuer die Transparenz des Suchfensters
    Glass,
    /// Felder mit Akzentfarben und die eigene als Hex-Wert
    Accent,
    Hex,
    /// Regler fuer die Ecken des Suchfensters und zurueck auf den Standard
    Round,
    ResetRound,
    /// Transparenz zurueck auf den Standard
    Reset,
    /// Breite und Hoehe des Suchfensters
    Wide,
    High,
    ResetSize,
    FileKey,
    /// Dateisuche sofort oder erst nach der Leertaste
    FileNow,
    /// Datei-Index neu aufbauen
    Reindex,
    /// Sekunden, in denen die Dateisuche offen bleibt
    Resume,
    Auto,
    FieldA,
    FieldB,
    /// Standort von Windows holen
    Here,
    Export,
    Import,
    /// Seite mit der neuesten Version im Browser oeffnen
    Latest,
    Wall(bool),
    Clear(bool),
    /// Textbaustein in der n-ten sichtbaren Zeile
    Name(u8),
    Text(u8),
    Key(u8),
    Drop(u8),
    New,
    /// Zwischenablage-Verlauf
    ClipsOn,
    ClipKey,
    /// Win+V fuer den Verlauf nehmen
    WinV,
    ClipDays,
    Wipe,
    /// Spiele von allein erkennen
    GamesOn,
    GamesKey,
    AddGame,
    /// Eigene Markierungen verwerfen
    ResetGames,
    /// Suchfeld ueber den Kuerzeln
    Filter,
    /// Aktionen der n-ten Gruppe zeigen
    Act(u8),
    /// Rechnung zum Ausprobieren
    Try,
    /// Beispiel, das ein Klick ins Feld uebernimmt
    Sample(u8),
    /// Fragen nach Kursen im Browser oeffnen
    Quotes,
    /// Im Web suchen, wenn Husch nichts findet
    Web,
    Lang,
}

impl Ctl {
    const COUNT: usize = 138 + HITS;
    fn index(self) -> usize {
        match self {
            Ctl::Hotkey => 0,
            Ctl::Autostart => 1,
            Ctl::Percent => 2,
            Ctl::Auto => 3,
            Ctl::FieldA => 4,
            Ctl::FieldB => 5,
            Ctl::Wall(d) => 6 + d as usize,
            Ctl::Clear(d) => 8 + d as usize,
            Ctl::Mode(c) => 10 + c as usize,
            Ctl::Favorites => 12,
            Ctl::FileKey => 13,
            Ctl::FileNow => 14,
            Ctl::Resume => 15,
            Ctl::Here => 16,
            Ctl::Export => 17,
            Ctl::Import => 18,
            Ctl::Tab(t) => 89 + t as usize,
            Ctl::Act(n) => 19 + n as usize,
            Ctl::Lang => 105,
            Ctl::Try => 106,
            Ctl::Sample(n) => 107 + n as usize,
            Ctl::Find => 100,
            Ctl::Wide => 101,
            Ctl::High => 102,
            Ctl::ResetSize => 103,
            Ctl::KillKey => 104,
            Ctl::Quotes => 131,
            Ctl::Web => 132,
            Ctl::Round => 133,
            Ctl::ResetRound => 134,
            Ctl::Accent => 135,
            Ctl::Hex => 136,
            Ctl::WinV => 137,
            Ctl::Hit(n) => 138 + n as usize,
            Ctl::Latest => 87,
            Ctl::Filter => 88,
            Ctl::Name(r) => 33 + r as usize * 4,
            Ctl::Text(r) => 34 + r as usize * 4,
            Ctl::Key(r) => 35 + r as usize * 4,
            Ctl::Drop(r) => 36 + r as usize * 4,
            Ctl::New => 82,
            Ctl::GamesOn => 83,
            Ctl::GamesKey => 84,
            Ctl::AddGame => 85,
            Ctl::ResetGames => 86,
            Ctl::ClipsOn => 27,
            Ctl::ClipKey => 28,
            Ctl::ClipDays => 29,
            Ctl::Wipe => 30,
            Ctl::Reindex => 31,
            Ctl::Glass => 32,
            Ctl::Reset => 81,
        }
    }

    fn is_field(self) -> bool {
        matches!(self, Ctl::Percent | Ctl::Hex | Ctl::KillKey | Ctl::Wide | Ctl::High | Ctl::FileKey | Ctl::Resume | Ctl::ClipDays | Ctl::FieldA | Ctl::FieldB | Ctl::Name(_) | Ctl::Text(_) | Ctl::Filter | Ctl::Try | Ctl::Find)
    }

    /// Zeile der Textbausteine
    fn line(self) -> Option<usize> {
        match self {
            Ctl::Name(r) | Ctl::Text(r) | Ctl::Key(r) | Ctl::Drop(r) => Some(r as usize),
            _ => None,
        }
    }

    fn in_line(self, r: usize) -> Self {
        let r = r as u8;
        match self {
            Ctl::Name(_) => Ctl::Name(r),
            Ctl::Text(_) => Ctl::Text(r),
            Ctl::Key(_) => Ctl::Key(r),
            Ctl::Drop(_) => Ctl::Drop(r),
            c => c,
        }
    }
}

/// Eine Einstellung, die sich ueber das Suchfeld finden laesst
struct Spot {
    ctl: Ctl,
    tab: Tab,
    de: &'static str,
    /// Weitere Suchworte in beiden Sprachen
    words: &'static str,
}

const fn spot(tab: Tab, ctl: Ctl, de: &'static str, words: &'static str) -> Spot {
    Spot { ctl, tab, de, words }
}

const SPOTS: [Spot; 35] = [
    spot(Tab::General, Ctl::Hotkey, "Husch öffnen", "hotkey tastenkombination tasten shortcut starten keyboard"),
    spot(Tab::General, Ctl::Autostart, "Mit Windows starten", "autostart anmeldung hochfahren startup boot login"),
    spot(Tab::General, Ctl::Web, "Im Web suchen, wenn nichts passt", "websuche internet browser suchmaschine google fallback online web search engine"),
    spot(Tab::General, Ctl::Export, "Einstellungen übertragen", "exportieren importieren export import sichern backup datei zweites gerät laptop"),
    spot(Tab::General, Ctl::Lang, "Sprache", "deutsch englisch english german übersetzung translation"),
    spot(Tab::General, Ctl::Latest, "Neueste Version ansehen", "update aktualisieren download github"),
    spot(Tab::View, Ctl::Mode(true), "Fenstermodus", "kompakt erweitert compact expanded größe layout"),
    spot(Tab::View, Ctl::Favorites, "Favoriten im Kompakt-Modus", "angepinnt pins symbole pinned icons"),
    spot(Tab::View, Ctl::Glass, "Transparenz des Suchfensters", "durchsichtig acryl glas deckkraft acrylic opacity blur"),
    spot(Tab::View, Ctl::Round, "Ecken des Suchfensters", "eckenradius runde ecken abgerundet eckig kantig rundung corner radius rounded square"),
    spot(Tab::View, Ctl::Accent, "Akzentfarbe", "farbe farben bunt blau rot grün accent color colour highlight"),
    spot(Tab::View, Ctl::Wide, "Größe des Suchfensters", "fenstergröße breite höhe launcher zurücksetzen standard width height resize reset"),
    spot(Tab::View, Ctl::Resume, "Nach dem Schließen im Untermenü bleiben", "sekunden zurück startseite merken seconds timeout"),
    spot(Tab::Windows, Ctl::Percent, "Größe bei „Fast maximieren“", "prozent fenster percent window size"),
    spot(Tab::Windows, Ctl::KillKey, "Kürzel zum Beenden von Programmen", "kill schließen programm app close quit process"),
    spot(Tab::Files, Ctl::FileKey, "Kürzel für die Dateisuche", "zeichen präfix apostroph dateien ordner prefix files"),
    spot(Tab::Files, Ctl::FileNow, "Dateisuche sofort öffnen", "leertaste space direkt dateien files"),
    spot(Tab::Files, Ctl::Reindex, "Datei-Index", "neu aufbauen rebuild aktualisieren dateien ordner files folders"),
    spot(Tab::Calc, Ctl::Try, "Rechner ausprobieren", "taschenrechner prozent datum uhrzeit einheiten umrechnen binär oktal hex beispiele hilfe binary octal calculator percent units convert examples help"),
    spot(Tab::Calc, Ctl::Quotes, "Kurse im Browser", "währung währungen aktien krypto bitcoin dollar euro wechselkurs google currency stocks crypto exchange rate"),
    spot(Tab::Design, Ctl::Auto, "Automatischer Wechsel", "dunkel hell dark light auto uhrzeit sonne sonnenaufgang sonnenuntergang zeitplan theme sunrise sunset schedule times"),
    spot(Tab::Design, Ctl::Here, "Standort holen", "breitengrad längengrad koordinaten ort location latitude longitude"),
    spot(Tab::Design, Ctl::Wall(false), "Hintergrundbild hell", "wallpaper bild light picture background"),
    spot(Tab::Design, Ctl::Wall(true), "Hintergrundbild dunkel", "wallpaper bild dark picture background"),
    spot(Tab::Texts, Ctl::New, "Neues Snippet", "textbaustein text vorlage e-mail hinzufügen anlegen template add create"),
    spot(Tab::Clips, Ctl::ClipsOn, "Kopiertes merken", "zwischenablage verlauf clipboard history copy"),
    spot(Tab::Clips, Ctl::ClipKey, "Verlauf direkt öffnen", "hotkey tastenkombination tasten shortcut zwischenablage clipboard"),
    spot(Tab::Clips, Ctl::WinV, "Win+V für diesen Verlauf", "windows v hotkey tasten shortcut zwischenablage clipboard explorer"),
    spot(Tab::Clips, Ctl::ClipDays, "Aufbewahren", "tage dauer zwischenablage clipboard days duration"),
    spot(Tab::Clips, Ctl::Wipe, "Verlauf löschen", "leeren entfernen zwischenablage clipboard delete remove"),
    spot(Tab::Games, Ctl::GamesOn, "Spiele automatisch erkennen", "steam epic gog ubisoft ea riot rockstar battle.net xbox launcher"),
    spot(Tab::Games, Ctl::GamesKey, "Spieleliste öffnen", "hotkey tastenkombination tasten shortcut games"),
    spot(Tab::Games, Ctl::AddGame, "Spiel hinzufügen", "datei auswählen exe add"),
    spot(Tab::Games, Ctl::ResetGames, "Eigene Markierungen", "zurücksetzen ausgeblendet reset hidden"),
    spot(Tab::Names, Ctl::Filter, "Kürzel für Programme", "alias eigener name umbenennen spitzname abkürzung rename shortcut"),
];

/// Beispiele fuer den Rechner: Ueberschrift, dann je vier auf Deutsch und Englisch.
/// Die Ergebnisse rechnet Husch beim Zeichnen selbst aus.
const SAMPLES: [(&str, [&str; 4], [&str; 4]); 6] = [
    ("Grundrechnen", ["12,5 * 4 + 3", "2^10", "wurzel(144)", "17 mod 5"], ["12.5 * 4 + 3", "2^10", "sqrt(144)", "17 mod 5"]),
    ("Prozent", ["80 + 19%", "119 / 119%", "20 von 80 in %", "von 80 auf 100"], ["80 + 19%", "119 / 119%", "20 of 80 in %", "from 80 to 100"]),
    ("Datum und Uhrzeit", ["tage bis 24.12.", "heute + 90 tage", "15:30 + 2h 45min", "8:15 bis 16:45"], ["days until Christmas", "today + 90 days", "15:30 + 2h 45min", "8:15 to 16:45"]),
    ("Zahlensysteme", ["100 in binär", "1001 in dezimal", "1001 binär in oktal", "255 in hex"], ["100 in binary", "1001 in decimal", "1001 binary in octal", "255 in hex"]),
    ("Einheiten", ["10 cm in Zoll", "3 kg in Pfund", "20 °C in °F", "100 km/h in mph"], ["10 cm in inches", "3 kg in pounds", "20 °C in °F", "100 km/h in mph"]),
    ("Kurse im Browser", ["50 USD in EUR", "0,5 BTC", "Bitcoin Kurs", "Aktie Apple"], ["50 EUR in USD", "0.5 BTC", "Bitcoin price", "Stock Apple"]),
];
/// Oberste Karte mit Beispielen, Abstand und Hoehe der Karten und einer Zeile
const S_TOP: f32 = TOP + STEP;
const S_STEP: f32 = 142.0;
const S_ROW: f32 = 25.0;

fn sample(n: usize) -> &'static str {
    let g = &SAMPLES[n / 4];
    if lang::en() { g.2[n % 4] } else { g.1[n % 4] }
}

/// Ab diesem Beispiel sind es Fragen fuer den Browser, sie stehen in der letzten Karte.
const S_WEB: usize = (SAMPLES.len() - 1) * 4;

/// Karte der n-ten Gruppe, zwei nebeneinander
fn sample_card(n: usize) -> D2D_RECT_F {
    let half = (W - EDGE - M - 6.0) / 2.0;
    let (x, y) = (M + (half + 6.0) * (n % 2) as f32, S_TOP + S_STEP * (n / 2) as f32);
    rect(x, y, x + half, y + S_STEP - 6.0)
}

/// Alle Einstellungen samt den Schaltern der Aktionen
fn spots() -> impl Iterator<Item = Spot> {
    let acts = GROUPS.iter().enumerate().map(|(n, g)| spot(Tab::Acts, Ctl::Act(n as u8), g.2, g.3));
    SPOTS.into_iter().chain(acts)
}

impl Spot {
    fn score(&self, q: &str) -> Option<f32> {
        let s = |t: &str, less: f32| search::score(q, &search::normalize(t)).map(|v| v - less);
        let page = TABS[self.tab as usize].2;
        let all = [
            s(self.de, 0.0),
            s(lang::english(self.de), 0.0),
            s(self.words, 10.0),
            s(lang::english(self.words), 10.0),
            s(page, 20.0),
            s(lang::english(page), 20.0),
        ];
        all.into_iter().flatten().max_by(f32::total_cmp)
    }
}

/// Was Strg+Z zurueckholt
enum Gone {
    Text(Snippet),
    Name(Name),
}

const MODES: [(Auto, &str); 3] = [(Auto::Off, "Aus"), (Auto::Times, "Uhrzeiten"), (Auto::Sun, "Sonne")];

fn mode_index(a: Auto) -> usize {
    MODES.iter().position(|m| m.0 == a).unwrap_or(0)
}

fn within(e: &Edit, range: std::ops::RangeInclusive<u32>) -> Option<u32> {
    e.string().trim().parse().ok().filter(|n| range.contains(n))
}

fn lang_index(l: Lang) -> usize {
    LANGS.iter().position(|x| x.0 == l).unwrap_or(0)
}

#[cfg(test)]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    TABS.iter().map(|t| t.2).chain(MODES.iter().map(|m| m.1)).chain(SPOTS.iter().map(|s| s.de)).chain(SAMPLES.iter().map(|s| s.0))
}

/// Was die App nach einer Eingabe tun soll.
pub enum Reply {
    /// Neu zeichnen genuegt
    None,
    Changed,
    /// Hotkey freigeben, damit er neu eingegeben werden kann
    Record,
    Pick(bool),
    /// Datei-Index neu aufbauen
    Reindex,
    Locate,
    /// Einstellungen in eine Datei schreiben (`true`) oder daraus lesen
    Transfer(bool),
    /// Zwischenablage-Verlauf loeschen
    Wipe,
    /// Win+V uebernehmen oder zurueckgeben
    WinV(bool),
    /// Datei fuer ein Spiel aussuchen
    AddGame,
    ResetGames,
    Close,
}

pub struct Settings {
    pub hwnd: HWND,
    pub cfg: Config,
    /// Hinweis zum Hotkey, z. B. "belegt"
    pub note: String,
    /// Die Frage nach dem Standort laeuft
    locating: bool,
    /// Stand des Datei-Index: laeuft gerade ein Neuaufbau, wann entstand der letzte (Unixzeit)?
    pub index: (bool, Option<i64>),
    /// Selbst als Spiel hinzugefuegt und ausgeblendet
    pub marks: (usize, usize),
    /// Einmalige Meldung unten, bis zur naechsten Eingabe
    pub message: &'static str,
    gfx: Gfx,
    _target: IDCompositionTarget,
    layer: Layer,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    center: IDWriteTextFormat,
    head: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    tab: Tab,
    theme: Theme,
    scale: f32,
    focus: Option<Ctl>,
    /// Fokusrahmen erst zeigen, wenn die Tastatur benutzt wird.
    ring: bool,
    /// Hier wird gerade eine Tastenkombination aufgenommen.
    recording: Option<Ctl>,
    autostart: bool,
    percent: Edit,
    file_key: Edit,
    kill_key: Edit,
    hex: Edit,
    resume: Edit,
    wide: Edit,
    high: Edit,
    days: Edit,
    /// Dieser Knopf wartet seit dann auf die Bestaetigung
    sure: Option<(Ctl, Instant)>,
    a: Edit,
    b: Edit,
    /// Name und Text je Textbaustein, in der Reihenfolge von `cfg.snippets`
    texts: Vec<(Edit, Edit)>,
    /// Alle Programme und Befehle: Kennung und Name
    programs: Vec<(String, String)>,
    filter: Edit,
    sum: Edit,
    /// Suche nach Einstellungen: Eingabe, Treffer und der gewaehlte davon
    find: Edit,
    hits: Vec<Spot>,
    pick: usize,
    icons: RefCell<HashMap<Rc<str>, Icon>>,
    /// Bestellte Symbole
    asked: HashSet<String>,
    /// Davon gezeigte Zeilen und das Kuerzel dazu. Die Reihenfolge bleibt beim Eintippen, wie sie ist.
    rows: Vec<(String, String)>,
    names: Vec<Edit>,
    /// Erste sichtbare Zeile der Tabelle
    first: usize,
    /// Hotkeys, die schon ein anderes Programm hat
    pub busy: Vec<(u32, u32)>,
    /// Zuletzt geloeschte Zeile und ihr Platz
    gone: Option<(usize, Gone)>,
    /// Zuletzt gezeigte Art der Felder; bleibt beim Ausblenden stehen.
    shown: Auto,
    hover: Option<Ctl>,
    hover_seg: Option<usize>,
    pressed: Option<Ctl>,
    /// Gezogene Bildlaufleiste: wo im Griff die Maus haelt und wo er gerade steht (in Zeilen)
    grab: Option<(f32, f32)>,
    /// Die Maus steht auf der Bildlaufleiste.
    on_bar: bool,
    /// Zeitpunkt des letzten Doppelklicks in ein Feld
    doubled: Option<Instant>,
    active: bool,
    caret_on: bool,
    /// Es laeuft eine Bewegung, die App soll laufend neu zeichnen.
    pub moving: bool,
    a_hover: [Anim; Ctl::COUNT],
    a_press: [Anim; Ctl::COUNT],
    a_focus: [Anim; Ctl::COUNT],
    a_switch: Anim,
    a_mode: Anim,
    a_fav: Anim,
    a_now: Anim,
    a_clips: Anim,
    a_games: Anim,
    a_quotes: Anim,
    a_web: Anim,
    a_acts: [Anim; GROUPS.len()],
    a_seg: Anim,
    a_lang: Anim,
    a_expand: Anim,
    a_swap: Anim,
    /// Markierung in der Leiste und Einblenden der Seite, `side` = von unten (1) oder oben (-1)
    a_tab: Anim,
    a_page: Anim,
    side: f32,
}

pub fn hotkey_name((m, vk): (u32, u32)) -> String {
    let mut s = String::new();
    for (bit, n) in [(8, "Win"), (2, tr("Strg")), (1, "Alt"), (4, tr("Umschalt"))] {
        if m & bit != 0 {
            s += n;
            s.push('+');
        }
    }
    if vk == 0x20 {
        return s + tr("Leertaste");
    }
    // Windows nennt diese Tasten in der Sprache der Tastatur, das passt sonst nicht zusammen.
    const MOVE: [&str; 8] = ["Page Up", "Page Down", "End", "Home", "Left", "Up", "Right", "Down"];
    if lang::en() {
        match vk {
            0x21..=0x28 => return s + MOVE[vk as usize - 0x21],
            0x2D => return s + "Insert",
            0x2E => return s + "Delete",
            _ => {}
        }
    }
    let mut buf = [0u16; 40];
    let n = unsafe {
        let ext = matches!(vk, 0x21..=0x2E) as u32;
        GetKeyNameTextW(((MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) << 16) | ext << 24) as i32, &mut buf)
    };
    if n > 0 { s + &String::from_utf16_lossy(&buf[..n as usize]) } else { s + &say!("Taste {vk}", "Key {vk}") }
}

/// Taste samt gerade gehaltener Umschalttasten
pub fn pressed_keys(vk: VIRTUAL_KEY) -> (u32, u32) {
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 } as u32;
    let win = down(VK_LWIN) | down(VK_RWIN);
    (down(VK_MENU) | down(VK_CONTROL) << 1 | down(VK_SHIFT) << 2 | win << 3, vk.0 as u32)
}

/// Zeichen, das AltGr (fuer Windows dasselbe wie Strg+Alt) mit dieser Taste schreibt, etwa das Euro-Zeichen.
fn altgr(shift: bool, vk: u32) -> Option<char> {
    let mut keys = [0u8; 256];
    for k in [VK_CONTROL, VK_MENU, VK_SHIFT] {
        keys[k.0 as usize] = if k != VK_SHIFT || shift { 0x80 } else { 0 };
    }
    let mut out = [0u16; 8];
    // 4 = den Zustand der Tastatur nicht veraendern
    let n = unsafe { ToUnicode(vk, MapVirtualKeyW(vk, MAPVK_VK_TO_VSC), Some(&keys), &mut out, 4) };
    char::from_u32(out[0] as u32).filter(|c| n != 0 && *c > ' ')
}

/// Warum sich eine Kombination nicht als Hotkey fuer einen Textbaustein eignet
pub fn unfit((m, vk): (u32, u32)) -> Option<&'static str> {
    let function = (0x70..=0x87).contains(&vk);
    if m == 2 && !function {
        return Some(tr("Das brauchen andere Programme, etwa zum Kopieren. Nimm Umschalt dazu."));
    }
    if m == 1 && vk == 0x73 {
        return Some(tr("Alt+F4 schließt in Windows das Fenster. Bitte andere Tasten."));
    }
    let sign = m & 0b1011 == 3 && altgr(m & 4 != 0, vk).is_some();
    sign.then_some(tr("Damit schreibt deine Tastatur ein Zeichen wie € oder @. Bitte andere Tasten."))
}

/// Schiene des Reglers: linke Kante und Laenge, rechts daneben steht der Wert.
fn track(r: &D2D_RECT_F) -> (f32, f32) {
    (r.left + 10.0, r.right - r.left - 66.0)
}

/// Breite eines Farbfelds und ihre Anzahl: vorn die Farbe von Windows, dann die eigenen
const SWATCH: f32 = 26.0;
const SWATCHES: usize = COLORS.len() + 1;

/// Welches Farbfeld gewaehlt ist; eine eigene Farbe hat keins.
fn swatch(c: Option<u32>) -> Option<usize> {
    c.map_or(Some(0), |c| COLORS.iter().position(|x| x.1 == c).map(|n| n + 1))
}

/// Groesster Wert und Schrittweite eines Reglers
fn range(c: Ctl) -> (u32, u32) {
    if c == Ctl::Round { (ROUNDEST, 1) } else { (100, 5) }
}

/// Wert an einer Stelle des Reglers
fn slider_at(c: Ctl, r: &D2D_RECT_F, x: f32) -> u32 {
    let ((left, len), (max, step)) = (track(r), range(c));
    (((x - left) / len).clamp(0.0, 1.0) * (max / step) as f32).round() as u32 * step
}

fn inside(r: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

impl Settings {
    pub fn open(gfx: Gfx, cfg: Config, theme: Theme, note: String, tab: Tab) -> Result<Self> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                &HSTRING::from(tr("Husch – Einstellungen")),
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
            let shown = if cfg.auto == Auto::Sun { Auto::Sun } else { Auto::Times };
            let on = autostart::enabled();
            let still = [Anim::new(0.0); Ctl::COUNT];
            let build = || -> Result<Self> {
                let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
                DwmExtendFrameIntoClientArea(hwnd, &m)?;
                let target = gfx.dcomp.CreateTargetForHwnd(hwnd, true)?;
                let layer = gfx.layer()?;
                target.SetRoot(&layer.visual)?;
                let f = w!("Segoe UI Variable Text");
                let center = gfx.format(f, 13.0, 400)?;
                let head = gfx.format(w!("Segoe UI Variable Display"), 22.0, 600)?;
                let icon = gfx.format(w!("Segoe Fluent Icons"), 17.0, 400)?;
                for f in [&center, &icon] {
                    f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                }
                let mut s = Self {
                    hwnd,
                    shown,
                    hover: None,
                    hover_seg: None,
                    pressed: None,
                    grab: None,
                    on_bar: false,
                    doubled: None,
                    active: true,
                    caret_on: true,
                    moving: false,
                    a_hover: still,
                    a_press: still,
                    a_focus: still,
                    a_switch: Anim::new(on as i32 as f32),
                    a_mode: Anim::new(cfg.compact as i32 as f32),
                    a_fav: Anim::new(cfg.favorites as i32 as f32),
                    a_clips: Anim::new(cfg.clips as i32 as f32),
                    a_games: Anim::new(cfg.games as i32 as f32),
                    a_quotes: Anim::new(cfg.quotes as i32 as f32),
                    a_web: Anim::new(cfg.web as i32 as f32),
                    a_acts: cfg.acts.map(|on| Anim::new(on as i32 as f32)),
                    a_now: Anim::new(cfg.file_now as i32 as f32),
                    a_seg: Anim::new(mode_index(cfg.auto) as f32),
                    a_lang: Anim::new(lang_index(cfg.lang) as f32),
                    a_expand: Anim::new((cfg.auto != Auto::Off) as i32 as f32),
                    a_swap: Anim::new(1.0),
                    a_tab: Anim::new(tab as i32 as f32),
                    a_page: Anim::new(1.0),
                    side: 1.0,
                    tab,
                    cfg,
                    note,
                    locating: false,
                    index: (false, None),
                    marks: (0, 0),
                    message: "",
                    _target: target,
                    layer,
                    body: gfx.format(f, 14.0, 400)?,
                    small: gfx.format(f, 12.0, 400)?,
                    center,
                    head,
                    icons: Default::default(),
                    asked: Default::default(),
                    icon,
                    gfx,
                    theme,
                    scale: 1.0,
                    focus: None,
                    ring: false,
                    recording: None,
                    texts: Vec::new(),
                    programs: Vec::new(),
                    filter: Edit::default(),
                    sum: Edit::default(),
                    find: Edit::default(),
                    hits: Vec::new(),
                    pick: 0,
                    rows: Vec::new(),
                    names: Vec::new(),
                    first: 0,
                    busy: Vec::new(),
                    gone: None,
                    autostart: on,
                    percent: Edit::default(),
                    file_key: Edit::default(),
                    kill_key: Edit::default(),
                    hex: Edit::default(),
                    resume: Edit::default(),
                    wide: Edit::default(),
                    high: Edit::default(),
                    days: Edit::default(),
                    sure: None,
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
                if theme.animations {
                    // Inhalt gleitet beim Oeffnen leicht nach oben ein.
                    s.layer.visual.SetOffsetY(&s.gfx.ease(28.0 * s.scale, 0.0, 0.28)?)?;
                    s.layer.animate_opacity(&s.gfx.ease(0.0, 1.0, 0.2)?)?;
                    s.gfx.commit()?;
                }
                crate::window::show_own(hwnd);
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
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
            let a = mi.rcWork;
            let mut r = RECT::default();
            AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), (self.scale * 96.0) as u32)?;
            // Auf kleinen Bildschirmen etwas verkleinern, damit alles erreichbar bleibt.
            let room = (a.bottom - a.top - (r.bottom - r.top)) as f32;
            let wide = (a.right - a.left - (r.right - r.left)) as f32;
            if room > 0.0 && wide > 0.0 {
                self.scale = self.scale.min(room / H).min(wide / W);
            }
            r.right += self.px(W) as i32;
            r.bottom += self.px(H) as i32;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (x, y) = at.unwrap_or_else(|| {
                (a.left + ((a.right - a.left - w) / 2).max(0), a.top + ((a.bottom - a.top - h) / 2).max(0))
            });
            SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE)
        }
    }

    pub fn dpi_changed(&mut self, dpi: u32, x: i32, y: i32) -> Result<()> {
        self.scale = dpi as f32 / 96.0;
        self.icons.borrow_mut().clear();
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

    pub fn set_accent(&mut self, c: D2D1_COLOR_F) -> Result<()> {
        if self.theme.accent == c {
            return Ok(());
        }
        self.theme.accent = c;
        self.paint()
    }

    fn fill_fields(&mut self) {
        self.percent.set(&self.cfg.percent.to_string());
        self.hex.set(&self.cfg.accent.map(hex).unwrap_or_default());
        self.kill_key.set(&self.cfg.kill_key);
        self.file_key.set(&self.cfg.file_key);
        self.resume.set(&self.cfg.resume.to_string());
        self.wide.set(&self.cfg.size.0.to_string());
        self.high.set(&self.cfg.size.1.to_string());
        self.days.set(&self.cfg.clip_days.to_string());
        let deg = |v: Option<f64>| v.map(|v| if lang::en() { v.to_string() } else { v.to_string().replace('.', ",") }).unwrap_or_default();
        let (a, b) = match self.shown {
            Auto::Sun => (deg(self.cfg.lat), deg(self.cfg.lon)),
            _ => (format_time(self.cfg.light_at), format_time(self.cfg.dark_at)),
        };
        self.a.set(&a);
        self.b.set(&b);
        let edit = |s: &str, lines| {
            let mut e = Edit { lines, ..Default::default() };
            e.set(s);
            e
        };
        let both = |s: &Snippet| (edit(&s.name, false), edit(&s.text.replace('\n', &snippets::BREAK.to_string()), true));
        self.texts = self.cfg.snippets.iter().map(both).collect();
        self.names = self.rows.iter().map(|(id, title)| edit(self.short(id, title).map_or("", |n| &n.own), false)).collect();
        self.first = self.first.min(self.count().saturating_sub(SHOWN));
    }

    fn short(&self, id: &str, title: &str) -> Option<&Name> {
        names::find(&self.cfg.names, id, title, |x| self.programs.iter().any(|p| p.0 == x))
    }

    /// Neue Liste der Programme. `true` = sie hat sich geaendert.
    pub fn set_programs(&mut self, list: Vec<(String, String)>) -> bool {
        if list == self.programs {
            return false;
        }
        // Nur die Tabelle mit den Kuerzeln ordnet sich neu, anderswo bleibt die Auswahl.
        if self.tab == Tab::Names && !self.searching() {
            self.move_focus(None);
        }
        self.programs = list;
        self.arrange();
        true
    }

    /// Stellt die Zeilen passend zum Suchfeld zusammen, die mit Kuerzel stehen oben.
    fn arrange(&mut self) {
        let q = self.filter.string();
        let q = q.trim();
        // Kuerzel von Programmen, die es nicht mehr gibt, muss man noch loeschen koennen.
        let known = |n: &&Name| !self.programs.iter().any(|p| p.0 == n.id || p.1 == n.title);
        let gone = self.cfg.names.iter().filter(known).map(|n| (n.id.clone(), n.title.clone()));
        let score = |(id, title): (String, String)| {
            let own = self.short(&id, &title);
            let s = if q.is_empty() {
                own.is_some() as i32 as f32
            } else {
                let name = search::score(q, &search::normalize(&title));
                name.into_iter().chain(own.and_then(|n| n.score(q))).max_by(f32::total_cmp)?
            };
            Some((s, (id, title)))
        };
        let mut all: Vec<_> = self.programs.iter().cloned().chain(gone).filter_map(score).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.rows = all.into_iter().map(|x| x.1).collect();
        self.first = 0;
        self.fill_fields();
    }

    fn icon_size(&self) -> u32 {
        self.px(ICON)
    }

    /// Symbole, die fuer die sichtbaren Zeilen noch fehlen, und ihre Groesse
    pub fn missing_icons(&mut self) -> (Vec<String>, u32) {
        let mut ids = Vec::new();
        if self.tab == Tab::Names {
            let have = self.icons.borrow();
            let shown = self.rows.iter().skip(self.first).take(SHOWN).map(|r| &r.0);
            ids.extend(shown.filter(|id| !have.contains_key(actions::owner(id)) && crate::commands::by_id(id).is_none()).map(|id| actions::owner(id).to_string()));
        }
        self.asked = ids.iter().cloned().collect();
        (ids, self.icon_size())
    }

    /// Nimmt ein Symbol an, wenn es fuer dieses Fenster bestellt war.
    pub fn put_icon(&mut self, id: &str, size: u32, px: &mut Option<Pixels>) -> bool {
        if !self.asked.remove(id) {
            return false;
        }
        // Inzwischen auf einem Monitor mit anderer Skalierung: verwerfen.
        if size == self.icon_size() {
            self.icons.borrow_mut().insert(id.into(), px.take().map_or(Icon::Missing, Icon::Raw));
        }
        true
    }

    /// Hat diese sichtbare Zeile ein Kuerzel?
    fn filled(&self, r: usize) -> bool {
        self.names.get(self.first + r).is_some_and(|e| !e.text.is_empty())
    }

    fn field(&mut self, c: Ctl) -> Option<&mut Edit> {
        match c {
            Ctl::Percent => Some(&mut self.percent),
            Ctl::FileKey => Some(&mut self.file_key),
            Ctl::KillKey => Some(&mut self.kill_key),
            Ctl::Hex => Some(&mut self.hex),
            Ctl::Resume => Some(&mut self.resume),
            Ctl::Wide => Some(&mut self.wide),
            Ctl::High => Some(&mut self.high),
            Ctl::ClipDays => Some(&mut self.days),
            Ctl::FieldA => Some(&mut self.a),
            Ctl::FieldB => Some(&mut self.b),
            Ctl::Filter => Some(&mut self.filter),
            Ctl::Try => Some(&mut self.sum),
            Ctl::Find => Some(&mut self.find),
            Ctl::Name(r) if self.tab == Tab::Names => self.names.get_mut(self.first + r as usize),
            Ctl::Name(r) => self.texts.get_mut(self.first + r as usize).map(|t| &mut t.0),
            Ctl::Text(r) => self.texts.get_mut(self.first + r as usize).map(|t| &mut t.1),
            _ => None,
        }
    }

    fn valid(&self, c: Ctl) -> bool {
        let sun = self.shown == Auto::Sun;
        let ok = |e: &Edit, max| if sun { parse_coord(&e.string(), max).is_some() } else { parse_time(&e.string()).is_some() };
        match c {
            Ctl::Percent => self.percent.string().trim().parse().is_ok_and(|p: i32| (50..=100).contains(&p)),
            Ctl::Resume => parse_resume(&self.resume.string()).is_some(),
            Ctl::Wide => within(&self.wide, WIDE).is_some(),
            Ctl::High => within(&self.high, HIGH).is_some(),
            Ctl::ClipDays => parse_days(&self.days.string()).is_some(),
            Ctl::FileKey => valid_key(self.file_key.string().trim()),
            Ctl::Hex => self.hex.string().trim().is_empty() || parse_color(&self.hex.string()).is_some(),
            Ctl::KillKey => valid_key(self.kill_key.string().trim()),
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
        self.cfg.resume = parse_resume(&self.resume.string()).unwrap_or(old.resume);
        self.cfg.size = (within(&self.wide, WIDE).unwrap_or(old.size.0), within(&self.high, HIGH).unwrap_or(old.size.1));
        self.cfg.clip_days = parse_days(&self.days.string()).unwrap_or(old.clip_days);
        if self.valid(Ctl::Hex) {
            self.cfg.accent = parse_color(&self.hex.string());
        }
        if self.valid(Ctl::KillKey) {
            self.cfg.kill_key = self.kill_key.string().trim().into();
        }
        if self.valid(Ctl::FileKey) {
            self.cfg.file_key = self.file_key.string().trim().into();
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
        for (s, (n, t)) in self.cfg.snippets.iter_mut().zip(&self.texts) {
            s.name = n.string().trim().into();
            s.text = t.string().replace(snippets::BREAK, "\n");
        }
        if self.tab == Tab::Names {
            let programs = &self.programs;
            for ((id, title), e) in self.rows.iter().zip(&self.names) {
                names::set(&mut self.cfg.names, id, title, &e.string(), |x| programs.iter().any(|p| p.0 == x));
            }
        }
        self.cfg != old
    }

    /// Zeilen in der Tabelle der gezeigten Seite
    fn count(&self) -> usize {
        if self.tab == Tab::Names { self.names.len() } else { self.texts.len() }
    }

    /// Sichtbare Zeilen davon
    fn lines(&self) -> usize {
        self.count().saturating_sub(self.first).min(SHOWN)
    }

    /// Zeigt die Textbausteine ab `first`. Der Fokus haengt an der Zeile und wird deshalb vorher geloest.
    fn bar(&self) -> Option<Bar> {
        let top = match self.tab {
            _ if self.searching() => return None,
            Tab::Names => N_TOP,
            Tab::Texts => T_TOP,
            _ => return None,
        };
        Bar::new(top, T_STEP * SHOWN as f32 - 6.0, SHOWN as f32, self.count() as f32)
    }

    /// Steht die Maus auf der Bildlaufleiste?
    fn bar_at(&self, x: i32, y: i32) -> Option<Bar> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let top = if self.tab == Tab::Names { N_TOP } else { T_TOP };
        let near = (W - 20.0..W).contains(&x) && (top..top + T_STEP * SHOWN as f32).contains(&y);
        if near { self.bar() } else { None }
    }

    /// Die Liste folgt der Maus, Zeile fuer Zeile.
    fn pull(&mut self, y: i32) {
        if let Some(((g, _), b)) = self.grab.zip(self.bar()) {
            let to = b.pull(g, y as f32 / self.scale);
            self.grab = Some((g, to));
            self.first = to.round() as usize;
        }
    }

    fn scroll(&mut self, first: usize) -> Reply {
        let r = self.move_focus(None);
        self.first = first.min(self.count().saturating_sub(SHOWN));
        r
    }

    /// Scrollt so, dass Textbaustein `i` zu sehen ist, und setzt den Fokus auf die Spalte von `c`.
    fn go_to(&mut self, i: usize, c: Ctl) -> Reply {
        let first = self.first.min(i).max((i + 1).saturating_sub(SHOWN));
        let a = self.scroll(first);
        let b = self.move_focus(Some(c.in_line(i - self.first)));
        if let Reply::None = a { b } else { a }
    }

    pub fn wheel(&mut self, delta: i16) -> Reply {
        let max = self.count().saturating_sub(SHOWN);
        // Die Liste der Programme ist lang.
        let step = if self.tab == Tab::Names && delta.unsigned_abs() >= 120 { 3 } else { 1 };
        let to = if delta > 0 { self.first.saturating_sub(step) } else { (self.first + step).min(max) };
        if !matches!(self.tab, Tab::Texts | Tab::Names) || to == self.first || self.recording.is_some() || self.grab.is_some() || self.searching() {
            return Reply::None;
        }
        self.pressed = None;
        self.scroll(to)
    }

    fn add(&mut self) -> Reply {
        if self.cfg.snippets.len() >= snippets::MAX {
            self.message = tr("Mehr als 50 Snippets gehen nicht.");
            return Reply::None;
        }
        self.commit();
        // Ein noch leerer Baustein genuegt.
        let i = self.cfg.snippets.iter().position(Snippet::is_empty).unwrap_or_else(|| {
            self.cfg.snippets.push(Snippet::default());
            self.cfg.snippets.len() - 1
        });
        self.fill_fields();
        self.go_to(i, Ctl::Name(0));
        Reply::Changed
    }

    fn remove(&mut self, line: usize) -> Reply {
        self.commit();
        let i = self.first + line;
        if self.tab == Tab::Names {
            let own = self.rows.get(i).and_then(|(id, title)| self.short(id, title).cloned());
            if let (Some(n), Some(e)) = (own, self.names.get_mut(i)) {
                e.set("");
                self.gone = Some((i, Gone::Name(n)));
                self.message = tr("Gelöscht. Strg+Z holt das Kürzel zurück.");
                self.move_focus(None);
            }
            return Reply::Changed;
        }
        if i < self.cfg.snippets.len() {
            let s = self.cfg.snippets.remove(i);
            if !s.is_empty() {
                self.gone = Some((i, Gone::Text(s)));
                self.message = tr("Gelöscht. Strg+Z holt das Snippet zurück.");
            }
            self.fill_fields();
            self.move_focus(None);
        }
        Reply::Changed
    }

    fn undo(&mut self) -> Reply {
        let Some((i, s)) = self.gone.take() else { return Reply::None };
        self.commit();
        let i = match s {
            Gone::Text(s) => {
                let i = i.min(self.cfg.snippets.len());
                self.cfg.snippets.insert(i, s);
                i
            }
            Gone::Name(n) => {
                // Nach einer neuen Suche steht das Programm vielleicht woanders.
                let at = self.rows.iter().position(|r| r.0 == n.id || r.1 == n.title);
                self.cfg.names.push(n);
                match at {
                    Some(at) => at,
                    None => return Reply::Changed,
                }
            }
        };
        self.fill_fields();
        self.go_to(i, Ctl::Name(0));
        Reply::Changed
    }

    /// Bedienelemente von oben nach unten; die Reihenfolge gilt auch fuer Tab.
    fn controls(&self) -> Vec<(Ctl, D2D_RECT_F)> {
        let open = self.cfg.auto != Auto::Off;
        let mut v = vec![(Ctl::Find, FIND)];
        v.extend(Self::tabs());
        if self.searching() {
            v.extend(Self::hit_places(self.hits.len()));
            return v;
        }
        v.extend(Self::places(self.tab, if open { 1.0 } else { 0.0 }));
        v.retain(|c| open || !matches!(c.0, Ctl::FieldA | Ctl::FieldB));
        v.retain(|c| c.0.line().is_none_or(|r| r < self.lines()));
        v.retain(|c| !matches!(c.0, Ctl::Drop(r) if self.tab == Tab::Names && !self.filled(r as usize)));
        v.retain(|c| self.cfg.auto == Auto::Sun || c.0 != Ctl::Here);
        // Ohne Kompakt-Modus hat der Favoriten-Schalter keine Wirkung.
        v.retain(|c| self.cfg.glass != GLASS || c.0 != Ctl::Reset);
        v.retain(|c| self.cfg.round != ROUND || c.0 != Ctl::ResetRound);
        v.retain(|c| self.cfg.size != SIZE || c.0 != Ctl::ResetSize);
        v.retain(|c| self.cfg.compact || c.0 != Ctl::Favorites);
        v
    }

    fn tabs() -> Vec<(Ctl, D2D_RECT_F)> {
        let at = |i: usize| TABS_TOP + TAB_H * i as f32;
        TABS.iter().enumerate().map(|(i, t)| (Ctl::Tab(t.0), rect(10.0, at(i), SIDE - 4.0, at(i) + TAB_H - 4.0))).collect()
    }

    fn hit_places(n: usize) -> impl Iterator<Item = (Ctl, D2D_RECT_F)> {
        let at = |i: usize| TOP + STEP * i as f32;
        (0..n.min(HITS)).map(move |i| (Ctl::Hit(i as u8), rect(M, at(i), W - EDGE, at(i) + ROW)))
    }

    /// Steht etwas im Suchfeld, zeigt die Seite Treffer statt der Kategorie.
    fn searching(&self) -> bool {
        !self.find.string().trim().is_empty()
    }

    /// Nach jeder Aenderung im Suchfeld. `was` = vorher waren schon Treffer zu sehen.
    fn seek(&mut self, was: bool) {
        let q = self.find.string();
        let mut all: Vec<_> = if q.trim().is_empty() { Vec::new() } else { spots().filter_map(|s| Some((s.score(&q)?, s))).collect() };
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.hits = all.into_iter().map(|x| x.1).take(HITS).collect();
        self.pick = 0;
        if self.searching() != was {
            self.side = 1.0;
            let n = self.secs(NORMAL);
            self.a_page.restart(0.0, 1.0, n);
        }
    }

    /// Frage nach einem Kurs im Feld zum Ausprobieren
    fn quote(&self) -> Option<crate::quotes::Quote> {
        let q = self.sum.string();
        crate::quotes::find(&q).filter(|_| self.cfg.quotes && crate::units::answer(&q).is_none())
    }

    fn end_search(&mut self) {
        let was = self.searching();
        self.find.set("");
        self.seek(was);
        if let Some(o) = self.hover.take_if(|h| matches!(h, Ctl::Hit(_))) {
            self.a_hover[o.index()] = Anim::new(0.0);
        }
    }

    /// Springt zur gefundenen Einstellung und rahmt sie ein.
    fn open_hit(&mut self, n: usize) -> Reply {
        let Some(s) = self.hits.get(n) else { return Reply::None };
        let (tab, ctl) = (s.tab, s.ctl);
        let a = self.show_tab(tab);
        // Manches gibt es nur zusammen mit einer anderen Einstellung, dann dorthin.
        let other = match ctl {
            Ctl::Favorites => Ctl::Mode(true),
            Ctl::Here => Ctl::Auto,
            c => c,
        };
        let there = self.controls().iter().any(|c| c.0 == ctl);
        let b = self.move_focus(Some(if there { ctl } else { other }));
        self.ring = true;
        if let Reply::None = a { b } else { a }
    }

    /// `expand`: wie weit die Zeile mit den Feldern aufgeklappt ist (0 bis 1).
    fn places(tab: Tab, expand: f32) -> Vec<(Ctl, D2D_RECT_F)> {
        let r = W - EDGE - 14.0;
        // Alles steht mittig in seiner Zeile, `y` ist deren Oberkante.
        let wide = |c, y: f32, left: f32, right: f32| (c, rect(r - left, y + 12.0, r - right, y + 44.0));
        let switch = |c, y: f32| (c, rect(r - 40.0, y + 18.0, r, y + 38.0));
        let row = |n: f32| TOP + STEP * n;
        match tab {
            Tab::General => vec![
                wide(Ctl::Hotkey, row(0.0), 208.0, 0.0),
                switch(Ctl::Autostart, row(1.0)),
                switch(Ctl::Web, row(2.0)),
                wide(Ctl::Export, row(3.0), 208.0, 108.0),
                wide(Ctl::Import, row(3.0), 100.0, 0.0),
                wide(Ctl::Lang, row(4.0), 270.0, 0.0),
                (Ctl::Latest, rect(r - 208.0, H - 40.0, r, H - 10.0)),
            ],
            Tab::Windows => vec![wide(Ctl::Percent, row(0.0), 64.0, 0.0), wide(Ctl::KillKey, row(1.0), 64.0, 0.0)],
            Tab::View => {
                let below = TOP + MODE_H + STEP - ROW;
                vec![
                    (Ctl::Mode(true), rect(r - 210.0, TOP + 10.0, r - 112.0, TOP + 100.0)),
                    (Ctl::Mode(false), rect(r - 98.0, TOP + 10.0, r, TOP + 100.0)),
                    switch(Ctl::Favorites, below),
                    wide(Ctl::Glass, below + STEP, 208.0, 0.0),
                    wide(Ctl::Reset, below + STEP, 316.0, 216.0),
                    wide(Ctl::Round, below + 2.0 * STEP, 208.0, 0.0),
                    wide(Ctl::ResetRound, below + 2.0 * STEP, 316.0, 216.0),
                    wide(Ctl::Accent, below + 3.0 * STEP, 104.0 + SWATCH * SWATCHES as f32, 104.0),
                    wide(Ctl::Hex, below + 3.0 * STEP, 92.0, 0.0),
                    wide(Ctl::Wide, below + 4.0 * STEP, 152.0, 88.0),
                    wide(Ctl::High, below + 4.0 * STEP, 64.0, 0.0),
                    wide(Ctl::ResetSize, below + 4.0 * STEP, 316.0, 216.0),
                    wide(Ctl::Resume, below + 5.0 * STEP, 64.0, 0.0),
                ]
            }
            Tab::Texts => {
                let mut v = Vec::new();
                for n in 0..SHOWN as u8 {
                    let y = T_TOP + T_STEP * n as f32;
                    for (c, a, b) in [
                        (Ctl::Name(n), 0.0, 140.0),
                        (Ctl::Text(n), 148.0, 456.0),
                        (Ctl::Key(n), 464.0, 632.0),
                        (Ctl::Drop(n), 640.0, 672.0),
                    ] {
                        v.push((c, rect(M + a, y, M + b, y + 32.0)));
                    }
                }
                v.push((Ctl::New, rect(W - EDGE - 168.0, H - 40.0, W - EDGE, H - 10.0)));
                v
            }
            Tab::Names => {
                let mut v = vec![(Ctl::Filter, rect(M, BAR + 4.0, M + 632.0, BAR + 36.0))];
                for n in 0..SHOWN as u8 {
                    let y = N_TOP + T_STEP * n as f32;
                    v.push((Ctl::Name(n), rect(M + 452.0, y, M + 632.0, y + 32.0)));
                    v.push((Ctl::Drop(n), rect(M + 640.0, y, M + 672.0, y + 32.0)));
                }
                v
            }
            Tab::Clips => vec![
                switch(Ctl::ClipsOn, row(0.0)),
                wide(Ctl::ClipKey, row(1.0), 208.0, 0.0),
                wide(Ctl::WinV, row(2.0), 208.0, 0.0),
                wide(Ctl::ClipDays, row(3.0), 64.0, 0.0),
                wide(Ctl::Wipe, row(4.0), 208.0, 0.0),
            ],
            Tab::Games => vec![
                switch(Ctl::GamesOn, row(0.0)),
                wide(Ctl::GamesKey, row(1.0), 208.0, 0.0),
                wide(Ctl::AddGame, row(2.0), 208.0, 0.0),
                wide(Ctl::ResetGames, row(3.0), 208.0, 0.0),
            ],
            Tab::Acts => (0..GROUPS.len()).map(|n| switch(Ctl::Act(n as u8), row(n as f32))).collect(),
            Tab::Files => vec![wide(Ctl::FileKey, row(0.0), 64.0, 0.0), switch(Ctl::FileNow, row(1.0)), wide(Ctl::Reindex, row(2.0), 208.0, 0.0)],
            Tab::Calc => {
                let mut v = vec![(Ctl::Try, rect(M + 14.0, TOP + 12.0, M + 334.0, TOP + 44.0))];
                let web = sample_card(S_WEB / 4);
                v.push((Ctl::Quotes, rect(web.right - 54.0, web.top + 8.0, web.right - 14.0, web.top + 28.0)));
                for n in 0..SAMPLES.len() * 4 {
                    let c = sample_card(n / 4);
                    let y = c.top + 32.0 + S_ROW * (n % 4) as f32;
                    v.push((Ctl::Sample(n as u8), rect(c.left + 6.0, y, c.right - 6.0, y + S_ROW)));
                }
                v
            }
            Tab::Design => {
                let y = row(1.0) - 12.0 * (1.0 - expand);
                let mut v = vec![
                    wide(Ctl::Auto, row(0.0), 270.0, 0.0),
                    (Ctl::FieldA, rect(M + 96.0, y + 12.0, M + 206.0, y + 44.0)),
                    (Ctl::FieldB, rect(M + 326.0, y + 12.0, M + 436.0, y + 44.0)),
                    wide(Ctl::Here, y, 120.0, 0.0),
                ];
                for dark in [false, true] {
                    let y = row(1.0 + expand + dark as i32 as f32);
                    v.push(wide(Ctl::Wall(dark), y, 270.0, 40.0));
                    v.push(wide(Ctl::Clear(dark), y, 32.0, 0.0));
                }
                v
            }
        }
    }

    fn has_winv(&self) -> bool {
        crate::winv::taken(self.cfg.clip_key)
    }

    fn status(&self) -> String {
        let sun = self.cfg.auto == Auto::Sun;
        if !self.message.is_empty() {
            return self.message.into();
        }
        let place = self.cfg.lat.is_some() && self.cfg.lon.is_some();
        match self.tab {
            _ if self.searching() => return if self.hits.is_empty() { "" } else { tr("Enter öffnet die Einstellung, Esc leert die Suche.") }.into(),
            Tab::General => return concat!("Husch ", env!("CARGO_PKG_VERSION")).into(),
            Tab::View | Tab::Windows => return String::new(),
            Tab::Acts => return tr("Im Suchfenster zeigen Strg+K oder ein Rechtsklick auf ein Programm alle seine Aktionen.").into(),
            Tab::Names => return tr("Das Kürzel im Suchfenster tippen, dann steht das Programm oben. Dort geht es auch mit Strg+N.").into(),
            Tab::Files => return tr("Gesucht wird in den Namen von Dateien und Ordnern auf allen festen Laufwerken.").into(),
            Tab::Calc => return tr("Das alles geht direkt im Suchfenster, dort kopiert Enter das Ergebnis. Kurse öffnet erst Enter, im Browser bei Google.").into(),
            Tab::Games => {
                return match self.recording {
                    Some(_) => tr("Tasten drücken. Entf entfernt die Kombination, Esc bricht ab."),
                    None if self.busy.contains(&self.cfg.games_key) => tr("Rot: Diese Tasten hat schon ein anderes Programm, bitte andere nehmen."),
                    None => tr("Im Suchfenster macht Strg+G aus jeder App oder Datei ein Spiel, oder wieder keins."),
                }
                .into();
            }
            Tab::Clips => {
                return match self.recording {
                    Some(_) => tr("Tasten drücken. Entf entfernt die Kombination, Esc bricht ab."),
                    None if self.busy.contains(&self.cfg.clip_key) => tr("Rot: Diese Tasten hat schon ein anderes Programm, bitte andere nehmen."),
                    None => tr("Verschlüsselt auf diesem PC, von Dateien nur der Pfad. Als geheim Markiertes wird nicht gemerkt."),
                }
                .into();
            }
            Tab::Texts => {
                return match self.recording {
                    Some(_) => tr("Tasten drücken. Entf entfernt die Kombination, Esc bricht ab."),
                    None if self.cfg.snippets.iter().any(|s| self.busy.contains(&s.hotkey)) => tr("Rot: Diese Tasten hat schon ein anderes Programm, bitte andere nehmen."),
                    None => tr("Umschalt+Enter macht eine neue Zeile. Bitte keine Passwörter speichern."),
                }
                .into();
            }
            Tab::Design => {}
        }
        if sun && !place && schedule::sun_today(&self.cfg).is_none() {
            return tr("Bitte Breiten- und Längengrad eintragen, z. B. 52,5 und 13,4. Bleibt nur auf diesem PC.").into();
        }
        let about = if sun && !place { tr(" Geschätzt, genauer mit „Standort holen“.") } else { "" };
        match schedule::around(&self.cfg, schedule::now()).1 {
            Some((t, dark)) => {
                let kind = if dark { say!("dunkel", "dark") } else { say!("hell", "light") };
                say!("Nächster Wechsel: {kind} um {} Uhr.{about}", "Next switch: {kind} at {}.{about}", schedule::clock(t))
            }
            None => tr("Kein automatischer Wechsel. Die Bilder gelten auch beim Umschalten per Befehl.").into(),
        }
    }

    fn animating(&self) -> bool {
        let all = [self.a_switch, self.a_mode, self.a_fav, self.a_now, self.a_clips, self.a_games, self.a_quotes, self.a_web, self.a_seg, self.a_lang, self.a_expand, self.a_swap, self.a_tab, self.a_page];
        all.iter().chain(&self.a_acts).chain(&self.a_hover).chain(&self.a_press).chain(&self.a_focus).any(Anim::active)
    }

    pub fn paint(&mut self) -> Result<()> {
        // Vor dem Zeichnen fragen, damit nach dem Ende noch das letzte Bild kommt.
        self.moving = self.animating();
        let (w, h) = (self.px(W), self.px(H));
        let expand = self.a_expand.get();
        let searching = self.searching();
        let mut ctl = if searching { Self::hit_places(self.hits.len()).collect() } else { Self::places(self.tab, expand) };
        ctl.retain(|c| c.0.line().is_none_or(|r| r < self.lines()));
        ctl.retain(|c| !matches!(c.0, Ctl::Drop(r) if self.tab == Tab::Names && !self.filled(r as usize)));
        // Zuletzt, denn das Suchfeld bewegt sich nicht mit der Seite.
        ctl.push((Ctl::Find, FIND));
        let (texts, names, rows, from, busy) = (&self.texts, &self.names, &self.rows, self.first, &self.busy);
        let (tab, at_tab, page, side) = (self.tab, self.a_tab.get(), self.a_page.get(), self.side);
        let (bar, grab, on_bar) = (self.bar(), self.grab, self.on_bar);
        let status = self.status();
        let ok = |c| self.valid(c);
        let valid = [ok(Ctl::Percent), ok(Ctl::FieldA), ok(Ctl::FieldB), ok(Ctl::FileKey), ok(Ctl::Resume), ok(Ctl::ClipDays), ok(Ctl::Wide), ok(Ctl::High), ok(Ctl::KillKey), ok(Ctl::Hex)];
        let (g, t, cfg) = (&self.gfx, self.theme, &self.cfg);
        let pick = |d: f32, l: D2D1_COLOR_F| if t.dark { rgba(0xFFFFFF, d) } else { l };
        // Farben der WinUI-Bedienelemente: normal, unter der Maus, gedrueckt
        let card = pick(0.05, rgba(0xFFFFFF, 0.70));
        let fill = [pick(0.061, rgba(0xFFFFFF, 0.70)), pick(0.095, rgba(0xF9F9F9, 0.50)), pick(0.033, rgba(0xF0F0F0, 0.35))];
        let border = pick(0.09, rgba(0, 0.10));
        let on_accent = if t.dark { rgba(0, 1.0) } else { rgba(0xFFFFFF, 1.0) };
        let (focus, ring, rec) = (self.focus, self.ring, self.recording);
        let (switch, seg, lang_seg, swap, hover_seg) = (self.a_switch.get(), self.a_seg.get(), self.a_lang.get(), self.a_swap.get(), self.hover_seg);
        let (mode, favorites, now, clips) = (self.a_mode.get(), self.a_fav.get(), self.a_now.get(), self.a_clips.get());
        let sure = self.sure.map(|s| s.0);
        let has_winv = self.has_winv();
        let web = self.quote().is_some();
        let (games, quotes, find_web) = (self.a_games.get(), self.a_quotes.get(), self.a_web.get());
        let acts = self.a_acts.map(|a| a.get());
        let marks_note = match self.marks {
            (0, 0) => tr("Noch nichts selbst markiert").to_string(),
            (on, 0) => say!("{on} hinzugefügt", "{on} added"),
            (0, off) => say!("{off} ausgeblendet", "{off} hidden"),
            (on, off) => say!("{on} hinzugefügt, {off} ausgeblendet", "{on} added, {off} hidden"),
        };
        let accent_note = match swatch(self.cfg.accent) {
            Some(0) => tr("Von Windows"),
            Some(n) => tr(COLORS[n - 1].0),
            _ => tr("Eigene Farbe"),
        };
        let index_text = if self.index.0 { tr("Wird aufgebaut …") } else { tr("Neu aufbauen") };
        let index_note = match self.index.1 {
            Some(t) => say!("Zuletzt {}. Sonst einmal am Tag von allein", "Last built {}. Otherwise once a day by itself", schedule::ago(schedule::now() - t).trim_end_matches('.')),
            None => tr("Noch keiner vorhanden").into(),
        };
        let key = &self.cfg.file_key;
        let now_note = if !self.cfg.file_now {
            say!("Aus: erst nach {key} und Leertaste", "Off: only after {key} and Space")
        } else if key.starts_with(|c: char| c.is_alphanumeric() || "(+-,.√".contains(c)) {
            say!("Achtung: Suchen, die mit {key} beginnen, gehen dann nicht", "Note: searches starting with {key} will not work then")
        } else {
            say!("Ohne Leertaste, direkt nach {key}", "Without Space, right after {key}")
        };
        let value = |a: &[Anim; Ctl::COUNT]| a.map(|x| x.get());
        let (hov, prs, foc) = (value(&self.a_hover), value(&self.a_press), value(&self.a_focus));
        let (body, small, center, note) = (&self.body, &self.small, &self.center, &self.note);
        let (head, icon, icons) = (&self.head, &self.icon, &self.icons);
        let (ep, ea, eb, ek, er, ed) = (&self.percent, &self.a, &self.b, &self.file_key, &self.resume, &self.days);
        let sun = self.shown == Auto::Sun;
        let caret = self.active && self.caret_on;
        let here_text = if self.locating { tr("Suche …") } else { tr("Standort holen") };

        self.layer.draw(g, w, h, self.scale, |c: &Canvas| {
            if !t.transparency {
                c.fill(rect(0.0, 0.0, W, H), 0.0, if t.dark { rgba(0x202020, 1.0) } else { rgba(0xF3F3F3, 1.0) });
            }
            let tabs = Self::tabs();
            // Die Markierung gleitet zur neuen Kategorie.
            let first = tabs[0].1;
            let y = first.top + TAB_H * at_tab;
            if !searching {
                c.fill(rect(first.left, y, first.right, y + first.bottom - first.top), 5.0, t.select());
                c.fill(rect(first.left, y + 10.0, first.left + 3.0, y + 26.0), 1.5, t.accent);
            }
            for (n, ((k, r), (_, glyph, name))) in tabs.iter().zip(TABS).enumerate() {
                let i = k.index();
                let near = if searching { 0.0 } else { (1.0 - (at_tab - n as f32).abs()).clamp(0.0, 1.0) };
                let hl = t.select();
                c.fill(*r, 5.0, D2D1_COLOR_F { a: hl.a * 0.6 * hov[i] * (1.0 - near) * (1.0 - 0.4 * prs[i]), ..hl });
                c.text(&glyph.to_string(), icon, rect(r.left + 8.0, r.top, r.left + 40.0, r.bottom), mix(t.text2(), t.accent, near));
                c.text(tr(name), body, rect(r.left + 46.0, r.top, r.right, r.bottom), mix(t.text2(), t.text(), near));
                if ring && focus == Some(*k) {
                    c.stroke(rect(r.left + 1.0, r.top + 1.0, r.right - 1.0, r.bottom - 1.0), 6.0, 2.0, t.text());
                }
            }
            c.page(side * 16.0 * (1.0 - page), page);
            c.text(if searching { tr("Suchergebnisse") } else { tr(TABS[tab as usize].2) }, head, rect(M, 14.0, W - EDGE, BAR - 6.0), t.text());
            let row_h = |y: f32, h: f32, title: &str, sub: &str| {
                let r = rect(M, y, W - EDGE, y + h);
                c.fill(r, 6.0, card);
                c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 6.0, 1.0, pick(0.04, rgba(0, 0.05)));
                let (x, y) = (M + 14.0, y + (h - ROW) / 2.0);
                if sub.is_empty() {
                    c.text(title, body, rect(x, y, M + 416.0, y + ROW), t.text());
                } else {
                    c.text(title, body, rect(x, y + 7.0, M + 416.0, y + 29.0), t.text());
                    c.text(sub, small, rect(x, y + 28.0, M + 416.0, y + 48.0), t.text2());
                }
            };
            let row = |y: f32, title: &str, sub: &str| row_h(y, ROW, title, sub);
            let nth = |n: f32| TOP + STEP * n;
            // Beim Aufklappen nur zeigen, was schon Platz hat, sonst ueberlappen sich Zeilen.
            let gap = rect(0.0, nth(1.0) - 3.0, W, nth(1.0) - 3.0 + STEP * expand);
            match tab {
                _ if searching => {
                    if self.hits.is_empty() {
                        c.text(tr("Keine Treffer"), body, rect(M + 2.0, TOP, W - EDGE, TOP + 32.0), t.text2());
                    }
                }
                Tab::General => {
                    row(nth(0.0), tr("Husch öffnen"), if note.is_empty() { tr("Tastenkombination, gilt überall in Windows") } else { note });
                    row(nth(1.0), tr("Mit Windows starten"), tr("Wartet dann unsichtbar neben der Uhr"));
                    row(nth(2.0), tr("Im Web suchen, wenn nichts passt"), tr("Mit deinem Standardbrowser und dessen Suchmaschine"));
                    row(nth(3.0), tr("Einstellungen übertragen"), tr("Als Datei, zum Beispiel für ein zweites Gerät"));
                    row(nth(4.0), tr("Sprache"), tr("Automatisch nimmt die Sprache von Windows"));
                }
                Tab::Windows => {
                    row(nth(0.0), tr("Größe bei „Fast maximieren“"), tr("In Prozent des Bildschirms, 50 bis 100"));
                    row(nth(1.0), tr("Kürzel zum Beenden von Programmen"), tr("Im Suchfeld eintippen, dann Leertaste und den Namen"));
                }
                Tab::View => {
                    row_h(TOP, MODE_H, tr("Fenstermodus"), tr("Ansicht beim Öffnen von Husch"));
                    let y = TOP + MODE_H + STEP - ROW;
                    c.alpha.set(0.4 + 0.6 * mode);
                    row(y, tr("Favoriten im Kompakt-Modus"), tr("Angepinntes als Symbole im Suchfeld"));
                    c.alpha.set(1.0);
                    let sub = if t.transparency { tr("Wie weit der Hintergrund durchscheint") } else { tr("In Windows sind Transparenzeffekte ausgeschaltet") };
                    row(y + STEP, tr("Transparenz des Suchfensters"), sub);
                    row(y + 2.0 * STEP, tr("Ecken des Suchfensters"), tr("Von eckig bis ganz rund"));
                    row(y + 3.0 * STEP, tr("Akzentfarbe"), accent_note);
                    row(y + 4.0 * STEP, tr("Größe des Suchfensters"), tr("Breite × Höhe, oder einfach am Rand ziehen"));
                    let top = y + 4.0 * STEP;
                    c.text("×", center, rect(W - EDGE - 14.0 - 88.0, top, W - EDGE - 14.0 - 64.0, top + ROW), t.text2());
                    row(y + 5.0 * STEP, tr("Nach dem Schließen im Untermenü bleiben"), tr("Sekunden, höchstens 120. Bei 0 immer zur Startseite"));
                }
                Tab::Files => {
                    row(nth(0.0), tr("Kürzel für die Dateisuche"), tr("Im Suchfeld eintippen, 1 bis 5 Zeichen"));
                    row(nth(1.0), tr("Dateisuche sofort öffnen"), &now_note);
                    row(nth(2.0), tr("Datei-Index"), &index_note);
                }
                Tab::Calc => {
                    row(TOP, "", "");
                    let at = rect(M + 348.0, TOP, W - EDGE - 14.0, TOP + ROW);
                    let q = self.sum.string();
                    let (s, ink) = match crate::units::answer(&q) {
                        Some(Ok((s, _))) => (format!("= {s}"), t.text()),
                        Some(Err(m)) => (m.into(), t.text2()),
                        None if web => (tr("Enter öffnet den Kurs im Browser").into(), t.text2()),
                        None if q.trim().is_empty() => (tr("Oder unten ein Beispiel anklicken").into(), t.text2()),
                        None => (String::new(), t.text2()),
                    };
                    c.clip(at, || c.text(&s, body, at, ink));
                    for (n, g) in SAMPLES.iter().enumerate() {
                        let r = sample_card(n);
                        c.fill(r, 6.0, card);
                        c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 6.0, 1.0, pick(0.04, rgba(0, 0.05)));
                        c.text(tr(g.0), small, rect(r.left + 14.0, r.top + 5.0, r.right, r.top + 31.0), t.text2());
                    }
                }
                Tab::Clips => {
                    row(nth(0.0), tr("Kopiertes merken"), tr("Öffnen: „Zwischenablage“ ins Suchfeld tippen"));
                    row(nth(1.0), tr("Verlauf direkt öffnen"), tr("Eigene Tastenkombination, zum Beispiel Alt+V"));
                    row(nth(2.0), tr("Win+V für diesen Verlauf"), tr("Statt des Verlaufs von Windows. Der Explorer startet dabei einmal neu"));
                    row(nth(3.0), tr("Aufbewahren"), tr("In Tagen, höchstens 90. Bei 0 nur, bis Husch beendet wird"));
                    row(nth(4.0), tr("Verlauf löschen"), tr("Entfernt sofort alles, was Husch sich gemerkt hat"));
                }
                Tab::Games => {
                    row(nth(0.0), tr("Spiele automatisch erkennen"), "Steam, Epic, GOG, Ubisoft, EA, Riot, Rockstar, Battle.net, Xbox");
                    row(nth(1.0), tr("Spieleliste öffnen"), tr("Eigene Tastenkombination für die ganze Liste, zum Beispiel Alt+G"));
                    row(nth(2.0), tr("Spiel hinzufügen"), tr("Für alles, was Husch nicht von allein findet"));
                    row(nth(3.0), tr("Eigene Markierungen"), &marks_note);
                }
                Tab::Acts => {
                    for (n, (g, _, title, sub)) in GROUPS.iter().enumerate() {
                        let there = self.programs.is_empty() || actions::has(*g, &self.programs);
                        row(nth(n as f32), tr(title), if there { tr(sub) } else { tr("Auf diesem PC nicht gefunden") });
                    }
                }
                Tab::Texts if texts.is_empty() => {
                    row(TOP, tr("Noch keine Snippets"), tr("Zum Beispiel deine E-Mail-Adresse, die ein Hotkey überall eintippt"));
                }
                Tab::Texts => {
                    for (x, s) in [(0.0, "Name"), (148.0, "Text"), (464.0, tr("Tasten"))] {
                        c.text(s, small, rect(M + x + 2.0, BAR + 8.0, M + x + 140.0, T_TOP - 4.0), t.text2());
                    }
                }
                Tab::Names => {
                    let line = |i: usize| rect(M + 34.0, N_TOP + T_STEP * i as f32, M + 440.0, N_TOP + T_STEP * i as f32 + 32.0);
                    if rows.is_empty() {
                        let s = if self.programs.is_empty() { tr("Programme werden geladen …") } else { tr("Keine Treffer") };
                        c.text(s, body, rect(M + 2.0, line(0).top, W - EDGE, line(0).bottom), t.text2());
                    }
                    for (i, p) in rows.iter().skip(from).take(SHOWN).enumerate() {
                        let y = line(i).top;
                        let at = rect(M + 2.0, y + 5.0, M + 2.0 + ICON, y + 5.0 + ICON);
                        // Befehle haben ihr eigenes Zeichen, Programme bis zum Laden einen Platzhalter.
                        let glyph = crate::commands::by_id(&p.0).map(|c| c.glyph);
                        if glyph.is_some() || !launcher::draw_icon(icons, c, actions::owner(&p.0), at) {
                            c.text(&glyph.unwrap_or('\u{ECAA}').to_string(), icon, at, t.text2());
                        }
                        c.clip(line(i), || c.text(&p.1, body, line(i), t.text()));
                    }
                }
                Tab::Design => {
                    row(nth(0.0), tr("Automatischer Wechsel"), tr("Zwischen Dark und Light Mode"));
                    if expand > 0.0 {
                        let y = nth(1.0) - 12.0 * (1.0 - expand);
                        c.push_clip(gap);
                        c.alpha.set(expand);
                        row(y, "", "");
                        c.alpha.set(expand * swap);
                        let (l, m) = if sun { (tr("Breite"), tr("Länge")) } else { (tr("Hell ab"), tr("Dunkel ab")) };
                        c.text(l, body, rect(M + 14.0, y, M + 94.0, y + ROW), t.text());
                        c.text(m, body, rect(M + 240.0, y, M + 324.0, y + ROW), t.text());
                        c.alpha.set(1.0);
                        c.pop_clip();
                    }
                    row(nth(1.0 + expand), tr("Hintergrundbild hell"), "");
                    row(nth(2.0 + expand), tr("Hintergrundbild dunkel"), "");
                }
            }
            if let Some(b) = &bar {
                let y = b.y(grab.map_or(from as f32, |g| g.1));
                let (half, ink) = if on_bar || grab.is_some() { (3.5, t.text2()) } else { (1.5, t.text3()) };
                c.fill(rect(W - 9.5 - half, y, W - 9.5 + half, y + b.len), half, ink);
            }
            let end = match tab {
                _ if searching => W - EDGE,
                Tab::General => W - EDGE - 232.0,
                Tab::Texts => W - EDGE - 176.0,
                _ => W - EDGE,
            };
            c.text(&status, small, rect(M + 2.0, H - 38.0, end, H - 12.0), t.text2());

            for (k, r) in &ctl {
                let i = k.index();
                if *k == Ctl::Find {
                    c.page(0.0, 1.0);
                }
                let state = mix(mix(fill[0], fill[1], hov[i]), fill[2], prs[i]);
                let ink = mix(t.text(), t.text2(), prs[i]);
                let button = |r: D2D_RECT_F, edge: D2D1_COLOR_F| {
                    c.fill(r, 4.0, state);
                    c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 4.0, 1.0, edge);
                };
                match k {
                    Ctl::Tab(_) => {}
                    Ctl::Hit(n) => {
                        let Some(s) = self.hits.get(*n as usize) else { continue };
                        let on = focus == Some(Ctl::Find) && self.pick == *n as usize;
                        c.fill(*r, 6.0, card);
                        let hl = t.select();
                        c.fill(*r, 6.0, D2D1_COLOR_F { a: hl.a * if on { 1.0 } else { 0.6 * hov[i] * (1.0 - 0.4 * prs[i]) }, ..hl });
                        c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 6.0, 1.0, pick(0.04, rgba(0, 0.05)));
                        if on {
                            c.fill(rect(r.left, r.top + 18.0, r.left + 3.0, r.bottom - 18.0), 1.5, t.accent);
                        }
                        let (_, glyph, page) = TABS[s.tab as usize];
                        c.text(&glyph.to_string(), icon, rect(r.left + 10.0, r.top, r.left + 42.0, r.bottom), t.text2());
                        c.text(tr(s.de), body, rect(r.left + 52.0, r.top + 7.0, r.right - 40.0, r.top + 29.0), t.text());
                        c.text(tr(page), small, rect(r.left + 52.0, r.top + 28.0, r.right - 40.0, r.top + 48.0), t.text2());
                    }
                    Ctl::Hotkey => {
                        let rec = rec == Some(Ctl::Hotkey);
                        button(*r, if rec { t.accent } else { border });
                        let n = if rec { tr("Tasten drücken …").into() } else { hotkey_name(cfg.hotkey) };
                        c.text(&n, center, *r, ink);
                    }
                    Ctl::Key(_) | Ctl::ClipKey | Ctl::GamesKey => {
                        let hk = match k {
                            Ctl::Key(n) => cfg.snippets.get(from + *n as usize).map_or((0, 0), |s| s.hotkey),
                            Ctl::GamesKey => cfg.games_key,
                            _ => cfg.clip_key,
                        };
                        let rec = rec == Some(*k);
                        button(*r, if rec { t.accent } else if busy.contains(&hk) { rgba(0xE5484D, 1.0) } else { border });
                        let s = if rec {
                            tr("Tasten drücken …").into()
                        } else if hk == (0, 0) {
                            tr("Tasten festlegen").into()
                        } else {
                            hotkey_name(hk)
                        };
                        c.text(&s, center, *r, if hk == (0, 0) && !rec { t.text2() } else { ink });
                    }
                    Ctl::Drop(_) => {
                        let hl = t.select();
                        c.fill(*r, 4.0, D2D1_COLOR_F { a: hl.a * hov[i] * (1.0 - 0.4 * prs[i]), ..hl });
                        c.text("✕", center, *r, mix(t.text2(), t.text(), hov[i]));
                    }
                    Ctl::Sample(n) => {
                        let hl = t.select();
                        c.fill(*r, 4.0, D2D1_COLOR_F { a: hl.a * hov[i] * (1.0 - 0.4 * prs[i]), ..hl });
                        let (q, inner) = (sample(*n as usize), rect(r.left + 8.0, r.top, r.right - 8.0, r.bottom));
                        let web = *n as usize >= S_WEB;
                        c.text(q, body, inner, if web { mix(t.text3(), ink, quotes) } else { ink });
                        if web {
                            c.text("\u{E8A7}", icon, rect(inner.right - 18.0, r.top, inner.right + 2.0, r.bottom), mix(t.text3(), t.accent, quotes));
                        }
                        if let Some(Ok((s, _))) = crate::units::answer(q) {
                            let left = inner.right - g.width(&s, body) - 1.0;
                            c.text(&s, body, rect(left, r.top, inner.right + 2.0, r.bottom), t.accent);
                        }
                    }
                    Ctl::New => {
                        button(*r, border);
                        c.text(tr("Neues Snippet"), center, *r, ink);
                    }
                    Ctl::Mode(compact) => {
                        let on = if *compact { mode } else { 1.0 - mode };
                        let img = rect(r.left, r.top, r.right, r.top + 58.0);
                        // Gewaehlt in der Akzentfarbe, sonst grau
                        let shade = |k: f32, g: u32| {
                            let a = t.accent;
                            mix(rgba(g, 1.0), D2D1_COLOR_F { r: a.r * k, g: a.g * k, b: a.b * k, a: 1.0 }, on)
                        };
                        let bg = [(0.0, shade(0.45, 0x3A3A3A)), (0.45, shade(1.0, 0x8A8A8A)), (1.0, shade(0.2, 0x1C1C1C))];
                        c.gradient(img, 5.0, &bg);
                        let h = if *compact { 8.0 } else { 34.0 };
                        let top = img.top + if *compact { 25.0 } else { 12.0 };
                        // Die kleinen Fenster zeigen die eingestellte Transparenz.
                        let see = cfg.glass as f32 / 100.0;
                        let win = rect(img.left + 20.0, top, img.right - 20.0, top + h);
                        c.fill(win, 2.0, if t.dark { rgba(0x101010, 1.0 - 0.5 * see) } else { rgba(0xFFFFFF, 1.0 - 0.3 * see) });
                        c.fill(rect(win.left + 3.0, top + 3.0, win.left + 5.0, top + 5.0), 1.0, t.text2());
                        if !*compact {
                            c.fill(rect(win.left, top + 8.0, win.right, top + 8.5), 0.0, t.text3());
                        }
                        let edge = D2D1_COLOR_F { a: 0.35 * hov[i], ..t.text() };
                        c.stroke(rect(img.left + 0.5, img.top + 0.5, img.right - 0.5, img.bottom - 0.5), 5.0, 1.0, edge);
                        let name = if *compact { tr("Kompakt") } else { tr("Erweitert") };
                        let half = g.width(name, center) / 2.0 + 9.0;
                        let mid = (r.left + r.right) / 2.0;
                        let pill = rect(mid - half, r.top + 65.0, mid + half, r.bottom);
                        let hl = t.select();
                        c.fill(pill, 4.0, D2D1_COLOR_F { a: hl.a * on.max(0.4 * hov[i]), ..hl });
                        c.text(name, center, pill, mix(t.text2(), t.text(), on));
                    }
                    Ctl::Reset if cfg.glass == GLASS => {}
                    Ctl::ResetRound if cfg.round == ROUND => {}
                    Ctl::ResetSize if cfg.size == SIZE => {}
                    Ctl::Reset | Ctl::ResetRound | Ctl::ResetSize => {
                        button(*r, border);
                        c.text(tr("Zurücksetzen"), center, *r, ink);
                    }
                    Ctl::Accent => {
                        for n in 0..SWATCHES {
                            let own = (n > 0).then(|| COLORS[n - 1].1);
                            let (x, y) = (r.left + SWATCH * (n as f32 + 0.5), (r.top + r.bottom) / 2.0);
                            let round = |half: f32| rect(x - half, y - half, x + half, y + half);
                            let ink = theme::accent(t.dark, own);
                            c.fill(round(8.0), 8.0, ink);
                            if n == 0 {
                                // Vier Fenster-Kacheln: die Farbe kommt von Windows.
                                for (dx, dy) in [(-3.5, -3.5), (0.5, -3.5), (-3.5, 0.5), (0.5, 0.5)] {
                                    c.fill(rect(x + dx, y + dy, x + dx + 3.0, y + dy + 3.0), 0.0, on_accent);
                                }
                            }
                            if swatch(cfg.accent) == Some(n) {
                                c.stroke(round(10.75), 10.75, 1.5, t.text());
                            }
                        }
                    }
                    Ctl::Glass | Ctl::Round => {
                        let (left, len) = track(r);
                        let v = if *k == Ctl::Glass { cfg.glass } else { cfg.round };
                        let (x, y) = (left + len * v as f32 / range(*k).0 as f32, (r.top + r.bottom) / 2.0);
                        c.fill(rect(left, y - 2.0, left + len, y + 2.0), 2.0, t.text3());
                        c.fill(rect(left, y - 2.0, x, y + 2.0), 2.0, t.accent);
                        let dot = |half: f32, col| c.fill(rect(x - half, y - half, x + half, y + half), half, col);
                        dot(10.5, border);
                        dot(10.0, if t.dark { rgba(0x454545, 1.0) } else { rgba(0xFFFFFF, 1.0) });
                        dot(5.0 + 1.5 * hov[i] * (1.0 - prs[i]), t.accent);
                        let unit = if *k == Ctl::Glass { "%" } else { "px" };
                        c.text(&format!("{v} {unit}"), center, rect(r.right - 48.0, r.top, r.right, r.bottom), t.text());
                    }
                    Ctl::Wipe => {
                        let sure = sure == Some(*k);
                        button(*r, if sure { rgba(0xE5484D, 1.0) } else { border });
                        c.text(if sure { tr("Wirklich alles löschen?") } else { tr("Verlauf löschen") }, center, *r, ink);
                    }
                    Ctl::WinV => {
                        let sure = sure == Some(*k);
                        button(*r, if sure { t.accent } else { border });
                        c.text(if sure { tr("Explorer jetzt neu starten?") } else if has_winv { tr("Zurückgeben") } else { tr("Übernehmen") }, center, *r, ink);
                    }
                    Ctl::ResetGames => {
                        let sure = sure == Some(*k);
                        button(*r, if sure { rgba(0xE5484D, 1.0) } else { border });
                        c.text(if sure { tr("Wirklich zurücksetzen?") } else { tr("Zurücksetzen") }, center, *r, ink);
                    }
                    Ctl::AddGame => {
                        button(*r, border);
                        c.text(tr("Datei auswählen …"), center, *r, ink);
                    }
                    Ctl::Autostart | Ctl::Favorites | Ctl::FileNow | Ctl::ClipsOn | Ctl::GamesOn | Ctl::Quotes | Ctl::Web | Ctl::Act(_) => {
                        let own = *k == Ctl::Favorites;
                        let switch = match k {
                            Ctl::Favorites => favorites,
                            Ctl::FileNow => now,
                            Ctl::ClipsOn => clips,
                            Ctl::GamesOn => games,
                            Ctl::Quotes => quotes,
                            Ctl::Web => find_web,
                            Ctl::Act(n) => acts[*n as usize],
                            _ => switch,
                        };
                        c.alpha.set(if own { 0.4 + 0.6 * mode } else { 1.0 });
                        // Aus: Rahmen mit grauem Knopf. An: Akzentflaeche mit hellem oder dunklem Knopf.
                        let mut on = mix(t.accent, D2D1_COLOR_F { a: 0.85, ..t.accent }, hov[i].max(prs[i]));
                        on.a *= switch;
                        let off = 1.0 - switch;
                        let f = |x: D2D1_COLOR_F| D2D1_COLOR_F { a: x.a * off, ..x };
                        c.fill(*r, 10.0, f(pick(0.03 + 0.04 * hov[i], rgba(0, 0.03 + 0.03 * hov[i]))));
                        c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 9.5, 1.0, f(t.text3()));
                        c.fill(*r, 10.0, on);
                        // Der Knopf waechst unter der Maus und wird beim Druecken breiter.
                        let size = 12.0 + 2.0 * hov[i].max(prs[i]);
                        let wide = size + 3.0 * prs[i];
                        let left = r.left + 10.0 - size / 2.0;
                        let right = r.right - 10.0 + size / 2.0 - wide;
                        let x = left + (right - left) * switch;
                        let y = r.top + 10.0 - size / 2.0;
                        c.fill(rect(x, y, x + wide, y + size), size / 2.0, mix(t.text2(), on_accent, switch));
                        c.alpha.set(1.0);
                    }
                    Ctl::Auto | Ctl::Lang => {
                        let (seg, names) = if *k == Ctl::Auto { (seg, MODES.map(|m| m.1)) } else { (lang_seg, LANGS.map(|l| l.2)) };
                        c.fill(*r, 4.0, fill[2]);
                        c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 4.0, 1.0, border);
                        if let Some(n) = hover_seg {
                            let x = r.left + 90.0 * n as f32;
                            let hl = D2D1_COLOR_F { a: t.select().a * 0.5 * hov[i], ..t.select() };
                            c.fill(rect(x + 3.0, r.top + 3.0, x + 87.0, r.bottom - 3.0), 3.0, hl);
                        }
                        let x = r.left + 90.0 * seg;
                        c.fill(rect(x, r.top, x + 90.0, r.bottom), 4.0, pick(0.10, rgba(0xFFFFFF, 1.0)));
                        c.stroke(rect(x + 0.5, r.top + 0.5, x + 89.5, r.bottom - 0.5), 4.0, 1.0, border);
                        let half = 8.0 - 2.0 * prs[i];
                        c.fill(rect(x + 45.0 - half, r.bottom - 4.0, x + 45.0 + half, r.bottom - 1.0), 1.5, t.accent);
                        for (n, name) in names.into_iter().enumerate() {
                            let x = r.left + 90.0 * n as f32;
                            let near = (1.0 - (seg - n as f32).abs()).clamp(0.0, 1.0);
                            c.text(tr(name), center, rect(x, r.top, x + 90.0, r.bottom - 1.0), mix(t.text2(), t.text(), near));
                        }
                    }
                    Ctl::FieldA | Ctl::FieldB if expand <= 0.0 => {}
                    Ctl::Percent | Ctl::Hex | Ctl::KillKey | Ctl::Wide | Ctl::High | Ctl::FileKey | Ctl::Resume | Ctl::ClipDays | Ctl::FieldA | Ctl::FieldB | Ctl::Name(_) | Ctl::Text(_) | Ctl::Filter | Ctl::Try | Ctl::Find => {
                        let folds = matches!(k, Ctl::FieldA | Ctl::FieldB);
                        let (e, good) = match k {
                            Ctl::Percent => (ep, valid[0]),
                            Ctl::FileKey => (ek, valid[3]),
                            Ctl::KillKey => (&self.kill_key, valid[8]),
                            Ctl::Hex => (&self.hex, valid[9]),
                            Ctl::Resume => (er, valid[4]),
                            Ctl::Wide => (&self.wide, valid[6]),
                            Ctl::High => (&self.high, valid[7]),
                            Ctl::ClipDays => (ed, valid[5]),
                            Ctl::Filter => (&self.filter, true),
                            Ctl::Try => (&self.sum, true),
                            Ctl::Find => (&self.find, true),
                            Ctl::Name(n) if tab == Tab::Names => (&names[from + *n as usize], true),
                            Ctl::Name(n) => (&texts[from + *n as usize].0, true),
                            Ctl::Text(n) => (&texts[from + *n as usize].1, true),
                            Ctl::FieldA => (ea, valid[1]),
                            _ => (eb, valid[2]),
                        };
                        let fade = if folds { expand } else { 1.0 };
                        let inner = room(*k, r);
                        let (l, x) = text_line(g, body, e, &inner)?;
                        if folds {
                            c.push_clip(gap);
                        }
                        c.alpha.set(fade);
                        let here = focus == Some(*k);
                        c.fill(*r, 4.0, mix(state, if t.dark { rgba(0x1E1E1E, 0.7) } else { rgba(0xFFFFFF, 1.0) }, foc[i]));
                        c.stroke(rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), 4.0, 1.0, border);
                        c.fill(rect(r.left + 2.0, r.bottom - 1.0, r.right - 2.0, r.bottom), 0.0, t.text3());
                        let bad = !good && !e.text.is_empty();
                        let grow = if bad { 1.0 } else { foc[i] };
                        if grow > 0.0 {
                            let (mid, half) = ((r.left + r.right) / 2.0, (r.right - r.left - 3.0) / 2.0 * grow);
                            let line = if bad { rgba(0xE5484D, 1.0) } else { t.accent };
                            c.fill(rect(mid - half, r.bottom - 2.0, mid + half, r.bottom), 1.0, line);
                        }
                        if folds {
                            c.alpha.set(fade * swap);
                        }
                        let hint = match k {
                            Ctl::Filter => tr("Programme durchsuchen …"),
                            Ctl::Find => tr("Einstellung suchen …"),
                            Ctl::Hex => "#RRGGBB",
                            Ctl::Try => tr("Rechnung eintippen …"),
                            Ctl::Name(_) if tab == Tab::Names => if lang::en() { "Alias" } else { "Kürzel" },
                            _ => "",
                        };
                        if *k == Ctl::Find {
                            c.text("\u{E721}", icon, rect(inner.right, r.top, r.right - 2.0, r.bottom), t.text2());
                        }
                        c.clip(rect(r.left + 4.0, r.top, inner.right - 4.0, r.bottom - 2.0), || {
                            if e.text.is_empty() && !hint.is_empty() {
                                c.text(hint, body, rect(x, r.top, r.right, r.bottom), t.text3());
                            }
                            if here {
                                let (a, b) = e.selection();
                                if a != b {
                                    let hl = D2D1_COLOR_F { a: 0.4, ..t.accent };
                                    c.fill(rect(x + text_x(&l, a), r.top + 7.0, x + text_x(&l, b), r.bottom - 7.0), 2.0, hl);
                                }
                                if caret {
                                    let cx = x + text_x(&l, e.caret);
                                    c.fill(rect(cx, r.top + 7.0, cx + 1.2, r.bottom - 7.0), 0.0, t.text());
                                }
                            }
                            c.layout(&l, x, r.top, t.text());
                        });
                        c.alpha.set(1.0);
                        if folds {
                            c.pop_clip();
                        }
                    }
                    Ctl::Export | Ctl::Import => {
                        button(*r, border);
                        c.text(if *k == Ctl::Export { tr("Exportieren") } else { tr("Importieren") }, center, *r, ink);
                    }
                    Ctl::Reindex => {
                        button(*r, border);
                        c.text(index_text, center, *r, ink);
                    }
                    Ctl::Latest => {
                        button(*r, border);
                        c.text(tr("Neueste Version ansehen"), center, *r, ink);
                    }
                    Ctl::Here => {
                        if sun && expand > 0.0 {
                            c.push_clip(gap);
                            c.alpha.set(expand * swap);
                            button(*r, border);
                            c.text(here_text, center, *r, ink);
                            c.alpha.set(1.0);
                            c.pop_clip();
                        }
                    }
                    Ctl::Wall(d) => {
                        let p = if *d { &cfg.wall_dark } else { &cfg.wall_light };
                        let n = std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned());
                        button(*r, border);
                        let inner = rect(r.left + 8.0, r.top, r.right - 8.0, r.bottom);
                        c.text(n.as_deref().unwrap_or(tr("Bild auswählen …")), center, inner, ink);
                    }
                    Ctl::Clear(d) => {
                        let empty = if *d { &cfg.wall_dark } else { &cfg.wall_light }.is_empty();
                        if !empty {
                            let hl = t.select();
                            c.fill(*r, 4.0, D2D1_COLOR_F { a: hl.a * hov[i] * (1.0 - 0.4 * prs[i]), ..hl });
                        }
                        c.text("✕", center, *r, if empty { t.line() } else { mix(t.text2(), t.text(), hov[i]) });
                    }
                }
                if ring && focus == Some(*k) {
                    c.stroke(rect(r.left - 3.0, r.top - 3.0, r.right + 3.0, r.bottom + 3.0), 6.0, 2.0, t.text());
                }
            }
            c.page(0.0, 1.0);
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

    /// Ergebnis der Standortfrage, im Fehlerfall ob Windows es verbietet.
    pub fn located(&mut self, r: std::result::Result<(f64, f64), bool>) {
        // Erst sichern, was noch in den Feldern steht.
        self.commit();
        self.locating = false;
        self.message = match r {
            Ok((lat, lon)) => {
                self.set_auto(Auto::Sun);
                (self.cfg.lat, self.cfg.lon) = (Some(lat), Some(lon));
                self.fill_fields();
                ""
            }
            Err(true) => tr("Der Standort ist in Windows aus, siehe Windows-Einstellungen unter Datenschutz und Sicherheit."),
            Err(false) => tr("Windows konnte den Standort nicht ermitteln."),
        };
    }

    fn secs(&self, s: f32) -> f32 {
        if self.theme.animations { s } else { 0.0 }
    }

    fn set_auto(&mut self, a: Auto) -> Reply {
        self.commit();
        let was = std::mem::replace(&mut self.cfg.auto, a);
        self.show_auto(was);
        Reply::Changed
    }

    fn set_lang(&mut self, l: Lang) -> Reply {
        self.commit();
        self.cfg.lang = l;
        let n = self.secs(NORMAL);
        self.a_lang.go(lang_index(l) as f32, n);
        Reply::Changed
    }

    /// Nach einem Wechsel der Sprache: was nicht ohnehin bei jedem Zeichnen neu entsteht
    pub fn translate(&mut self) {
        self.message = "";
        self.fill_fields();
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(tr("Husch – Einstellungen")));
        }
    }

    fn show_auto(&mut self, was: Auto) {
        let (a, n) = (self.cfg.auto, self.secs(NORMAL));
        self.a_seg.go(mode_index(a) as f32, n);
        self.a_expand.go((a != Auto::Off) as i32 as f32, n);
        if a != Auto::Off {
            if was != Auto::Off && was != a {
                self.a_swap.restart(0.0, 1.0, n);
            }
            self.shown = a;
            self.fill_fields();
        }
    }

    /// Uebernimmt Aenderungen aus dem Suchfenster in das offene Einstellungsfenster.
    pub fn sync(&mut self, cfg: &Config) {
        let was = std::mem::replace(&mut self.cfg, cfg.clone()).auto;
        self.locating = false;
        self.message = "";
        self.fill_fields();
        let n = self.secs(NORMAL);
        self.a_lang.go(lang_index(self.cfg.lang) as f32, n);
        self.a_mode.go(self.cfg.compact as i32 as f32, n);
        self.a_fav.go(self.cfg.favorites as i32 as f32, n);
        self.a_now.go(self.cfg.file_now as i32 as f32, n);
        self.a_clips.go(self.cfg.clips as i32 as f32, n);
        self.a_games.go(self.cfg.games as i32 as f32, n);
        self.a_quotes.go(self.cfg.quotes as i32 as f32, n);
        self.a_web.go(self.cfg.web as i32 as f32, n);
        for (a, on) in self.a_acts.iter_mut().zip(self.cfg.acts) {
            a.go(on as i32 as f32, n);
        }
        if self.cfg.auto != was {
            self.show_auto(was);
        }
    }

    fn move_focus(&mut self, to: Option<Ctl>) -> Reply {
        let changed = self.commit();
        // Ein leeres oder zu langes Kuerzel gilt nicht, dann steht wieder das alte da.
        if self.focus == Some(Ctl::KillKey) && !self.valid(Ctl::KillKey) {
            self.kill_key.set(&self.cfg.kill_key);
        }
        if self.focus == Some(Ctl::FileKey) && !self.valid(Ctl::FileKey) {
            self.file_key.set(&self.cfg.file_key);
        }
        let f = self.secs(FAST);
        if let Some(o) = self.focus {
            self.a_focus[o.index()].go(0.0, f);
        }
        if let Some(n) = to {
            self.a_focus[n.index()].go(1.0, f);
        }
        self.focus = to;
        self.blink();
        if let Some(e) = to.and_then(|c| self.field(c)) {
            e.select_all();
        }
        if changed { Reply::Changed } else { Reply::None }
    }

    /// Wechselt die Kategorie. Gueltige Eingaben gelten, ungueltige verfallen.
    pub fn show_tab(&mut self, t: Tab) -> Reply {
        let was = self.searching();
        self.end_search();
        if t == self.tab {
            return if was { self.move_focus(Some(Ctl::Tab(t))) } else { Reply::None };
        }
        let r = self.move_focus(Some(Ctl::Tab(t)));
        self.sure = None;
        self.fill_fields();
        if let Some(o) = self.hover.take_if(|h| !matches!(h, Ctl::Tab(_))) {
            self.a_hover[o.index()] = Anim::new(0.0);
        }
        self.side = if t as i32 > self.tab as i32 { 1.0 } else { -1.0 };
        self.tab = t;
        self.first = 0;
        self.gone = None;
        if t == Tab::Names {
            self.filter.set("");
            self.arrange();
        }
        let n = self.secs(NORMAL);
        self.a_tab.go(t as i32 as f32, n);
        self.a_page.restart(0.0, 1.0, n);
        r
    }

    fn activate(&mut self, c: Ctl) -> Reply {
        match c {
            Ctl::Tab(t) => self.show_tab(t),
            Ctl::Hit(n) => self.open_hit(n as usize),
            Ctl::Find => self.open_hit(self.pick),
            Ctl::Hotkey => {
                self.recording = Some(c);
                Reply::Record
            }
            Ctl::Key(_) | Ctl::ClipKey | Ctl::GamesKey => {
                self.commit();
                self.recording = Some(c);
                Reply::Record
            }
            Ctl::Drop(r) => self.remove(r as usize),
            Ctl::New => self.add(),
            Ctl::Sample(n) => {
                self.sum.set(sample(n as usize));
                self.move_focus(Some(Ctl::Try))
            }
            Ctl::Try => {
                if let Some(f) = self.quote() {
                    crate::apps::show_quote(&f.text);
                } else if let Some(Ok((_, n))) = crate::units::answer(&self.sum.string()) {
                    crate::edit::copy_text(self.hwnd, &n.encode_utf16().collect::<Vec<_>>());
                    self.message = tr("Ergebnis kopiert.");
                }
                Reply::None
            }
            Ctl::Autostart => {
                autostart::set(!self.autostart);
                self.autostart = autostart::enabled();
                let n = self.secs(NORMAL);
                self.a_switch.go(self.autostart as i32 as f32, n);
                Reply::None
            }
            Ctl::Mode(compact) => {
                self.cfg.compact = compact;
                let n = self.secs(NORMAL);
                self.a_mode.go(compact as i32 as f32, n);
                Reply::Changed
            }
            Ctl::FileNow => {
                self.commit();
                self.cfg.file_now ^= true;
                let n = self.secs(NORMAL);
                self.a_now.go(self.cfg.file_now as i32 as f32, n);
                Reply::Changed
            }
            Ctl::ClipsOn => {
                self.commit();
                self.cfg.clips ^= true;
                let n = self.secs(NORMAL);
                self.a_clips.go(self.cfg.clips as i32 as f32, n);
                Reply::Changed
            }
            Ctl::Web => {
                self.commit();
                self.cfg.web ^= true;
                let n = self.secs(NORMAL);
                self.a_web.go(self.cfg.web as i32 as f32, n);
                Reply::Changed
            }
            Ctl::Quotes => {
                self.commit();
                self.cfg.quotes ^= true;
                let n = self.secs(NORMAL);
                self.a_quotes.go(self.cfg.quotes as i32 as f32, n);
                Reply::Changed
            }
            Ctl::GamesOn => {
                self.commit();
                self.cfg.games ^= true;
                let n = self.secs(NORMAL);
                self.a_games.go(self.cfg.games as i32 as f32, n);
                Reply::Changed
            }
            Ctl::Act(i) => {
                self.commit();
                let (i, n) = (i as usize, self.secs(NORMAL));
                self.cfg.acts[i] ^= true;
                self.a_acts[i].go(self.cfg.acts[i] as i32 as f32, n);
                Reply::Changed
            }
            Ctl::AddGame => Reply::AddGame,
            Ctl::ResetGames if self.marks == (0, 0) => Reply::None,
            Ctl::Wipe | Ctl::ResetGames | Ctl::WinV => {
                // Ein Doppelklick soll nicht schon als Bestaetigung zaehlen.
                let wait = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
                match self.sure {
                    None => self.sure = Some((c, Instant::now())),
                    Some((_, t)) if t.elapsed() > wait => {
                        self.sure = None;
                        if c == Ctl::ResetGames {
                            self.message = tr("Es gilt wieder nur, was Husch von allein erkennt.");
                            return Reply::ResetGames;
                        }
                        if c == Ctl::WinV {
                            self.commit();
                            self.message = tr("Der Explorer startet neu …");
                            return Reply::WinV(!self.has_winv());
                        }
                        self.message = tr("Verlauf gelöscht.");
                        return Reply::Wipe;
                    }
                    _ => {}
                }
                Reply::None
            }
            Ctl::Favorites => {
                self.cfg.favorites ^= true;
                let n = self.secs(NORMAL);
                self.a_fav.go(self.cfg.favorites as i32 as f32, n);
                Reply::Changed
            }
            Ctl::Reset => {
                self.cfg.glass = GLASS;
                // Der Knopf verschwindet, mit den Pfeilen geht es am Regler weiter.
                self.move_focus(Some(Ctl::Glass));
                Reply::Changed
            }
            Ctl::ResetRound => {
                self.cfg.round = ROUND;
                self.move_focus(Some(Ctl::Round));
                Reply::Changed
            }
            Ctl::ResetSize => {
                self.commit();
                self.cfg.size = SIZE;
                self.fill_fields();
                self.move_focus(Some(Ctl::Wide));
                Reply::Changed
            }
            Ctl::Here => {
                self.locating = true;
                self.message = "";
                Reply::Locate
            }
            Ctl::Reindex => {
                self.message = "";
                Reply::Reindex
            }
            Ctl::Latest => {
                crate::apps::show_latest();
                Reply::None
            }
            Ctl::Export => Reply::Transfer(true),
            Ctl::Import => Reply::Transfer(false),
            Ctl::Wall(d) => Reply::Pick(d),
            Ctl::Clear(d) => {
                self.picked(d, String::new());
                Reply::Changed
            }
            _ => if self.commit() { Reply::Changed } else { Reply::None },
        }
    }

    fn at(&self, x: i32, y: i32) -> Option<(Ctl, D2D_RECT_F)> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        self.controls().into_iter().find(|(_, r)| inside(r, x, y))
    }

    /// Stellt den Regler auf die Stelle unter der Maus. Gespeichert wird beim Loslassen.
    fn slide(&mut self, x: i32) -> bool {
        let Some((c, r)) = self.pressed.and_then(|p| self.controls().into_iter().find(|c| c.0 == p)) else { return false };
        let new = slider_at(c, &r, x as f32 / self.scale);
        let Some(v) = self.slider(c) else { return false };
        std::mem::replace(v, new) != new
    }

    fn set_swatch(&mut self, n: usize) -> Reply {
        let own = n.min(SWATCHES - 1).checked_sub(1).map(|i| COLORS[i].1);
        if own == self.cfg.accent {
            return Reply::None;
        }
        self.cfg.accent = own;
        self.hex.set(&own.map(hex).unwrap_or_default());
        Reply::Changed
    }

    /// Der Wert hinter einem Regler
    fn slider(&mut self, c: Ctl) -> Option<&mut u32> {
        match c {
            Ctl::Glass => Some(&mut self.cfg.glass),
            Ctl::Round => Some(&mut self.cfg.round),
            _ => None,
        }
    }

    /// Mausbewegung, `None` = Maus hat das Fenster verlassen. Liefert, ob neu gezeichnet werden muss.
    pub fn mouse(&mut self, at: Option<(i32, i32)>) -> bool {
        if self.grab.is_some() {
            if let Some((_, y)) = at {
                self.pull(y);
            }
            return at.is_some();
        }
        if let (Some((x, _)), Some(Ctl::Glass | Ctl::Round)) = (at, self.pressed) {
            return self.slide(x);
        }
        // Text markieren, solange die Taste gehalten wird
        if let (Some((x, _)), Some(c)) = (at, self.pressed)
            && let Some(i) = self.caret_at(c, x)
            && let Some(e) = self.field(c)
        {
            let moved = e.caret != i;
            e.go(i, true);
            return moved;
        }
        if at.is_some() && self.hover.is_none() {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut t);
            }
        }
        let hit = at.and_then(|(x, y)| self.at(x, y));
        let seg = match (hit, at) {
            (Some((Ctl::Auto | Ctl::Lang, r)), Some((x, _))) => Some((((x as f32 / self.scale) - r.left) / 90.0).clamp(0.0, 2.0) as usize),
            _ => None,
        };
        let new = hit.map(|h| h.0);
        let on_bar = at.is_some_and(|(x, y)| self.bar_at(x, y).is_some());
        let changed = new != self.hover || (seg.is_some() && seg != self.hover_seg) || on_bar != self.on_bar;
        self.on_bar = on_bar;
        if new != self.hover {
            let f = self.secs(FAST);
            if let Some(o) = self.hover {
                self.a_hover[o.index()].go(0.0, f);
            }
            if let Some(n) = new {
                self.a_hover[n.index()].go(1.0, f);
            }
            self.hover = new;
        }
        if seg.is_some() {
            self.hover_seg = seg;
        }
        changed
    }

    /// Textcursor ueber Eingabefeldern
    pub fn text_cursor(&self, hit: u32) -> bool {
        let field = self.hover.is_some_and(Ctl::is_field);
        if !field || hit != HTCLIENT {
            return false;
        }
        unsafe {
            if let Ok(c) = LoadCursorW(None, IDC_IBEAM) {
                SetCursor(Some(c));
            }
        }
        true
    }

    /// Zeichenposition unter der Maus
    fn caret_at(&self, c: Ctl, x: i32) -> Option<usize> {
        let e = match c {
            Ctl::Percent => &self.percent,
            Ctl::FileKey => &self.file_key,
            Ctl::KillKey => &self.kill_key,
            Ctl::Hex => &self.hex,
            Ctl::Resume => &self.resume,
            Ctl::Wide => &self.wide,
            Ctl::High => &self.high,
            Ctl::ClipDays => &self.days,
            Ctl::FieldA => &self.a,
            Ctl::FieldB => &self.b,
            Ctl::Filter => &self.filter,
            Ctl::Try => &self.sum,
            Ctl::Find => &self.find,
            Ctl::Name(r) if self.tab == Tab::Names => self.names.get(self.first + r as usize)?,
            Ctl::Name(r) => &self.texts.get(self.first + r as usize)?.0,
            Ctl::Text(r) => &self.texts.get(self.first + r as usize)?.1,
            _ => return None,
        };
        let r = self.controls().into_iter().find(|k| k.0 == c)?.1;
        let (l, x0) = text_line(&self.gfx, &self.body, e, &room(c, &r)).ok()?;
        let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe { l.HitTestPoint(x as f32 / self.scale - x0, 16.0, &mut trail, &mut inside, &mut m).ok()? };
        Some((m.textPosition + if trail.as_bool() { m.length } else { 0 }) as usize)
    }

    /// Doppelklick in ein Feld markiert den ganzen Text, sonst zaehlt er wie ein weiterer Klick.
    pub fn double(&mut self, x: i32, y: i32) -> Reply {
        let r = self.press(x, y);
        if self.mark_all() {
            self.doubled = Some(Instant::now());
        }
        r
    }

    /// Markiert das gerade angeklickte Feld. Bewegungen der Maus aendern daran nichts mehr.
    fn mark_all(&mut self) -> bool {
        let Some(e) = self.pressed.and_then(|c| self.field(c)) else { return false };
        e.select_all();
        self.cancel();
        unsafe {
            let _ = ReleaseCapture();
        }
        true
    }

    pub fn press(&mut self, x: i32, y: i32) -> Reply {
        // Wer schnell dreimal klickt, soll die Markierung nicht gleich wieder verlieren.
        let quick = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        let again = self.doubled.take().is_some_and(|t| t.elapsed() < quick);
        self.ring = false;
        self.message = "";
        let was = self.recording.take().is_some();
        if let Some(b) = self.bar_at(x, y) {
            let moved = self.move_focus(None);
            (self.pressed, self.sure) = (None, None);
            let at = self.first as f32;
            self.grab = Some((b.grab(at, y as f32 / self.scale), at));
            unsafe {
                SetCapture(self.hwnd);
            }
            self.pull(y);
            return if was { Reply::Changed } else { moved };
        }
        let hit = self.at(x, y).map(|h| h.0);
        if hit != self.sure.map(|s| s.0) {
            self.sure = None;
        }
        self.mouse(Some((x, y)));
        let caret = hit.and_then(|c| self.caret_at(c, x));
        let moved = if hit != self.focus { self.move_focus(hit) } else { Reply::None };
        self.pressed = hit;
        if matches!(hit, Some(Ctl::Glass | Ctl::Round)) {
            self.slide(x);
        }
        if let Some(c) = hit {
            let f = self.secs(FAST);
            self.a_press[c.index()].go(1.0, f);
            if let (Some(i), Some(e)) = (caret, self.field(c)) {
                e.go(i, false);
                self.blink();
            }
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        if again {
            self.mark_all();
        }
        // Nach abgebrochener Aufnahme muss der alte Hotkey wieder scharf werden.
        if was { Reply::Changed } else { moved }
    }

    /// Ausgeloest wird wie in Windows erst beim Loslassen auf demselben Element.
    pub fn release(&mut self, x: i32, y: i32) -> Reply {
        if self.grab.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.mouse(Some((x, y)));
            return Reply::None;
        }
        let Some(c) = self.pressed.take() else { return Reply::None };
        let f = self.secs(FAST);
        self.a_press[c.index()].go(0.0, f);
        unsafe {
            let _ = ReleaseCapture();
        }
        if matches!(c, Ctl::Glass | Ctl::Round) {
            return Reply::Changed;
        }
        match self.at(x, y) {
            Some((k, r)) if k == c => {
                if c == Ctl::Accent {
                    return self.set_swatch(((x as f32 / self.scale - r.left) / SWATCH) as usize);
                }
                if let Ctl::Auto | Ctl::Lang = c {
                    let i = ((x as f32 / self.scale - r.left) / 90.0).clamp(0.0, 2.0) as usize;
                    return if c == Ctl::Auto { self.set_auto(MODES[i].0) } else { self.set_lang(LANGS[i].0) };
                }
                if self.field(c).is_none() { self.activate(c) } else { Reply::None }
            }
            _ => Reply::None,
        }
    }

    pub fn cancel(&mut self) -> Reply {
        self.grab = None;
        if let Some(c) = self.pressed.take() {
            let f = self.secs(FAST);
            self.a_press[c.index()].go(0.0, f);
            if matches!(c, Ctl::Glass | Ctl::Round) {
                return Reply::Changed;
            }
        }
        Reply::None
    }

    pub fn set_active(&mut self, on: bool) {
        self.active = on;
        self.blink();
    }

    /// Cursor sofort zeigen und neu blinken lassen; ohne Feld oder Fokus ruht der Timer.
    fn blink(&mut self) {
        self.caret_on = true;
        let field = self.focus.is_some_and(Ctl::is_field);
        unsafe {
            let ms = GetCaretBlinkTime();
            if field && self.active && ms != 0 && ms != u32::MAX {
                SetTimer(Some(self.hwnd), T_BLINK, ms, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), T_BLINK);
            }
        }
    }

    pub fn caret_tick(&mut self) {
        self.caret_on = !self.caret_on;
    }

    pub fn char(&mut self, c: u16) {
        // Wer einfach lostippt, sucht: im Bereich "Kürzel" nach Programmen, beim Rechner rechnet es, sonst nach Einstellungen.
        if c > 32 && self.recording.is_none() && !self.focus.is_some_and(Ctl::is_field) {
            self.move_focus(Some(match self.tab {
                _ if self.searching() => Ctl::Find,
                Tab::Names => Ctl::Filter,
                Tab::Calc => Ctl::Try,
                _ => Ctl::Find,
            }));
        }
        let was = self.searching();
        let free = matches!(self.focus, Some(Ctl::Name(_) | Ctl::Text(_) | Ctl::Filter | Ctl::Try | Ctl::Find));
        if (c > 32 || c == 32 && free)
            && let Some(e) = self.focus.and_then(|f| self.field(f))
        {
            e.insert(&[c]);
            self.blink();
            match self.focus {
                Some(Ctl::Filter) => self.arrange(),
                Some(Ctl::Find) => self.seek(was),
                _ => {}
            }
        }
    }

    /// Beendet die Aufnahme und gibt `to` die neuen Tasten.
    fn set_keys(&mut self, to: Ctl, hk: (u32, u32)) {
        self.recording = None;
        self.message = "";
        if to == Ctl::Hotkey {
            self.cfg.hotkey = hk;
            return;
        }
        self.cfg.free(hk);
        match to {
            Ctl::ClipKey => self.cfg.clip_key = hk,
            Ctl::GamesKey => self.cfg.games_key = hk,
            Ctl::Key(r) => {
                if let Some(s) = self.cfg.snippets.get_mut(self.first + r as usize) {
                    s.hotkey = hk;
                }
            }
            _ => {}
        }
    }

    pub fn key(&mut self, vk: VIRTUAL_KEY) -> Reply {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let (ctrl, alt, shift) = (down(VK_CONTROL), down(VK_MENU), down(VK_SHIFT));
        if let Some(to) = self.recording {
            let own = to != Ctl::Hotkey;
            if vk == VK_ESCAPE {
                self.message = "";
                self.recording = None;
                return Reply::Changed;
            }
            let hk = pressed_keys(vk);
            if valid_hotkey(hk) {
                if let Some(m) = unfit(hk).filter(|_| own) {
                    self.message = m;
                    return Reply::None;
                }
                self.set_keys(to, hk);
                return Reply::Changed;
            }
            if own && matches!(vk, VK_DELETE | VK_BACK) {
                self.set_keys(to, (0, 0));
                return Reply::Changed;
            }
            return Reply::None;
        }
        self.ring = true;
        self.message = "";
        if !matches!(vk, VK_RETURN | VK_SPACE) {
            self.sure = None;
        }
        self.blink();
        let hwnd = self.hwnd;
        let cmd = ctrl && !alt;
        let now = self.tab as usize;
        let jump = match vk {
            VK_TAB if cmd => Some((now + if shift { TABS.len() - 1 } else { 1 }) % TABS.len()),
            VK_UP if matches!(self.focus, Some(Ctl::Tab(_))) => Some(now.saturating_sub(1)),
            VK_DOWN if matches!(self.focus, Some(Ctl::Tab(_))) => Some((now + 1).min(TABS.len() - 1)),
            // Die Null steht auf der Tastatur hinter der Neun.
            VK_0 if cmd && !shift => Some(9),
            _ if cmd && !shift => (vk.0 as usize).checked_sub(VK_1.0 as usize).filter(|n| *n < TABS.len()),
            _ => None,
        };
        if let Some(n) = jump {
            return self.show_tab(TABS[n].0);
        }
        if cmd && !shift && vk == VK_F {
            return self.move_focus(Some(Ctl::Find));
        }
        let was = self.searching();
        if was && self.focus == Some(Ctl::Find) && matches!(vk, VK_UP | VK_DOWN) {
            let last = self.hits.len().saturating_sub(1);
            self.pick = if vk == VK_UP { self.pick.saturating_sub(1) } else { (self.pick + 1).min(last) };
            return Reply::None;
        }
        if was && vk == VK_ESCAPE {
            self.end_search();
            return self.move_focus(Some(Ctl::Find));
        }
        if matches!(self.tab, Tab::Texts | Tab::Names) {
            if vk == VK_Z && cmd && self.gone.is_some() {
                return self.undo();
            }
            if vk == VK_RETURN && shift && matches!(self.focus, Some(Ctl::Text(_))) {
                if let Some(e) = self.focus.and_then(|f| self.field(f)) {
                    e.insert(&[snippets::BREAK as u16]);
                }
                return Reply::None;
            }
            // In der Tabelle fuehren die Pfeile zur selben Spalte der naechsten Zeile, Tab der Reihe nach.
            if let Some((f, line)) = self.focus.and_then(|f| Some((f, self.first + f.line()?))) {
                let last = self.count().saturating_sub(1);
                let names = self.tab == Tab::Names;
                let to = match vk {
                    VK_NEXT if names => Some(((line + SHOWN).min(last), f)),
                    VK_PRIOR if names => Some((line.saturating_sub(SHOWN), f)),
                    // Ohne Kuerzel gibt es dahinter nichts zu loeschen.
                    VK_TAB if names && !shift && matches!(f, Ctl::Name(_)) && !self.filled(line - self.first) && line < last => Some((line + 1, f)),
                    VK_TAB if names && shift && matches!(f, Ctl::Name(_)) && line > 0 => Some((line - 1, f)),
                    VK_DOWN if line < last => Some((line + 1, f)),
                    VK_UP if line > 0 => Some((line - 1, f)),
                    VK_TAB if !shift && matches!(f, Ctl::Drop(_)) && line < last => Some((line + 1, Ctl::Name(0))),
                    VK_TAB if shift && matches!(f, Ctl::Name(_)) && line > 0 => Some((line - 1, Ctl::Drop(0))),
                    _ => None,
                };
                if let Some((i, c)) = to {
                    // Das X gibt es nur in Zeilen mit Kuerzel.
                    let c = if names && matches!(vk, VK_DOWN | VK_UP | VK_NEXT | VK_PRIOR) { Ctl::Name(0) } else { c };
                    return self.go_to(i, c);
                }
            }
        }
        // Die Leiste ist fuer Tab ein einziger Halt, darin geht es mit den Pfeilen weiter.
        let mut list: Vec<Ctl> = self.controls().into_iter().map(|c| c.0).collect();
        list.retain(|c| !matches!(c, Ctl::Tab(t) if *t != self.tab));
        let pos = self.focus.and_then(|f| list.iter().position(|c| *c == f));
        let step = |d: usize| list[pos.map_or(if d == 1 { 0 } else { list.len() - 1 }, |p| (p + d) % list.len())];
        match vk {
            VK_ESCAPE if self.focus == Some(Ctl::Filter) && !self.filter.text.is_empty() => {
                self.filter.set("");
                self.arrange();
                return Reply::None;
            }
            VK_ESCAPE => return Reply::Close,
            VK_TAB => return self.move_focus(Some(step(if shift { list.len() - 1 } else { 1 }))),
            VK_RIGHT if matches!(self.focus, Some(Ctl::Tab(_))) => return self.move_focus(Some(step(1))),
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
        if f == Ctl::Accent && (vk == VK_LEFT || vk == VK_RIGHT) {
            let n = swatch(self.cfg.accent);
            return self.set_swatch(n.map_or(0, |n| if vk == VK_LEFT { n.saturating_sub(1) } else { n + 1 }));
        }
        if f == Ctl::Lang && (vk == VK_LEFT || vk == VK_RIGHT) {
            let i = lang_index(self.cfg.lang);
            return self.set_lang(LANGS[if vk == VK_LEFT { i.saturating_sub(1) } else { (i + 1).min(2) }].0);
        }
        let (max, step) = range(f);
        if let Some(v) = self.slider(f) {
            let new = match vk {
                VK_LEFT => v.saturating_sub(step),
                VK_RIGHT => (*v + step).min(max),
                VK_HOME => 0,
                VK_END => max,
                _ => return Reply::None,
            };
            return if std::mem::replace(v, new) != new { Reply::Changed } else { Reply::None };
        }
        let Some(e) = self.field(f) else {
            return if vk == VK_SPACE { self.activate(f) } else { Reply::None };
        };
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
        if f == Ctl::Filter && matches!(vk, VK_BACK | VK_DELETE | VK_V) {
            self.arrange();
        }
        if f == Ctl::Find && matches!(vk, VK_BACK | VK_DELETE | VK_V) {
            self.seek(was);
        }
        Reply::None
    }
}

fn text_x(l: &IDWriteTextLayout, i: usize) -> f32 {
    let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
    unsafe {
        let _ = l.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m);
    }
    x
}

/// Platz fuer den Text in einem Feld: im Suchfeld steht rechts die Lupe.
fn room(c: Ctl, r: &D2D_RECT_F) -> D2D_RECT_F {
    D2D_RECT_F { right: r.right - if c == Ctl::Find { 30.0 } else { 0.0 }, ..*r }
}

/// Textzeile eines Felds samt linker Kante; langer Text wird zum Cursor hin verschoben.
fn text_line(g: &Gfx, f: &IDWriteTextFormat, e: &Edit, r: &D2D_RECT_F) -> Result<(IDWriteTextLayout, f32)> {
    let l = g.layout(&e.text, f, 30000.0, 32.0)?;
    let shift = (text_x(&l, e.caret) - (r.right - r.left - 22.0)).max(0.0);
    Ok((l, r.left + 10.0 - shift))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_have_own_slots() {
        let all = [Tab::General, Tab::View, Tab::Windows, Tab::Files, Tab::Calc, Tab::Design, Tab::Texts, Tab::Clips, Tab::Games, Tab::Names, Tab::Acts];
        // Die beiden Tabellen teilen sich ihre Zeilen, zu sehen ist immer nur eine.
        let mut ctls: Vec<Ctl> = Vec::new();
        for (c, _) in all.iter().flat_map(|t| Settings::places(*t, 1.0)).chain(Settings::tabs()).chain(Settings::hit_places(HITS)).chain([(Ctl::Find, FIND)]) {
            if !ctls.contains(&c) {
                ctls.push(c);
            }
        }
        let mut seen: Vec<usize> = ctls.iter().map(|c| c.index()).collect();
        let n = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!((seen.len(), seen.last()), (n, Some(&(Ctl::COUNT - 1))));
    }
    /// Eine neue Einstellung soll man auch suchen koennen, und zwar in ihrer Kategorie.
    #[test]
    fn everything_can_be_found() {
        for t in TABS.map(|t| t.0) {
            for (c, _) in Settings::places(t, 1.0) {
                // Zweite Haelfte einer Zeile oder Teil einer Tabelle
                let part = matches!(c, Ctl::Mode(false) | Ctl::Reset | Ctl::ResetRound | Ctl::Hex | Ctl::High | Ctl::ResetSize | Ctl::Import | Ctl::FieldA | Ctl::FieldB | Ctl::Clear(_) | Ctl::Sample(_)) || c.line().is_some();
                assert!(part || spots().any(|s| s.ctl == c && s.tab == t), "{c:?} fehlt in SPOTS");
            }
        }
    }
    #[test]
    fn finds_settings() {
        for (q, want) in [
            ("sprache", Ctl::Lang), ("language", Ctl::Lang), ("autostart", Ctl::Autostart), ("transp", Ctl::Glass), ("runde ecken", Ctl::Round), ("corner", Ctl::Round), ("farbe", Ctl::Accent), ("accent", Ctl::Accent), ("fenstergröße", Ctl::Wide), ("window size", Ctl::Wide), ("fast max", Ctl::Percent), ("kill", Ctl::KillKey),
            ("wallpaper dark", Ctl::Wall(true)), ("standort", Ctl::Here), ("import", Ctl::Export), ("textbaustein", Ctl::New), ("steam", Ctl::GamesOn),
            ("alias", Ctl::Filter), ("sharex", Ctl::Act(3)), ("kompakt", Ctl::Mode(true)), ("sonnenuntergang", Ctl::Auto), ("verlauf lö", Ctl::Wipe), ("update", Ctl::Latest), ("taschenrechner", Ctl::Try), ("convert", Ctl::Try), ("binär", Ctl::Try), ("währung", Ctl::Quotes), ("bitcoin", Ctl::Quotes), ("stocks", Ctl::Quotes), ("websuche", Ctl::Web), ("search engine", Ctl::Web),
        ] {
            let best = spots().filter_map(|s| Some((s.score(q)?, s.ctl))).max_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(best.map(|b| b.1), Some(want), "Suche: {q}");
        }
        assert!(!spots().any(|s| s.score("qqxyz").is_some()));
    }
    #[test]
    fn samples_work() {
        for l in [Lang::De, Lang::En] {
            lang::set(l);
            for n in 0..SAMPLES.len() * 4 {
                let (own, web) = (matches!(crate::units::answer(sample(n)), Some(Ok(_))), crate::quotes::find(sample(n)).is_some_and(|f| f.sure));
                assert_eq!((own, web), (n < S_WEB, n >= S_WEB), "{}", sample(n));
            }
        }
        // Die Karten enden ueber der Zeile ganz unten.
        assert!(sample_card(SAMPLES.len() - 1).bottom <= H - 42.0);
    }
    #[test]
    fn slider() {
        let r = Settings::places(Tab::View, 1.0).into_iter().find(|c| c.0 == Ctl::Glass).unwrap().1;
        let (left, len) = track(&r);
        assert_eq!([-50.0, 0.0, len * 0.26, len / 2.0, len, len + 90.0].map(|x| slider_at(Ctl::Glass, &r, left + x)), [0, 0, 25, 50, 100, 100]);
        assert_eq!([-5.0, len / 2.0, len + 9.0].map(|x| slider_at(Ctl::Round, &r, left + x)), [0, ROUNDEST / 2, ROUNDEST]);
    }
    #[test]
    fn unfit_hotkeys() {
        assert!(unfit((2, 0x43)).is_some() && unfit((1, 0x73)).is_some());
        assert!(unfit((2, 0x75)).is_none() && unfit((6, 0x45)).is_none() && unfit((1, 0x45)).is_none());
        // Gilt fuer die deutsche Tastatur: AltGr+E ist das Euro-Zeichen, AltGr+J nichts.
        if altgr(false, 0x51) == Some('@') {
            assert!(unfit((3, 0x45)).is_some() && unfit((3, 0x4A)).is_none());
        }
    }
}
