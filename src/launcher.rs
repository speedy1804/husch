//! Das Suchfenster: Aufbau, Zeichnen, Tastatur und Maus.
use crate::lang::{Lang, tr};
use crate::{
    actions::{Group, Needs},
    bar::Bar,
    anim::Anim,
    apps::Pixels,
    stock,
    commands::Cmd,
    config::{Auto, HIGH, SIZE, WIDE},
    edit::Edit,
    gfx::{Canvas, Gfx, Layer, rect},
    shape::{self, Shape},
    system::Sys,
    theme::Theme,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::{Common::*, *}, DirectComposition::*, DirectWrite::*, Dwm::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::*},
        UI::{
            Controls::MARGINS,
            HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
        System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    },
    core::*,
};
use windows_numerics::Matrix3x2;

const SEARCH: f32 = 60.0;
const FOOT: f32 = 40.0;
const ROW: f32 = 40.0;
const HEAD: f32 = 30.0;
const PAD: f32 = 8.0;
/// So breit ist der Rand, an dem man das Fenster groesser und kleiner zieht.
const EDGE: f32 = 5.0;
const OPEN_S: f32 = 0.15;
const CLOSE_S: f32 = 0.10;
const MOVE_S: f32 = 0.12;
const SCROLL_S: f32 = 0.20;
const PAGE_S: f32 = 0.20;
const PAGE_X: f32 = 56.0;
/// Rechte Haelfte bei Snippets und Zwischenablage: Rand und Zeilenhoehe der Angaben
const GAP: f32 = 18.0;
const FACT: f32 = 29.0;
/// Laengere Texte zeigt die Vorschau nur bis hier.
const SHOWN: usize = 10_000;
/// Liste der Aktionen (Strg+K)
const P_W: f32 = 380.0;
/// Dieselbe Liste als Auswahl der Typen
const T_W: f32 = 190.0;
/// Zeichen fuer den gewaehlten Typ
const TICK: &str = "✓";
const P_ROW: f32 = 36.0;
const P_PAD: f32 = 6.0;
/// So viele Zeilen passen, der Rest laesst sich scrollen.
const P_SHOWN: usize = 10;

/// Bezeichnung in der rechten Spalte fuer alles, was als Spiel gilt
pub const GAME: &str = "Spiel";

pub const T_BLINK: usize = 1;
pub const T_HIDE: usize = 2;

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    App(Rc<str>),
    Cmd(Cmd),
    /// Ergebnis von Rechner oder Umrechner; leer, wenn es nichts zu kopieren gibt
    Copy(Rc<str>),
    /// Pfad und Schluessel fuer das Symbol; gleiche Dateiarten teilen sich eins
    File(Rc<str>, Rc<str>),
    Plan(Plan),
    /// Transparenz in Prozent; `None` = in den Einstellungen einstellen
    Glass(Option<u32>),
    /// Akzentfarbe, innen `None` = die von Windows; aussen `None` = in den Einstellungen einstellen
    Accent(Option<Option<u32>>),
    /// Eckenradius; `None` = in den Einstellungen einstellen
    Round(Option<u32>),
    /// Groesse des Suchfensters, `None` = in den Einstellungen
    Size(Option<(u32, u32)>),
    Lang(Lang),
    /// Textbaustein: Text und Kennung
    Snippet(Rc<str>, Rc<str>),
    /// Antwort auf eine Rueckfrage; `None` = abbrechen
    Sure(Option<Yes>),
    Texts(Texts),
    /// Eintrag im Zwischenablage-Verlauf
    /// Nummer, Schluessel fuer das Symbol und bei Dateien der Pfad dazu
    Clip(u64, Rc<str>, Rc<str>),
    Log(Log),
    Games(Games),
    Names(Names),
    /// Aktion eines Programms: ihre Kennung und die des Programms (fuer das Symbol)
    Act(Rc<str>, Rc<str>),
    Acts(Acts),
    /// Laufendes Programm beenden: Kennung und Schluessel fuer das Symbol
    Kill(Rc<str>, Rc<str>),
    /// Frage nach einem Kurs, fuer den Browser
    Quote(Rc<str>),
    /// Text fuer die Suche im Web
    Web(Rc<str>),
    /// Text fuer die Dateisuche
    Find(Rc<str>),
}

/// Zeilen unter den Aktionen der Programme
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Acts {
    /// Gruppe zeigen oder ausblenden
    Switch(Group),
    Manage,
}

/// Aktion eines Programms fuer die Liste mit Strg+K
pub struct Extra {
    pub app: Rc<str>,
    pub id: Rc<str>,
    pub label: &'static str,
    pub needs: Needs,
}

/// Zeilen rund um die Kuerzel
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Names {
    Manage,
    Save,
    Drop,
}

/// Zeilen unter den Spielen
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Games {
    /// Datei aussuchen und als Spiel hinzufuegen
    Add,
    Manage,
}

/// Zeilen unter dem Zwischenablage-Verlauf
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Log {
    /// Merken ein- oder ausschalten
    Switch,
    Wipe,
    Manage,
}

/// Was nach der Rueckfrage passiert
#[derive(Clone, PartialEq, Debug)]
pub enum Yes {
    Sys(Sys),
    /// Textbaustein loeschen: Text und Kennung
    Drop(Rc<str>, Rc<str>),
    /// Ganzen Zwischenablage-Verlauf loeschen
    Wipe,
}

/// Zeilen rund um die Textbausteine
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Texts {
    New,
    /// In den Einstellungen verwalten
    Manage,
    /// Naechster Schritt beim Anlegen
    Next,
    /// Fertig, mit den bisherigen Tasten
    Keep,
    /// Fertig, ohne Tasten
    NoKeys,
}

/// Zeile im Untermenue "Auto Dark Mode"
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plan {
    Set(Auto),
    /// Hintergrundbild aussuchen, `true` = fuer dunkel
    Wall(bool),
    /// Standort von Windows holen
    Here,
    /// Uhrzeiten und Standort in den Einstellungen
    Edit,
}

/// Angabe unter der Vorschau
pub enum Fact {
    Is(String),
    /// Zeichen und Woerter zaehlt erst die Ansicht, das kostet bei langen Texten Zeit.
    Chars,
    Words,
    /// Groesse der Datei an diesem Pfad
    Size(Rc<str>),
}

/// Was rechts neben der Liste steht
pub struct Detail {
    pub text: Rc<str>,
    /// Name eines gemerkten Bildes oder Pfad einer Bilddatei
    pub view: Option<Rc<str>>,
    pub color: Option<u32>,
    pub facts: Vec<(&'static str, Fact)>,
}

pub struct Item {
    pub section: &'static str,
    pub title: Rc<str>,
    /// Blasser Zusatz hinter dem Titel, etwa der Ordner
    pub sub: Rc<str>,
    pub kind: &'static str,
    /// Zeichen aus "Segoe Fluent Icons"; bei Apps Platzhalter, bis das Symbol da ist.
    pub glyph: char,
    pub action: Action,
    pub pinned: bool,
    pub detail: Option<Box<Detail>>,
}

/// Was die App nach einem Tastendruck tun soll.
#[derive(Clone, Copy)]
pub enum Next {
    Nothing,
    Search,
    Hide,
    Run,
    /// Auswahl anpinnen oder loesen
    Pin,
    /// Angepinnte Auswahl verschieben, `true` = nach oben
    Shift(bool),
    /// Datei im Explorer zeigen
    Reveal,
    CopyPath,
    /// Auswahl als Administrator starten
    Admin,
    /// Auswahl als Spiel behandeln oder nicht mehr
    Game,
    /// Der Auswahl ein Kuerzel geben
    Name,
    /// Dateisuche oeffnen
    Files,
    /// Hintergrundbild entfernen
    Clear,
    /// Untermenue verlassen
    Leave,
    /// Textbaustein aendern oder loeschen
    Edit,
    Remove,
    /// Eintrag aus dem Verlauf nur kopieren
    CopyClip,
    /// Aufgenommene Tastenkombination
    Keys((u32, u32)),
    /// Aktion aus `Launcher::extras`
    Act(usize),
    /// Auswahl der Typen aufklappen oder eine davon nehmen
    Filters,
    Filter(u8),
}

/// Zeile in der Liste der Aktionen
struct Entry {
    label: &'static str,
    keys: String,
    next: Next,
}

/// Offene Liste der Aktionen
struct Panel {
    entries: Vec<Entry>,
    sel: usize,
    /// Erste sichtbare Zeile
    first: usize,
    /// Stelle des Rechtsklicks; mit Strg+K steht die Liste unten rechts.
    at: Option<(f32, f32)>,
    wide: f32,
}

/// Wofuer ein Ausschnitt gemalt ist: Stelle und Hoehe im Text, Skalierung, dunkel?
type Look = (f32, f32, f32, bool);

/// Fertig umbrochener Text der Vorschau
struct Note {
    text: Rc<str>,
    room: f32,
    /// Ganzer Text in UTF-16 und seine Zeilen: Anfang, Laenge und Oberkante
    all: Vec<u16>,
    lines: Vec<(usize, usize, f32)>,
    high: f32,
    /// Fertig gemalter Ausschnitt. Emojis sind teuer, und schon der blinkende Cursor malt das Fenster neu.
    shot: Option<(Look, ID2D1Bitmap1)>,
    chars: usize,
    words: usize,
}

struct Fonts {
    search: IDWriteTextFormat,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    head: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    icon_big: IDWriteTextFormat,
    pin: IDWriteTextFormat,
    small_icon: IDWriteTextFormat,
    /// Kleine Zeichen in der Mitte von Knoepfen
    back: IDWriteTextFormat,
    /// Mit Zeilenumbruch, fuer die Vorschau
    page: IDWriteTextFormat,
    huge: IDWriteTextFormat,
}

/// Der Rand wird gerade gezogen.
struct Drag {
    /// Richtung: -1 links, 1 rechts, 0 gar nicht, und ob nach unten
    edge: (f32, bool),
    /// Maus und Groesse beim Anfassen
    from: POINT,
    size: (f32, f32),
    /// Nach einem Doppelklick bewegt sich nichts mehr.
    still: bool,
}

pub struct Launcher {
    pub hwnd: HWND,
    pub edit: Edit,
    pub visible: bool,
    pub hint: String,
    gfx: Gfx,
    _target: IDCompositionTarget,
    root: IDCompositionVisual2,
    back: Layer,
    mark: Layer,
    front: Layer,
    over: Layer,
    panel: Option<Panel>,
    /// Wo in der Fusszeile "Aktionen" steht
    more: D2D_RECT_F,
    /// So oeffnet man die Dateisuche, fuer die Liste der Aktionen
    pub file_keys: String,
    fonts: Fonts,
    theme: Theme,
    /// Gerade gezeigte Transparenz in Prozent
    glass: u32,
    /// Gerade gezeigter Eckenradius in DIP
    radius: u32,
    /// Eigene Fensterform, solange der Radius keiner von Windows ist
    shape: Option<Shape>,
    /// Oberste Ebene, an ihr schneidet `shape` die Ecken ab
    frame: IDCompositionVisual2,
    /// Energiesparmodus: Windows zeigt dann nirgends durchscheinende Flaechen.
    saver: bool,
    scale: f32,
    items: Vec<Item>,
    sel: usize,
    /// Beides in der ungescrollten Liste gemessen, in DIP
    scroll: Anim,
    mark_y: Anim,
    /// Gezogene Bildlaufleiste: wo im Griff die Maus haelt
    grab: Option<f32>,
    /// Die Maus steht auf der Bildlaufleiste.
    on_bar: bool,
    /// Zwei Zeilen tauschen die Plaetze; laeuft von 1 nach 0
    swap: Anim,
    swapped: (usize, usize),
    /// Es laeuft eine Bewegung, die App soll laufend `frame` aufrufen.
    pub moving: bool,
    /// Kurze Rueckmeldung unten links
    pub flash: Option<&'static str>,
    /// Schneidet den Auswahlbalken am Rand der Liste ab
    list: IDCompositionVisual2,
    /// Dateisuche statt Apps und Befehle
    pub files: bool,
    /// Untermenue "Auto Dark Mode"
    pub auto: bool,
    /// Seite "Transparenz"
    pub sheer: bool,
    /// Seite "Akzentfarbe"
    pub tints: bool,
    /// Seite "Eckenradius"
    pub rounds: bool,
    /// Seite "Fenstergröße"
    pub sizes: bool,
    pub langs: bool,
    /// Seite "Programm beenden"
    pub kills: bool,
    /// Seite "Textbausteine"
    pub texts: bool,
    /// Seite "Zwischenablage-Verlauf"
    pub clips: bool,
    /// Seite "Spiele"
    pub games: bool,
    /// Seite "Kürzel"
    pub names: bool,
    /// Seite "Aktionen für Programme"
    pub acts: bool,
    /// Eingeschaltete Aktionen aller Programme
    pub extras: Vec<Extra>,
    /// Textbaustein anlegen oder aendern: Hinweis im leeren Feld
    pub form: Option<&'static str>,
    /// Das Formular fragt nach einem Kuerzel
    pub naming: bool,
    /// Tastenkombination aufnehmen statt Text eingeben
    pub record: bool,
    /// Rueckfrage zu einem Systembefehl
    pub ask: Option<&'static str>,
    /// Text der leeren Liste
    pub empty: &'static str,
    /// Kompakt-Modus: Fenster startet nur als Suchfeld
    pub compact: bool,
    /// Angepinntes im kompakten Suchfeld als Symbole zeigen
    pub favorites: bool,
    /// Mit den Pfeiltasten aufgeklappt, ohne dass Text dasteht
    browse: bool,
    height: Anim,
    /// Hoehe des zuletzt gezeigten Bildes; so wird auch der Endwert noch gesetzt
    shown_h: f32,
    /// Gezeigte Groesse, ganz aufgeklappt
    w: f32,
    h: f32,
    /// Eingestellte Groesse; auf einem kleinen Bildschirm faellt die gezeigte kleiner aus
    pub size: (u32, u32),
    drag: Option<Drag>,
    /// Symbol unter dem Zeiger
    fav: Option<usize>,
    caret_on: bool,
    text_x: f32,
    mouse: (i32, i32),
    icons: RefCell<HashMap<Rc<str>, Icon>>,
    /// Groesse der Symbole in Pixeln und wann der Vorrat auf der Platte zuletzt geprueft wurde
    pub icon_px: u32,
    pub icons_at: i64,
    /// Zuletzt gezeigte Vorschauen gemerkter Bilder: Name, Bild, Groesse in Pixeln
    views: Vec<(String, Option<ID2D1Bitmap>, u32, u32)>,
    /// Eine Vorschau ist bestellt.
    viewing: bool,
    note: Option<Note>,
    /// So weit ist der Text der Vorschau gescrollt.
    pane: Anim,
    /// Zuletzt nachgesehene Dateigroessen, innen `None` = Datei fehlt, `Err` = noch unterwegs
    bytes: HashMap<Rc<str>, std::result::Result<Option<u64>, ()>>,
    /// Gewaehlter Typ auf den Seiten Zwischenablage und Snippets, 0 = alle
    pub filter: u8,
    pub filters: &'static [&'static str],
    /// Breite, mit der der Auswahlbalken gemalt ist
    mark_w: f32,
}

pub enum Icon {
    Raw(Pixels),
    Ready(ID2D1Bitmap),
    Missing,
}

pub fn attr<T>(hwnd: HWND, a: DWMWINDOWATTRIBUTE, v: T) {
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, a, &v as *const T as _, size_of::<T>() as u32);
    }
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

impl Launcher {
    pub fn new(hwnd: HWND, theme: Theme, glass: u32, radius: u32) -> Result<Self> {
        let gfx = Gfx::new()?;
        let (text, disp, ico) =
            (w!("Segoe UI Variable Text"), w!("Segoe UI Variable Display"), w!("Segoe Fluent Icons"));
        let fonts = Fonts {
            search: gfx.format(disp, 20.0, 400)?,
            body: gfx.format(text, 14.0, 400)?,
            small: gfx.format(text, 12.0, 400)?,
            head: gfx.format(text, 12.0, 600)?,
            icon: gfx.format(ico, 16.0, 400)?,
            icon_big: gfx.format(ico, 18.0, 400)?,
            pin: gfx.format(ico, 12.0, 400)?,
            small_icon: gfx.format(ico, 14.0, 400)?,
            back: gfx.format(ico, 12.0, 400)?,
            page: gfx.format(text, 14.0, 400)?,
            huge: gfx.format(ico, 44.0, 400)?,
        };
        unsafe {
            fonts.page.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            fonts.page.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            fonts.page.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            fonts.small_icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            fonts.back.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            fonts.huge.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            fonts.icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            fonts.icon_big.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let target = gfx.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let root = gfx.dcomp.CreateVisual()?;
            let (back, mark, front, over) = (gfx.layer()?, gfx.layer()?, gfx.layer()?, gfx.layer()?);
            over.opacity(0.0)?;
            back.visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
            back.visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            root.AddVisual(&back.visual, true, None)?;
            let list = gfx.dcomp.CreateVisual()?;
            list.AddVisual(&mark.visual, true, None)?;
            root.AddVisual(&list, true, &back.visual)?;
            root.AddVisual(&front.visual, true, &list)?;
            root.AddVisual(&over.visual, true, &front.visual)?;
            let frame = gfx.dcomp.CreateVisual()?;
            frame.AddVisual(&root, true, None)?;
            target.SetRoot(&frame)?;
            let mut l = Self {
                hwnd,
                edit: Edit::default(),
                visible: false,
                hint: String::new(),
                gfx,
                _target: target,
                root,
                back,
                mark,
                front,
                over,
                panel: None,
                more: rect(0.0, 0.0, 0.0, 0.0),
                file_keys: String::new(),
                fonts,
                theme,
                glass,
                radius,
                shape: None,
                frame,
                saver: false,
                scale: 1.0,
                items: Vec::new(),
                sel: 0,
                scroll: Anim::new(0.0),
                grab: None,
                on_bar: false,
                mark_y: Anim::new(0.0),
                swap: Anim::new(0.0),
                swapped: (0, 0),
                moving: false,
                flash: None,
                list,
                files: false,
                auto: false,
                sheer: false,
                tints: false,
                rounds: false,
                sizes: false,
                langs: false,
                kills: false,
                ask: None,
                texts: false,
                clips: false,
                games: false,
                names: false,
                acts: false,
                extras: Vec::new(),
                form: None,
                naming: false,
                record: false,
                empty: tr("Keine Treffer"),
                compact: false,
                favorites: false,
                browse: false,
                height: Anim::new(SIZE.1 as f32),
                shown_h: SIZE.1 as f32,
                w: SIZE.0 as f32,
                h: SIZE.1 as f32,
                size: SIZE,
                drag: None,
                fav: None,
                caret_on: true,
                text_x: 0.0,
                mouse: (0, 0),
                icons: RefCell::default(),
                icon_px: 0,
                icons_at: 0,
                views: Vec::new(),
                viewing: false,
                note: None,
                pane: Anim::new(0.0),
                bytes: HashMap::new(),
                filter: 0,
                filters: &[],
                mark_w: 0.0,
            };
            l.reshape()?;
            // Meist geht das Fenster auf dem Hauptmonitor auf: dessen Symbole schon bereitlegen.
            l.stock(GetDpiForSystem() as f32 / 96.0);
            Ok(l)
        }
    }

    /// Liste links, Vorschau rechts?
    fn split(&self) -> bool {
        (self.texts || self.clips) && self.form.is_none() && self.ask.is_none()
    }

    /// Breite der Liste
    fn list_w(&self) -> f32 {
        if self.split() { (self.w * 0.36).round().clamp(230.0, 380.0) } else { self.w }
    }

    /// Knopf fuer die Typen, rechts im Suchfeld
    fn filter_box(&self) -> D2D_RECT_F {
        rect(self.w - 14.0 - T_W, 13.0, self.w - 14.0, SEARCH - 14.0)
    }

    fn list_h(&self) -> f32 {
        self.h - SEARCH - FOOT
    }

    /// Der Bildschirm mit dem Fenster ohne Taskleiste
    fn work_area(&self) -> RECT {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
        }
        mi.rcWork
    }

    /// Eingestellte Groesse, soweit sie auf den Bildschirm passt
    fn fitting(&self, a: RECT) -> (f32, f32) {
        let most = |px: i32| (px as f32 / self.scale - 16.0).floor();
        ((self.size.0 as f32).min(most(a.right - a.left)), (self.size.1 as f32).min(most(a.bottom - a.top)))
    }

    /// Mittig, und die Oberkante liegt bei jeder Groesse gleich, solange das Fenster unten noch passt.
    fn place(&self, a: RECT) -> (i32, i32) {
        let x = a.left + (a.right - a.left - self.px(self.w)) / 2;
        let y = a.top + ((a.bottom - a.top - self.px(SIZE.1 as f32)) as f32 * 0.36) as i32;
        (x, y.min(a.bottom - self.px(self.h + 8.0)).max(a.top))
    }

    /// Neue Groesse aus den Einstellungen. Ist das Fenster zu, gilt sie ab dem naechsten Oeffnen.
    pub fn set_size(&mut self, size: (u32, u32)) -> Result<()> {
        if self.size == size {
            return Ok(());
        }
        self.size = size;
        if !self.visible {
            return Ok(());
        }
        let a = self.work_area();
        (self.w, self.h) = self.fitting(a);
        let at = self.place(a);
        self.resized(at)
    }

    /// Zeichnet nach einer Aenderung von `w` und `h` alles neu und setzt das Fenster an seinen Platz.
    fn resized(&mut self, (x, y): (i32, i32)) -> Result<()> {
        self.height = Anim::new(if self.full() { self.h } else { SEARCH });
        self.shown_h = self.height.get();
        self.paint_static()?;
        // Die Auswahl bleibt im Bild.
        if self.items.is_empty() { self.paint()? } else { self.select(self.sel, false)? }
        unsafe { SetWindowPos(self.hwnd, None, x, y, self.px(self.w), self.px(self.shown_h), SWP_NOZORDER | SWP_NOACTIVATE)? };
        self.fit_shape()
    }

    /// Bringt Ecken, Glas und Schatten auf Lage und Groesse des Fensters.
    fn fit_shape(&mut self) -> Result<()> {
        let Some(s) = &mut self.shape else { return Ok(()) };
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r)? };
        s.fit(r, self.radius as f32, self.scale, self.visible)
    }

    /// Anderer Eckenradius. Der von Windows bleibt bei Windows, alles andere uebernimmt `Shape`.
    pub fn set_radius(&mut self, radius: u32) -> Result<()> {
        if self.radius == radius {
            return Ok(());
        }
        self.radius = radius;
        self.reshape()?;
        self.fit_shape()
    }

    fn reshape(&mut self) -> Result<()> {
        if shape::native(self.radius) {
            self.shape = None;
        } else if self.shape.is_none() {
            // Klappt das auf einem Geraet nicht, bleibt es bei den runden Ecken von Windows.
            self.shape = Shape::new(&self.gfx, self.hwnd, &self.frame, self.look()).ok();
        }
        let own = self.shape.is_some();
        // Der Rahmen wird auf die ganze Flaeche ausgedehnt, damit DWM dort Acrylic zeigt.
        let n = if own { 0 } else { -1 };
        let m = MARGINS { cxLeftWidth: n, cxRightWidth: n, cyTopHeight: n, cyBottomHeight: n };
        unsafe { DwmExtendFrameIntoClientArea(self.hwnd, &m)? };
        attr(self.hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, if own || self.radius == 0 { DWMWCP_DONOTROUND } else { DWMWCP_ROUND });
        // Sonst kaemen Rand und Schatten von Windows noch eckig dazu.
        attr(self.hwnd, DWMWA_NCRENDERING_POLICY, if own { DWMNCRP_DISABLED } else { DWMNCRP_USEWINDOWSTYLE });
        self.set_theme(self.theme)
    }

    /// Das Theme, wie es das Fenster gerade zeigen soll
    fn look(&self) -> Theme {
        // Beim eigenen Glas muss Husch den Energiesparmodus selbst beachten.
        let glass = self.theme.transparency && !(self.saver && !shape::native(self.radius));
        Theme { transparency: glass, ..self.theme }
    }

    /// Rundung von Auswahl und Aktionsliste: passt zu den Ecken des Fensters.
    fn inner(&self) -> f32 {
        let r = self.radius as f32;
        if r <= 8.0 { r.max(2.0) } else { 8.0 + (r - 8.0) / 3.0 }
    }

    /// Liegt die Stelle am ziehbaren Rand? Links, rechts, unten und die beiden unteren Ecken.
    fn edge_at(&self, x: i32, y: i32) -> Option<(f32, bool)> {
        if self.panel.is_some() {
            return None;
        }
        let (x, y, h) = (x as f32 / self.scale, y as f32 / self.scale, self.height.get());
        // Neben der Bildlaufleiste ist der Rand schmaler, sie soll sich weiter greifen lassen.
        let list = self.full() && !self.split() && (SEARCH..self.h - FOOT).contains(&y) && self.bar(self.rows().1).is_some();
        let right = |near: f32| if list { near.min(3.0) } else { near };
        let side = |near: f32| if x < near { -1.0 } else if x >= self.w - right(near) { 1.0 } else { 0.0 };
        let low = |near: f32| self.full() && y >= h - near;
        // An den Ecken darf man etwas ungenauer treffen.
        match (side(EDGE), low(EDGE)) {
            (0.0, false) => None,
            (s, true) => Some((if s == 0.0 { side(3.0 * EDGE) } else { s }, true)),
            (s, false) => Some((s, low(3.0 * EDGE))),
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    fn pointer(&self, x: i32, y: i32) -> POINT {
        let mut p = POINT { x, y };
        unsafe {
            // Das Fenster wandert beim Ziehen mit, deshalb zaehlt die Stelle auf dem Bildschirm.
            // Tests haben keine echte Maus.
            let _ = if cfg!(feature = "dry") { ClientToScreen(self.hwnd, &mut p).ok() } else { GetCursorPos(&mut p) };
        }
        p
    }

    fn drag_to(&mut self, x: i32, y: i32) -> Result<()> {
        let p = self.pointer(x, y);
        let Some(d) = self.drag.as_ref().filter(|d| !d.still) else { return Ok(()) };
        let a = self.work_area();
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r)? };
        let fit = |v: f32, range: std::ops::RangeInclusive<u32>, px: i32| {
            let most = (px as f32 / self.scale).floor().min(*range.end() as f32);
            v.round().min(most).max(*range.start() as f32)
        };
        let (side, low) = d.edge;
        let (mut w, mut h) = (self.w, self.h);
        if side != 0.0 {
            // Das Fenster bleibt mittig, also waechst es auf beiden Seiten.
            w = fit(d.size.0 + 2.0 * side * (p.x - d.from.x) as f32 / self.scale, WIDE, a.right - a.left - self.px(16.0));
            self.size.0 = w as u32;
        }
        if low {
            h = fit(d.size.1 + (p.y - d.from.y) as f32 / self.scale, HIGH, a.bottom - r.top);
            self.size.1 = h as u32;
        }
        if (w, h) == (self.w, self.h) {
            return Ok(());
        }
        (self.w, self.h) = (w, h);
        let x = if side != 0.0 { a.left + (a.right - a.left - self.px(w)) / 2 } else { r.left };
        self.resized((x, r.top))
    }

    /// Zeigt am Rand den passenden Mauszeiger. `false` = der gewoehnliche
    pub fn cursor(&self) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
            let Some((side, low)) = self.edge_at(p.x, p.y) else { return false };
            let id = match (low, side) {
                (false, _) => IDC_SIZEWE,
                (true, 0.0) => IDC_SIZENS,
                (true, s) if s > 0.0 => IDC_SIZENWSE,
                _ => IDC_SIZENESW,
            };
            if let Ok(c) = LoadCursorW(None, id) {
                SetCursor(Some(c));
            }
        }
        true
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    pub fn gfx(&self) -> Gfx {
        self.gfx.clone()
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn set_theme(&mut self, t: Theme) -> Result<()> {
        self.theme = t;
        attr(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL(t.dark as i32));
        attr(
            self.hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            if t.transparency && self.shape.is_none() { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_NONE },
        );
        let look = self.look();
        if let Some(s) = &mut self.shape {
            s.set_theme(look)?;
        }
        // Reduzierte Animationen: auch das Einblenden durch Windows selbst abschalten.
        // Die eigene Form blendet Husch selbst ein und aus.
        attr(self.hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, BOOL((!t.animations || self.shape.is_some()) as i32));
        self.paint_static()?;
        self.paint_panel()?;
        self.paint()?;
        // Rand und Schatten sind hell und dunkel verschieden.
        if self.visible { self.fit_shape() } else { Ok(()) }
    }

    /// Nur der Hintergrund aendert sich, Text und Liste bleiben stehen.
    pub fn set_glass(&mut self, glass: u32) -> Result<()> {
        if self.glass == glass {
            return Ok(());
        }
        self.glass = glass;
        self.paint_static()?;
        self.gfx.commit()
    }

    /// Nur die Akzentfarbe aendert sich.
    pub fn set_accent(&mut self, c: D2D1_COLOR_F) -> Result<()> {
        if self.theme.accent == c {
            return Ok(());
        }
        self.theme.accent = c;
        self.paint_static()?;
        self.paint()
    }

    /// Hintergrund und Auswahlbalken aendern sich nur mit Theme, Transparenz oder Skalierung.
    fn paint_static(&mut self) -> Result<()> {
        let (t, s, glass) = (self.look(), self.scale, self.glass);
        self.back.draw(&self.gfx, 8, 8, 1.0, |c| {
            // Clear rechnet die Deckkraft selbst ein, die Farbe darf es nicht schon sein.
            unsafe { c.dc.Clear(Some(&t.back(glass))) };
            Ok(())
        })?;
        let (w, h) = (self.px(self.w), self.px(self.h));
        unsafe {
            self.back.visual.SetTransform2(&Matrix3x2 {
                m11: w as f32 / 8.0,
                m12: 0.0,
                m21: 0.0,
                m22: h as f32 / 8.0,
                m31: 0.0,
                m32: 0.0,
            })?;
            self.mark.visual.SetOffsetX2(PAD * s)?;
            self.list.SetClip2(&rect(0.0, self.px(SEARCH) as f32, w as f32, self.px(self.h - FOOT) as f32))?;
        }
        self.paint_mark()
    }

    /// Auswahlbalken, so breit wie die Liste
    fn paint_mark(&mut self) -> Result<()> {
        let (t, s, round) = (self.look(), self.scale, self.inner());
        self.mark_w = self.list_w();
        let wide = self.mark_w - 2.0 * PAD;
        let (mw, mh) = (self.px(wide), self.px(ROW));
        self.mark.draw(&self.gfx, mw as u32, mh as u32, s, |c| {
            c.fill(rect(0.0, 0.0, wide, ROW), round, t.select());
            c.fill(rect(0.0, 12.0, 3.0, ROW - 12.0), 1.5, t.accent);
            Ok(())
        })
    }

    /// In einem Untermenue statt auf der Startseite?
    pub fn sub(&self) -> bool {
        self.files || self.auto || self.sheer || self.tints || self.rounds || self.sizes || self.langs || self.kills || self.texts || self.clips || self.games || self.names || self.acts || self.form.is_some() || self.ask.is_some()
    }

    pub fn choose(&mut self, a: &Action) -> Result<()> {
        match self.items.iter().position(|i| i.action == *a) {
            Some(i) => self.select(i, false),
            None => Ok(()),
        }
    }

    /// Ist (oder wird) die Liste sichtbar?
    fn full(&self) -> bool {
        !self.compact || self.sub() || self.browse || !self.edit.text.is_empty()
    }

    /// Klappt das Fenster passend zum Suchtext auf oder zu.
    fn fit_height(&mut self) -> Result<()> {
        let secs = if self.visible { self.secs(MOVE_S) } else { 0.0 };
        self.height.go(if self.full() { self.h } else { SEARCH }, secs);
        self.moving |= self.height.active();
        if self.visible { self.apply_height() } else { Ok(()) }
    }

    fn apply_height(&mut self) -> Result<()> {
        let (w, h) = (self.px(self.w), self.px(self.height.get()));
        unsafe { SetWindowPos(self.hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)? };
        self.fit_shape()
    }

    /// Seitenwechsel: der neue Inhalt gleitet von rechts (hinein) oder links (zurueck) an seinen Platz.
    pub fn slide_page(&mut self, forward: bool) -> Result<()> {
        if !self.theme.animations || !self.visible {
            return Ok(());
        }
        let from = if forward { PAGE_X } else { -PAGE_X } * self.scale;
        let x = self.gfx.ease(from, 0.0, PAGE_S)?;
        unsafe {
            self.front.visual.SetOffsetX(&x)?;
            self.list.SetOffsetX(&x)?;
        }
        let fade = self.gfx.ease(0.0, 1.0, PAGE_S)?;
        self.front.animate_opacity(&fade)?;
        if !self.items.is_empty() {
            self.mark.animate_opacity(&fade)?;
        }
        self.gfx.commit()
    }

    /// Nur den Suchtext neu zeigen; die Trefferliste folgt, sobald sie da ist.
    pub fn typed(&mut self) -> Result<()> {
        self.fit_height()?;
        self.paint()
    }

    /// Plaetze der angepinnten Eintraege im kompakten Suchfeld.
    fn favs(&self) -> Vec<(usize, D2D_RECT_F)> {
        if !self.favorites || self.full() {
            return Vec::new();
        }
        let n = self.items.iter().take_while(|i| i.pinned).count();
        let left = self.w - 12.0 - 40.0 * n as f32;
        (0..n).map(|i| (i, left + 40.0 * i as f32)).map(|(i, x)| (i, rect(x, 11.0, x + 38.0, 49.0))).collect()
    }

    /// `keep`: Auswahl behalten, weil sich nur die App-Liste im Hintergrund erneuert hat.
    pub fn set_items(&mut self, items: Vec<Item>, keep: bool) -> Result<()> {
        let was = self.selected();
        self.replace(items, keep)?;
        // Die offenen Aktionen gehoeren zu genau diesem Eintrag.
        if was != self.selected() { self.close_panel() } else { Ok(()) }
    }

    fn replace(&mut self, items: Vec<Item>, keep: bool) -> Result<()> {
        let old = if keep { self.selected() } else { None };
        self.swap = Anim::new(0.0);
        self.items = items;
        self.fav = None;
        self.fit_height()?;
        if let Some(i) = old.and_then(|o| self.items.iter().position(|i| i.action == o)) {
            return self.select(i, false);
        }
        self.sel = 0;
        self.scroll = Anim::new(0.0);
        self.place_mark(false)?;
        self.paint()
    }

    /// Verschieben geht nur in der Ansicht ohne Suchtext, denn nur dort steht die eigene Reihenfolge.
    fn sortable(&self) -> bool {
        !self.sub() && self.edit.string().trim().is_empty() && self.items.get(self.sel).is_some_and(|i| i.pinned)
    }

    pub fn index(&self) -> usize {
        self.sel
    }

    /// Zeigt, wie die Auswahl von Platz `from` an ihren neuen Platz gleitet.
    pub fn slide(&mut self, from: usize) -> Result<()> {
        let (to, secs) = (self.sel, self.secs(MOVE_S));
        let rows = self.rows().0;
        if from == to || from >= rows.len() {
            return Ok(());
        }
        self.swapped = (from, to);
        self.swap.restart(1.0, 0.0, secs);
        self.mark_y.restart(rows[from].0, rows[to].0, secs);
        self.sync_mark()?;
        self.paint()
    }

    /// Waehlt nach dem Loeschen die Zeile, die an dieselbe Stelle gerueckt ist.
    pub fn go_near(&mut self, i: usize) -> Result<()> {
        self.select(i.min(self.items.len().saturating_sub(1)), false)
    }

    pub fn selected(&self) -> Option<Action> {
        self.items.get(self.sel).map(|i| i.action.clone())
    }

    /// Holt die gemerkten Symbole fuer diese Skalierung, falls es nicht schon die richtigen sind.
    fn stock(&mut self, scale: f32) {
        let size = (24.0 * scale).round() as u32;
        if size != self.icon_px {
            let s = stock::load(size);
            (self.icon_px, self.icons_at) = (size, s.at);
            *self.icons.borrow_mut() = ready(s, size);
        }
    }

    /// Welche dieser Programme und der gaengigen Dateiarten haben noch kein Symbol?
    pub fn without_icon<'a>(&self, apps: impl Iterator<Item = &'a Rc<str>>) -> Vec<String> {
        let have = self.icons.borrow();
        let kinds = stock::COMMON.iter().map(|k| format!("F|{k}|"));
        apps.map(|id| id.to_string()).chain(kinds).filter(|id| !have.contains_key(stock::key(id))).collect()
    }

    /// Apps der aktuellen Liste, deren Symbol noch fehlt.
    pub fn missing_icons(&self) -> (Vec<String>, u32) {
        let have = self.icons.borrow();
        let mut asked = std::collections::HashSet::new();
        let ids = self.items.iter().filter_map(|i| match &i.action {
            Action::App(id) | Action::Act(_, id) if asked.insert(id.clone()) && !have.contains_key(id) => Some(id.to_string()),
            // "F|Pfad" steht fuer das Symbol dieser einen Datei
            Action::Kill(_, k) if asked.insert(k.clone()) && !have.contains_key(k) => {
                Some(k.strip_prefix("F|").map_or(k.to_string(), |p| format!("{k}|{p}")))
            }
            Action::File(p, k) if asked.insert(k.clone()) && !have.contains_key(k) => Some(format!("{k}|{p}")),
            Action::Clip(_, k, p) if !k.is_empty() && asked.insert(k.clone()) && !have.contains_key(k) => {
                Some(if p.is_empty() { k.to_string() } else { format!("{k}|{p}") })
            }
            _ => None,
        });
        (ids.collect(), self.icon_px)
    }

    /// Symbole einzelner Dateien koennten viele werden, deshalb nach der Dateisuche vergessen. Dateiarten bleiben.
    pub fn drop_file_icons(&mut self) {
        let mut kinds = 0;
        self.icons.borrow_mut().retain(|k, i| {
            let kind = stock::kind(k).is_some();
            kinds += kind as usize;
            !k.starts_with("F|") || kind && kinds <= stock::KINDS && !matches!(i, Icon::Missing)
        });
    }

    fn detail(&self) -> Option<&Detail> {
        self.items.get(self.sel).filter(|_| self.split())?.detail.as_deref()
    }

    /// So viele Angaben passen unter die Vorschau, dazu die Hoehe der Vorschau.
    fn body(&self) -> (usize, f32) {
        let n = self.detail().map_or(0, |d| d.facts.len());
        // In einem niedrigen Fenster fallen die letzten Angaben weg.
        let n = n.min(((self.list_h() - 150.0) / FACT).max(1.0) as usize);
        (n, self.list_h() - 2.0 * GAP - if n > 0 { 34.0 + FACT * n as f32 } else { 0.0 })
    }

    /// Breite des Inhalts rechts
    fn room(&self) -> f32 {
        self.w - self.list_w() - 2.0 * GAP
    }

    /// Bricht den Text der Auswahl um, falls es nicht noch der vorige ist.
    fn read_note(&mut self) -> Result<()> {
        let room = self.room() - 4.0;
        let Some(text) = self.detail().filter(|d| d.view.is_none() && d.color.is_none()).map(|d| d.text.clone()) else {
            self.note = None;
            return Ok(());
        };
        if self.note.as_ref().is_some_and(|n| n.room == room && n.text == text) {
            return Ok(());
        }
        let (mut u, mut n) = (Vec::new(), 0);
        for c in text.chars().take(SHOWN) {
            u.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            n += c.len_utf8();
        }
        if n < text.len() {
            u.extend(" …".encode_utf16());
        }
        let layout = self.gfx.layout(&u, &self.fonts.page, room, 100_000.0)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        let mut lines = Vec::new();
        unsafe {
            layout.GetMetrics(&mut m)?;
            let mut raw = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
            let mut n = 0;
            layout.GetLineMetrics(Some(&mut raw), &mut n)?;
            let (mut at, mut y) = (0, 0.0);
            for l in raw {
                lines.push((at, l.length as usize, y));
                at += l.length as usize;
                y += l.height;
            }
        }
        self.note = Some(Note { room, all: u, lines, shot: None, high: m.height, chars: text.chars().count(), words: text.split_whitespace().count(), text });
        self.pane = Anim::new(0.0);
        Ok(())
    }

    /// Malt den sichtbaren Ausschnitt des Textes, falls er sich geaendert hat.
    fn shoot_note(&mut self, body: f32) -> Result<()> {
        let look = (self.snap(self.pane.get()), body, self.scale, self.theme.dark);
        let (w, h, ink) = (self.px(self.room()).max(1) as u32, self.px(body).max(1) as u32, self.theme.text());
        let Some(n) = self.note.as_mut().filter(|n| n.shot.as_ref().is_none_or(|s| s.0 != look)) else { return Ok(()) };
        let seen = |l: &&(usize, usize, f32)| l.2 < look.0 + body;
        let first = n.lines.partition_point(|l| l.2 <= look.0).saturating_sub(1);
        let (Some(a), Some(b)) = (n.lines.get(first), n.lines[first..].iter().take_while(seen).last()) else { return Ok(()) };
        let part = self.gfx.layout(&n.all[a.0..b.0 + b.1], &self.fonts.page, n.room, 100_000.0)?;
        let y = a.2 - look.0;
        n.shot = Some((look, self.gfx.shot(w, h, self.scale, |c| c.layout(&part, 0.0, y, ink))?));
        Ok(())
    }

    /// Scrollt den Text der Vorschau. `false` = es gibt nichts zu scrollen.
    fn scroll_note(&mut self, by: f32, secs: f32) -> Result<bool> {
        let max = self.note.as_ref().map_or(0.0, |n| n.high - self.body().1).max(0.0);
        if max <= 0.0 {
            return Ok(false);
        }
        self.pane.go((self.pane.target() + by).clamp(0.0, max), secs);
        self.moving |= self.pane.active();
        self.paint().map(|_| true)
    }

    /// Datei, deren Groesse noch fehlt
    pub fn want_size(&mut self) -> Option<String> {
        let path = self.detail()?.facts.iter().find_map(|f| if let Fact::Size(p) = &f.1 { Some(p.clone()) } else { None })?;
        if !self.visible || self.bytes.contains_key(&path) {
            return None;
        }
        self.bytes.insert(path.clone(), Err(()));
        Some(path.to_string())
    }

    pub fn put_size(&mut self, path: &str, n: Option<u64>) {
        self.bytes.insert(path.into(), Ok(n));
    }

    /// Bild, dessen Vorschau noch fehlt, mit der groessten passenden Breite und Hoehe
    pub fn want_view(&mut self) -> Option<(String, u32, u32)> {
        if self.viewing || !self.visible {
            return None;
        }
        let name = self.detail()?.view.as_ref().filter(|p| !self.views.iter().any(|v| *v.0 == ***p))?.to_string();
        self.viewing = true;
        Some((name, self.px(self.room()).max(1) as u32, self.px(self.body().1).max(1) as u32))
    }

    pub fn put_view(&mut self, name: String, view: Option<(u32, u32, Vec<u8>)>) {
        self.viewing = false;
        let (w, h) = view.as_ref().map_or((0, 0), |v| (v.0, v.1));
        let b = view.and_then(|(w, h, px)| self.gfx.bitmap(w, h, &px));
        self.views.push((name, b, w, h));
        if self.views.len() > 6 {
            self.views.remove(0);
        }
    }

    /// Vergisst Vorschau und Vorschaubild, `None` = alle.
    pub fn forget(&mut self, name: Option<&str>) {
        self.views.retain(|v| name.is_some_and(|n| n != v.0));
        self.icons.borrow_mut().retain(|k, _| k.strip_prefix("C|").is_none_or(|k| name.is_some_and(|n| n != k)));
    }

    pub fn drop_views(&mut self) {
        self.views.clear();
        self.bytes.clear();
        self.note = None;
    }

    pub fn put_icon(&mut self, id: String, size: u32, px: Option<Pixels>) {
        // Inzwischen auf einem Monitor mit anderer Skalierung: verwerfen.
        if size == self.icon_px {
            self.icons.borrow_mut().insert(stock::key(&id).into(), px.map_or(Icon::Missing, Icon::Raw));
        }
    }

    /// y-Position jeder Zeile im ungescrollten Inhalt; `head` = davor steht ein Abschnittstitel.
    fn rows(&self) -> (Vec<(f32, bool)>, f32) {
        let (mut y, mut last) = (4.0, "");
        let mut v = Vec::with_capacity(self.items.len());
        for i in &self.items {
            let head = i.section != last;
            if head {
                y += HEAD;
                last = i.section;
            }
            v.push((y, head));
            y += ROW;
        }
        (v, y + 6.0)
    }

    fn secs(&self, s: f32) -> f32 {
        if self.theme.animations { s } else { 0.0 }
    }

    fn place_mark(&mut self, animate: bool) -> Result<()> {
        if self.mark_w != self.list_w() {
            self.paint_mark()?;
        }
        let y = self.rows().0.get(self.sel).map(|r| r.0);
        let Some(y) = y else {
            return self.mark.opacity(0.0);
        };
        self.mark.opacity(1.0)?;
        let secs = if animate { self.secs(MOVE_S) } else { 0.0 };
        if animate {
            self.mark_y.go(y, secs);
        } else {
            self.mark_y = Anim::new(y);
        }
        self.sync_mark()
    }

    /// Rundet auf ganze Bildpunkte. Sonst springen Schrift und Symbole beim Scrollen zu
    /// verschiedenen Zeitpunkten auf den naechsten Bildpunkt, und die Symbole zittern.
    fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    /// Setzt den Balken an seine augenblickliche Stelle. Er folgt dabei der Liste.
    fn sync_mark(&mut self) -> Result<()> {
        self.moving = self.scroll.active() || self.mark_y.active() || self.swap.active() || self.height.active() || self.pane.active();
        let y = (SEARCH + self.mark_y.get() - self.snap(self.scroll.get())) * self.scale;
        unsafe { self.mark.visual.SetOffsetY2(y.round()) }
    }

    /// Naechstes Bild einer laufenden Bewegung.
    pub fn frame(&mut self) -> Result<()> {
        let scrolling = self.scroll.active() || self.swap.active() || self.pane.active();
        if self.height.active() || self.height.target() != self.shown_h {
            self.apply_height()?;
            self.shown_h = self.height.get();
        }
        self.sync_mark()?;
        // Nach dem Ende noch einmal zeichnen, damit alles genau am Ziel steht.
        if scrolling || !self.moving { self.paint() } else { self.gfx.commit() }
    }

    /// Bildlaufleiste fuer eine Liste dieser Hoehe
    fn bar(&self, total: f32) -> Option<Bar> {
        Bar::new(SEARCH + 2.0, self.list_h() - 4.0, self.list_h(), total)
    }

    /// Steht die Maus auf der Bildlaufleiste?
    fn bar_at(&self, x: i32, y: i32) -> Option<Bar> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let near = self.full() && self.panel.is_none() && (self.list_w() - 14.0..self.list_w()).contains(&x) && (SEARCH..self.h - FOOT).contains(&y);
        if near { self.bar(self.rows().1) } else { None }
    }

    /// Die Liste folgt direkt der Maus.
    fn pull(&mut self, y: i32) -> Result<()> {
        let Some((g, b)) = self.grab.zip(self.bar(self.rows().1)) else { return Ok(()) };
        self.scroll = Anim::new(b.pull(g, y as f32 / self.scale));
        self.keep_seen();
        self.place_mark(false)?;
        self.paint()
    }

    /// Ist der ausgewaehlte Eintrag aus dem Bild gerutscht, gilt der naechste sichtbare.
    fn keep_seen(&mut self) {
        let (rows, to) = (self.rows().0, self.scroll.target());
        let seen = |i: &usize| rows[*i].0 >= to && rows[*i].0 + ROW <= to + self.list_h();
        if self.sel < rows.len() && !seen(&self.sel) {
            let up = rows[self.sel].0 > to;
            let mut v = (0..rows.len()).filter(seen);
            if let Some(i) = if up { v.next_back() } else { v.next() } {
                self.sel = i;
            }
        }
    }

    /// Laesst die Bildlaufleiste los. `false` = sie war gar nicht angefasst.
    fn let_go(&mut self) -> bool {
        let drag = self.drag.take().is_some();
        if drag {
            // Bilder in der neuen Groesse noch einmal holen
            self.views.clear();
        }
        let held = self.grab.take().is_some() | drag;
        if held {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        held
    }

    /// Ein anderes Fenster hat die Maus uebernommen.
    pub fn lost_mouse(&mut self) -> Result<()> {
        self.drag = None;
        if self.grab.take().is_some() { self.paint() } else { Ok(()) }
    }

    fn scroll_to(&mut self, to: f32, secs: f32) {
        let max = (self.rows().1 - self.list_h()).max(0.0);
        let (to, now) = (to.clamp(0.0, max), self.scroll.get());
        // Sehr weite Wege (vom Ende zum Anfang) nur auf dem letzten Stueck zeigen.
        if (to - now).abs() > self.list_h() * 1.5 && secs > 0.0 {
            let near = to + self.list_h() * (now - to).signum();
            self.mark_y = Anim::new(self.mark_y.get() + near - now);
            self.scroll.restart(near, to, secs);
        } else {
            self.scroll.go(to, secs);
        }
    }

    fn select(&mut self, i: usize, animate: bool) -> Result<()> {
        if i >= self.items.len() {
            return Ok(());
        }
        self.sel = i;
        let (rows, _) = self.rows();
        let (y, head) = rows[i];
        // Oben und unten bleibt je ein Nachbar sichtbar, so sieht man, wie es weitergeht.
        let top = if head { y - HEAD - 4.0 } else { y - ROW };
        let to = self.scroll.target().min(top).max(y + 2.0 * ROW - self.list_h());
        let secs = if animate { self.secs(MOVE_S) } else { 0.0 };
        self.scroll_to(to, secs);
        self.place_mark(animate)?;
        self.paint()
    }

    fn run_label(&self) -> &'static str {
        match self.selected() {
            Some(Action::Copy(_)) => tr("Kopieren"),
            Some(Action::Snippet(..) | Action::Clip(..)) => tr("Einfügen"),
            Some(Action::Log(Log::Switch | Log::Wipe) | Action::Acts(Acts::Switch(_))) => tr("Auswählen"),
            Some(Action::Plan(Plan::Set(_))) => tr("Auswählen"),
            Some(Action::Names(Names::Save)) => tr("Speichern"),
            Some(Action::Names(Names::Drop)) => tr("Entfernen"),
            Some(Action::App(_) | Action::Cmd(_) | Action::Act(..)) if self.names => tr("Kürzel eingeben"),
            Some(Action::Kill(..)) => tr("Beenden"),
            Some(Action::Quote(_)) => tr("Im Browser öffnen"),
            Some(Action::Web(_)) => tr("Im Web suchen"),
            Some(Action::Find(_)) => tr("Dateien suchen"),
            Some(Action::Act(..)) => tr("Ausführen"),
            Some(Action::App(_)) if self.games => tr("Spielen"),
            Some(Action::Games(Games::Add)) => tr("Datei auswählen"),
            Some(Action::Glass(Some(_)) | Action::Round(Some(_)) | Action::Accent(Some(_)) | Action::Size(Some(_)) | Action::Lang(_)) => tr("Übernehmen"),
            Some(Action::Plan(Plan::Wall(_))) => tr("Bild auswählen"),
            Some(Action::Plan(Plan::Here)) => tr("Standort ermitteln"),
            Some(Action::Sure(_)) => tr("Auswählen"),
            Some(Action::Texts(Texts::Next)) => tr("Weiter"),
            Some(Action::Texts(Texts::Keep | Texts::NoKeys)) => tr("Speichern"),
            Some(Action::Cmd(Cmd::Page(_))) => tr("Öffnen"),
            _ if self.sub() => tr("Öffnen"),
            _ => tr("Ausführen"),
        }
    }

    /// Alles, was mit der Auswahl und in dieser Ansicht gerade geht.
    fn entries(&self) -> Vec<Entry> {
        let mut v = Vec::new();
        let mut add = |label, keys: &str, next| v.push(Entry { label, keys: keys.into(), next });
        let item = self.items.get(self.sel);
        // Beim Verwalten der Kuerzel geht es nur um diese, nicht ums Starten.
        let manage = self.names;
        if let Some(i) = item.filter(|_| manage) {
            add(self.run_label(), "↵", Next::Run);
            if matches!(i.action, Action::App(_) | Action::Cmd(_) | Action::Act(..)) {
                add(tr("Kürzel entfernen"), tr("Strg+D"), Next::Remove);
            }
        }
        if let Some(i) = item.filter(|_| !manage) {
            add(self.run_label(), "↵", Next::Run);
            if let Action::File(..) = i.action {
                add(tr("Im Explorer zeigen"), tr("Strg+↵"), Next::Reveal);
            }
            // Was dieses Programm kann, oder was andere mit dieser Datei koennen
            for (n, x) in self.extras.iter().enumerate() {
                let fits = match &i.action {
                    Action::App(id) => *id == x.app,
                    Action::File(path, k) => match x.needs {
                        Needs::Nothing => false,
                        Needs::Folder => **k == *"F|:",
                        Needs::Path => !crate::apps::is_program(path),
                    },
                    _ => false,
                };
                if fits {
                    let ask = matches!(i.action, Action::App(_)) && x.needs != Needs::Nothing;
                    add(if ask { tr("Ordner öffnen …") } else { x.label }, "", Next::Act(n));
                }
            }
            let program = match &i.action {
                Action::App(_) => true,
                Action::File(path, _) => crate::apps::is_program(path),
                _ => false,
            };
            if program {
                add(tr("Als Administrator ausführen"), tr("Strg+Umschalt+↵"), Next::Admin);
            }
            // Ordner sind keine Spiele, alles andere darf man selbst dazu erklaeren.
            if matches!(&i.action, Action::App(_)) || matches!(&i.action, Action::File(_, k) if **k != *"F|:") {
                let is = i.kind == tr(GAME) || self.games;
                add(if is { tr("Nicht mehr als Spiel behandeln") } else { tr("Als Spiel behandeln") }, tr("Strg+G"), Next::Game);
            }
            if let Action::App(_) | Action::Cmd(_) | Action::Act(..) = i.action {
                add(tr("Kürzel festlegen"), tr("Strg+N"), Next::Name);
            }
            match i.action {
                Action::File(..) => add(tr("Pfad kopieren"), tr("Strg+Umschalt+C"), Next::CopyPath),
                Action::App(_) | Action::Cmd(_) | Action::Snippet(..) | Action::Act(..) => {
                    add(if i.pinned { tr("Nicht mehr anpinnen") } else { tr("Anpinnen") }, tr("Strg+P"), Next::Pin)
                }
                Action::Plan(Plan::Wall(_)) if self.edit.text.is_empty() => add(tr("Bild entfernen"), tr("Entf"), Next::Clear),
                Action::Plan(Plan::Here) if self.edit.text.is_empty() => add(tr("Standort löschen"), tr("Entf"), Next::Clear),
                Action::Copy(_) | Action::Plan(_) | Action::Glass(_) | Action::Round(_) | Action::Accent(_) | Action::Size(_) | Action::Lang(_) | Action::Sure(_) | Action::Texts(_) | Action::Clip(..) | Action::Log(_) | Action::Games(_) | Action::Names(_) | Action::Acts(_) | Action::Kill(..) | Action::Quote(_) | Action::Web(_) | Action::Find(_) => {}
            }
            if let Action::Clip(..) = i.action {
                add(tr("Nur kopieren"), tr("Strg+↵"), Next::CopyClip);
                add(tr("Löschen"), tr("Strg+D"), Next::Remove);
            }
            if self.split() {
                add(tr("Liste filtern"), tr("Strg+T"), Next::Filters);
            }
            if let Action::Snippet(..) = i.action {
                add(tr("Bearbeiten"), tr("Strg+E"), Next::Edit);
                add(tr("Löschen"), tr("Strg+D"), Next::Remove);
            }
            if self.sortable() {
                let pins = self.items.iter().filter(|i| i.pinned).count();
                if self.sel > 0 {
                    add(tr("Nach oben schieben"), tr("Strg+↑"), Next::Shift(true));
                }
                if self.sel + 1 < pins {
                    add(tr("Nach unten schieben"), tr("Strg+↓"), Next::Shift(false));
                }
            }
        }
        if !self.sub() && item.is_none_or(|i| !matches!(i.action, Action::Cmd(Cmd::Files) | Action::Find(_))) {
            add(tr("Dateien suchen"), &self.file_keys, Next::Files);
        }
        let esc = match (self.edit.text.is_empty(), self.sub()) {
            _ if self.form.is_some() && !self.naming => tr("Einen Schritt zurück"),
            _ if self.naming => tr("Abbrechen"),
            (false, _) => tr("Eingabe löschen"),
            (true, true) => tr("Zurück zur Startseite"),
            (true, false) => tr("Husch schließen"),
        };
        add(esc, "Esc", Next::Hide);
        v
    }

    fn open_panel(&mut self, at: Option<(f32, f32)>) -> Result<()> {
        if !self.full() {
            self.browse = true;
            self.fav = None;
            self.fit_height()?;
            self.select(0, false)?;
        }
        self.panel = Some(Panel { entries: self.entries(), sel: 0, first: 0, at, wide: P_W });
        self.show_panel()
    }

    /// Klappt die Auswahl der Typen unter ihrem Knopf auf.
    pub fn open_filters(&mut self) -> Result<()> {
        if !self.split() {
            return Ok(());
        }
        let on = self.filter as usize;
        let row = |(i, l): (usize, &&'static str)| Entry { label: tr(l), keys: if i == on { TICK } else { "" }.into(), next: Next::Filter(i as u8) };
        let entries = self.filters.iter().enumerate().map(row).collect();
        let b = self.filter_box();
        self.panel = Some(Panel { entries, sel: on, first: 0, at: Some((b.left, b.bottom + 4.0)), wide: T_W });
        self.show_panel()
    }

    fn show_panel(&mut self) -> Result<()> {
        self.paint_panel()?;
        let secs = self.secs(MOVE_S);
        if secs > 0.0 {
            let y = self.panel_pos().1 * self.scale;
            self.over.animate_opacity(&self.gfx.ease(0.0, 1.0, secs)?)?;
            unsafe { self.over.visual.SetOffsetY(&self.gfx.ease(y + 8.0 * self.scale, y.round(), secs)?)? };
        } else {
            self.over.opacity(1.0)?;
        }
        self.gfx.commit()
    }

    fn close_panel(&mut self) -> Result<()> {
        if self.panel.take().is_none() {
            return Ok(());
        }
        self.over.opacity(0.0)?;
        self.gfx.commit()
    }

    /// So viele Aktionen passen in das Fenster.
    fn shown(&self) -> usize {
        (((self.h - FOOT - 12.0 - 2.0 * P_PAD) / P_ROW) as usize).min(P_SHOWN)
    }

    fn panel_w(&self) -> f32 {
        self.panel.as_ref().map_or(P_W, |p| p.wide)
    }

    /// Linke obere Ecke der Liste, immer ganz im Fenster
    fn panel_pos(&self) -> (f32, f32) {
        let n = self.panel.as_ref().map_or(0, |p| p.entries.len().min(self.shown()));
        let (right, low) = (self.w - 8.0 - self.panel_w(), self.h - FOOT - 6.0 - 2.0 * P_PAD - P_ROW * n as f32);
        self.panel.as_ref().and_then(|p| p.at).map_or((right, low), |(x, y)| (x.min(right).max(8.0), y.min(low).max(6.0)))
    }

    /// Zeile der offenen Liste an dieser Stelle des Fensters
    fn panel_at(&self, x: i32, y: i32) -> Option<usize> {
        let p = self.panel.as_ref()?;
        let (left, top) = self.panel_pos();
        let (x, y) = (x as f32 / self.scale - left, y as f32 / self.scale - top - P_PAD);
        let i = (y / P_ROW).floor();
        ((0.0..p.wide).contains(&x) && (0.0..self.shown() as f32).contains(&i) && (i as usize) < p.entries.len()).then_some(i as usize + p.first)
    }

    fn paint_panel(&mut self) -> Result<()> {
        let (shown, round) = (self.shown(), self.inner());
        let Some(p) = &self.panel else { return Ok(()) };
        let wide = p.wide;
        let (g, f, t, s) = (&self.gfx, &self.fonts, self.theme, self.scale);
        let h = 2.0 * P_PAD + P_ROW * p.entries.len().min(shown) as f32;
        let bar = Bar::new(P_PAD, h - 2.0 * P_PAD, shown as f32, p.entries.len() as f32);
        let (pw, ph) = ((wide * s).round() as u32, (h * s).round() as u32);
        self.over.draw(g, pw, ph, s, |c| {
            c.fill(rect(0.0, 0.0, wide, h), round, t.panel());
            c.stroke(rect(0.5, 0.5, wide - 0.5, h - 0.5), round, 1.0, t.line());
            if let Some(b) = &bar {
                let y = b.y(p.first as f32);
                c.fill(rect(wide - 4.5, y, wide - 1.5, y + b.len), 1.5, t.text3());
            }
            for (i, e) in p.entries.iter().enumerate().skip(p.first).take(shown) {
                let y = P_PAD + P_ROW * (i - p.first) as f32;
                if i == p.sel {
                    c.fill(rect(P_PAD, y, wide - P_PAD, y + P_ROW), 5.0, t.select());
                }
                c.text(e.label, &f.body, rect(P_PAD + 12.0, y, wide, y + P_ROW), t.text());
                if e.keys == TICK {
                    c.text("\u{E73E}", &f.pin, rect(wide - P_PAD - 24.0, y, wide, y + P_ROW), t.text2());
                    continue;
                }
                if e.keys.is_empty() {
                    continue;
                }
                let k = rect(wide - P_PAD - 24.0 - g.width(&e.keys, &f.small), y + 7.0, wide - P_PAD - 10.0, y + P_ROW - 7.0);
                c.fill(k, 5.0, t.key());
                c.text(&e.keys, &f.small, rect(k.left + 7.0, k.top, k.right, k.bottom), t.text2());
            }
            Ok(())
        })?;
        let (x, y) = self.panel_pos();
        unsafe {
            self.over.visual.SetOffsetX2((x * s).round())?;
            self.over.visual.SetOffsetY2((y * s).round())?;
        }
        self.gfx.commit()
    }

    fn panel_select(&mut self, i: usize) -> Result<()> {
        let shown = self.shown();
        match &mut self.panel {
            Some(p) if p.sel != i => {
                p.sel = i;
                p.first = p.first.min(i).max((i + 1).saturating_sub(shown));
            }
            _ => return Ok(()),
        }
        self.paint_panel()
    }

    /// Fuehrt eine Zeile der offenen Liste aus.
    fn panel_run(&mut self, i: usize) -> Result<Next> {
        let e = self.panel.as_ref().and_then(|p| p.entries.get(i)).map(|e| (e.next, e.keys == "Esc"));
        self.close_panel()?;
        match e {
            // Esc bedeutet je nach Ansicht etwas anderes, das weiss `key` schon.
            Some((_, true)) => self.key(VK_ESCAPE),
            Some((n, _)) => Ok(n),
            None => Ok(Next::Nothing),
        }
    }

    pub fn paint(&mut self) -> Result<()> {
        self.read_note()?;
        let (split, lw) = (self.split(), self.list_w());
        let (facts, body, page_w) = (self.body().0, self.body().1, self.room());
        self.shoot_note(body)?;
        let (fw, fh) = (self.w, self.h);
        let (w, h) = (self.px(fw) as u32, self.px(fh) as u32);
        let (rows, total) = self.rows();
        let bar = self.bar(total);
        let (g, f, t) = (&self.gfx, &self.fonts, self.theme);
        let query = &self.edit;

        // Suchtext mit Cursor; laeuft er rechts hinaus, wird er verschoben.
        let favs = self.favs();
        let field = rect(52.0, 0.0, favs.first().map_or(if split { self.filter_box().left - 12.0 } else { fw - 20.0 }, |f| f.1.left - 8.0), SEARCH);
        let hello = if let Some(q) = self.ask.or(self.form) { q } else if self.texts { tr("Snippets suchen …") } else if self.clips { tr("Zwischenablage durchsuchen …") } else if self.games { tr("Spiele durchsuchen …") } else if self.names { tr("Programme durchsuchen …") } else if self.acts { tr("Aktionen durchsuchen …") } else if self.files { tr("Dateien und Ordner suchen …") } else if self.auto { "Auto Dark Mode" } else if self.langs { tr("Sprache wählen …") } else if self.kills { tr("Welches Programm beenden?") } else if self.sizes { tr("Größe wählen oder eingeben, z. B. 900 x 600 …") } else if self.tints { tr("Farbe wählen oder eingeben, z. B. #3B82F6 …") } else if self.rounds { tr("Stufe wählen oder Zahl von 0 bis 30 …") } else if self.sheer { tr("Stufe wählen oder Zahl von 0 bis 100 …") } else { tr("Apps und Befehle suchen …") };
        // Unter dem Zeiger: Name des Symbols statt des Hinweistextes
        let tip = self.fav.and_then(|i| self.items.get(i)).map_or(hello, |i| &i.title);
        let (full, fav) = (self.full(), self.fav);
        let layout = g.layout(&query.text, &f.search, 30000.0, SEARCH)?;
        let at = |i: usize| {
            let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            unsafe {
                let _ = layout.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m);
            }
            x
        };
        let cx = at(query.caret);
        let room = field.right - field.left - 4.0;
        self.text_x = self.text_x.min(cx).max(cx - room).max(0.0);
        let x0 = field.left - self.text_x;
        let (a, b) = query.selection();

        let empty = self.empty;
        let on_bar = self.on_bar || self.grab.is_some();
        let (items, scroll, caret) = (&self.items, self.snap(self.scroll.get()), self.caret_on);
        let left = match self.flash {
            Some(f) => f,
            None if split => if self.clips { tr("Zwischenablage-Verlauf") } else { tr("Snippets") },
            None if self.hint.is_empty() => "Husch",
            None => &self.hint,
        };
        // Beim Tauschen startet jede der beiden Zeilen dort, wo die andere jetzt steht.
        let (from, to) = self.swapped;
        let gap = (rows.get(from).map_or(0.0, |r| r.0) - rows.get(to).map_or(0.0, |r| r.0)) * self.swap.get();
        let gap = self.snap(gap);
        let shift = |i: usize| if i == to { gap } else if i == from { -gap } else { 0.0 };
        let run = self.run_label();
        let (item, detail, note, bytes) = (self.items.get(self.sel), self.items.get(self.sel).filter(|_| split).and_then(|i| i.detail.as_deref()), &self.note, &self.bytes);
        let view = detail.and_then(|d| d.view.as_ref()).and_then(|p| self.views.iter().find(|v| *v.0 == **p));
        let pane = self.snap(self.pane.get());
        let (pick, kind) = (self.filter_box(), self.filters.get(self.filter as usize).map_or("", |l| tr(l)));
        let px = self.scale;
        let more = std::cell::Cell::new(self.more);
        let lens = if self.ask.is_some() { "\u{E9CE}" } else if self.record { "\u{E765}" } else if self.clips { "\u{F0E3}" } else if self.names || self.naming { "\u{E8EC}" } else if self.texts || self.form.is_some() { "\u{E8D2}" } else if self.acts { "\u{E945}" } else if self.games { "\u{E7FC}" } else if self.files { "\u{EC50}" } else if self.auto { "\u{E706}" } else if self.tints { "\u{EF3C}" } else if self.rounds { "\u{F16B}" } else if self.sheer { "\u{E790}" } else if self.sizes { "\u{E799}" } else if self.langs { "\u{F2B7}" } else if self.kills { "\u{E711}" } else { "\u{E721}" };
        let icons = &self.icons;
        self.front.draw(g, w, h, self.scale, |c: &Canvas| {
            if split {
                c.fill(rect(15.0, 16.0, 43.0, 44.0), 6.0, t.key());
                c.text("\u{E72B}", &f.back, rect(15.0, 16.0, 43.0, 44.0), t.text());
                c.fill(pick, 6.0, t.key());
                c.text(kind, &f.body, rect(pick.left + 12.0, pick.top, pick.right - 30.0, pick.bottom), t.text());
                c.text("\u{E70D}", &f.back, rect(pick.right - 32.0, pick.top, pick.right - 6.0, pick.bottom), t.text2());
            } else {
                c.text(lens, &f.icon_big, rect(14.0, 0.0, 48.0, SEARCH), t.text2());
            }
            c.clip(field, || {
                if a != b {
                    let mut hl = t.accent;
                    hl.a = 0.4;
                    c.fill(rect(x0 + at(a), 18.0, x0 + at(b), SEARCH - 18.0), 2.0, hl);
                }
                if query.text.is_empty() {
                    c.text(tip, &f.search, field, t.text3());
                }
                c.layout(&layout, x0, 0.0, t.text());
                if caret {
                    c.fill(rect(x0 + cx, 19.0, x0 + cx + 1.5, SEARCH - 19.0), 0.0, t.accent);
                }
            });
            for (i, r) in &favs {
                if fav == Some(*i) {
                    c.fill(*r, 6.0, t.select());
                }
                let it = &items[*i];
                if !draw_item(icons, c, &it.action, rect(r.left + 7.0, r.top + 7.0, r.left + 31.0, r.top + 31.0)) {
                    let mut b = [0u8; 4];
                    c.text(it.glyph.encode_utf8(&mut b), &f.icon, *r, t.text());
                }
            }
            if full {
                c.fill(rect(0.0, SEARCH - 1.0, fw, SEARCH), 0.0, t.line());
            }

            c.clip(rect(0.0, SEARCH, fw, fh - FOOT), || {
                for (i, (it, (y, head))) in items.iter().zip(&rows).enumerate() {
                    let y = SEARCH + y - scroll;
                    if y > fh - FOOT + HEAD || y + ROW < SEARCH {
                        continue;
                    }
                    if *head {
                        c.text(it.section, &f.head, rect(20.0, y - HEAD, lw - 12.0, y), t.text2());
                    }
                    let y = y + shift(i);
                    if split {
                        let tile = rect(20.0, y + 7.0, 46.0, y + 33.0);
                        if let Some(rgb) = it.detail.as_ref().and_then(|d| d.color) {
                            c.fill(tile, 6.0, crate::theme::rgba(rgb, 1.0));
                            c.stroke(tile, 6.0, 1.0, t.text3());
                        } else if !draw_item(icons, c, &it.action, rect(21.0, y + 8.0, 45.0, y + 32.0)) {
                            c.fill(tile, 6.0, t.key());
                            let mut b = [0u8; 4];
                            c.text(it.glyph.encode_utf8(&mut b), &f.small_icon, tile, t.text());
                        }
                        let end = if it.pinned { lw - 34.0 } else { lw - 16.0 };
                        c.text(&it.title, &f.body, rect(56.0, y, end, y + ROW), t.text());
                        if it.pinned {
                            c.text("\u{E718}", &f.pin, rect(lw - 30.0, y, lw, y + ROW), t.text3());
                        }
                        continue;
                    }
                    if !draw_item(icons, c, &it.action, rect(20.0, y + 8.0, 44.0, y + 32.0)) {
                        let mut b = [0u8; 4];
                        // Farben zeigen sich selbst.
                        let ink = if let Action::Accent(Some(own)) = it.action { crate::theme::accent(t.dark, own) } else { t.text() };
                        c.text(it.glyph.encode_utf8(&mut b), &f.icon, rect(18.0, y, 46.0, y + ROW), ink);
                    }
                    let kw = g.width(it.kind, &f.small);
                    let room = fw - 50.0 - kw - 56.0;
                    let title = shorten(g, &it.title, &f.body, room);
                    c.text(&title, &f.body, rect(56.0, y, 56.0 + room, y + ROW), t.text());
                    if !it.sub.is_empty() {
                        let x = 56.0 + g.width(&title, &f.body) + 12.0;
                        let left = 56.0 + room - x;
                        if left > 60.0 {
                            c.text(&shorten(g, &it.sub, &f.small, left), &f.small, rect(x, y, x + left, y + ROW), t.text2());
                        }
                    }
                    c.text(it.kind, &f.small, rect(fw - 22.0 - kw, y, fw, y + ROW), t.text2());
                    if it.pinned {
                        c.text("\u{E718}", &f.pin, rect(fw - 46.0 - kw, y, fw - 28.0 - kw, y + ROW), t.text3());
                    }
                }
                if items.is_empty() {
                    c.text(empty, &f.body, rect(20.0, SEARCH, lw - 12.0, SEARCH + 56.0), t.text2());
                }
                if let Some(b) = &bar {
                    let y = b.y(scroll);
                    let (wide, ink) = if on_bar { (7.0, t.text2()) } else { (3.0, t.text3()) };
                    c.fill(rect(lw - 2.0 - wide, y, lw - 2.0, y + b.len), wide / 2.0, ink);
                }
            });

            if split {
                c.fill(rect(lw, SEARCH, lw + 1.0, fh - FOOT), 0.0, t.line());
                let (x, room, top) = (lw + GAP, page_w, SEARCH + GAP);
                let end = x + room;
                let area = rect(x, top, end, top + body);
                if let Some(d) = detail {
                    let glyph = |g: char| {
                        let mut b = [0u8; 4];
                        c.text(g.encode_utf8(&mut b), &f.huge, area, t.text3());
                    };
                    match (d.color, view, note) {
                        (Some(rgb), ..) => {
                            c.fill(area, 8.0, crate::theme::rgba(rgb, 1.0));
                            c.stroke(area, 8.0, 1.0, t.line());
                        }
                        (_, Some((_, Some(b), w, h)), _) => {
                            let (w, h) = (*w as f32 / px, *h as f32 / px);
                            // Ist das Fenster inzwischen kleiner, passt das geholte Bild sonst nicht.
                            let k = (room / w).min(body / h).min(1.0);
                            let (w, h) = (w * k, h * k);
                            let snap = |v: f32| (v * px).round() / px;
                            let (x, y) = (snap(x + (room - w) / 2.0), snap(top + (body - h) / 2.0));
                            c.image(b, rect(x, y, x + w, y + h), 6.0);
                        }
                        // Das Bild gibt es nicht mehr, oder es laesst sich nicht lesen.
                        (_, Some(_), _) => glyph(item.map_or('\u{E8B9}', |i| i.glyph)),
                        (_, _, Some(n)) if d.text.is_empty() || n.chars == 0 => glyph(item.map_or('\u{E8A5}', |i| i.glyph)),
                        (_, _, Some(n)) => {
                            if let Some((_, b)) = &n.shot {
                                let size = unsafe { b.GetPixelSize() };
                                // Genau auf ganze Bildpunkte, sonst wird die Schrift unscharf.
                                let (x, top) = ((x * px).round() / px, (top * px).round() / px);
                                c.image(b, rect(x, top, x + size.width as f32 / px, top + size.height as f32 / px), 0.0);
                            }
                            if let Some(b) = Bar::new(top, body, body, n.high) {
                                let y = b.y(pane);
                                c.fill(rect(end + 8.0, y, end + 11.0, y + b.len), 1.5, t.text3());
                            }
                        }
                        _ => {}
                    }
                    let mut y = fh - FOOT - 4.0 - FACT * facts as f32;
                    c.fill(rect(lw, y - 34.0, fw, y - 33.0), 0.0, t.line());
                    c.text(tr("Informationen"), &f.head, rect(x, y - 28.0, end, y), t.text2());
                    for (i, (label, fact)) in d.facts.iter().take(facts).enumerate() {
                        if i > 0 {
                            c.fill(rect(x, y, end, y + 1.0), 0.0, t.line());
                        }
                        let value = match fact {
                            Fact::Is(s) => s.clone(),
                            Fact::Chars => note.as_ref().map_or(String::new(), |n| n.chars.to_string()),
                            Fact::Words => note.as_ref().map_or(String::new(), |n| n.words.to_string()),
                            Fact::Size(p) => match bytes.get(p) {
                                Some(Ok(Some(n))) => size_text(*n),
                                Some(Ok(None)) => tr("Datei nicht gefunden").into(),
                                _ => "…".into(),
                            },
                        };
                        c.text(label, &f.small, rect(x, y, end, y + FACT), t.text2());
                        let space = room - g.width(label, &f.small) - 20.0;
                        let value = shorten(g, &value, &f.small, space);
                        c.text(&value, &f.small, rect(end - g.width(&value, &f.small) - 1.0, y, end + 2.0, y + FACT), t.text());
                        y += FACT;
                    }
                } else if let Some(i) = item {
                    // Zeilen zum Verwalten haben keinen Inhalt, nur eine Erklaerung.
                    let mid = top + body / 2.0;
                    let mut b = [0u8; 4];
                    c.text(i.glyph.encode_utf8(&mut b), &f.huge, rect(x, mid - 70.0, end, mid - 10.0), t.text3());
                    for (s, font, y, ink) in [(&i.title, &f.body, mid, t.text()), (&i.sub, &f.small, mid + 24.0, t.text2())] {
                        let s = shorten(g, s, font, room);
                        let left = x + (room - g.width(&s, font)) / 2.0;
                        c.text(&s, font, rect(left, y, end + 2.0, y + 24.0), ink);
                    }
                }
            }

            let fy = fh - FOOT;
            c.fill(rect(0.0, fy, fw, fy + 1.0), 0.0, t.line());
            let mut x = fw - 14.0;
            let keys: &[(&str, &str)] = &[(tr("Aktionen"), tr("Strg+K")), (run, "↵")];
            for &(label, key) in keys {
                if label == run && items.is_empty() {
                    continue;
                }
                let kw = g.width(key, &f.small) + 14.0;
                let k = rect(x - kw, fy + 10.0, x, fh - 9.0);
                c.fill(k, 5.0, t.key());
                c.text(key, &f.small, rect(k.left + 7.0, k.top, k.right, k.bottom), t.text2());
                let lw = g.width(label, &f.small);
                c.text(label, &f.small, rect(k.left - 7.0 - lw, fy, k.left, fh), t.text2());
                x = k.left - 7.0 - lw - 18.0;
                if key == tr("Strg+K") {
                    more.set(rect(x + 10.0, fy, fw, fh));
                }
            }
            let mut at = 18.0;
            if split {
                c.text(lens, &f.small_icon, rect(14.0, fy, 38.0, fh), t.text2());
                at = 44.0;
            }
            c.text(left, &f.small, rect(at, fy, x, fh), t.text2());
            Ok(())
        })?;
        self.more = more.get();
        self.gfx.commit()
    }

    pub fn show(&mut self) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_HIDE);
            self.close_panel()?;
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            self.mouse = (p.x, p.y);
            let mon = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let scale = dx as f32 / 96.0;
            let other = scale != self.scale;
            if other {
                self.scale = scale;
                self.stock(scale);
                self.views.clear();
            }
            let mut power = SYSTEM_POWER_STATUS::default();
            let saver = GetSystemPowerStatus(&mut power).is_ok() && power.SystemStatusFlag == 1;
            if std::mem::replace(&mut self.saver, saver) != saver && self.shape.is_some() {
                self.set_theme(self.theme)?;
            }
            let fit = self.fitting(mi.rcWork);
            if other || fit != (self.w, self.h) {
                (self.w, self.h) = fit;
                self.paint_static()?;
                // Der Rest der Liste und die Auswahl richten sich nach der neuen Hoehe.
                self.select(self.sel, false)?;
            }
            self.caret_on = true;
            self.place_mark(false)?;
            self.paint()?;
            if self.theme.animations {
                let a = self.gfx.ease(0.0, 1.0, OPEN_S)?;
                self.front.animate_opacity(&a)?;
                self.root.SetOffsetY(&self.gfx.ease(-10.0 * scale, 0.0, OPEN_S)?)?;
            } else {
                self.front.opacity(1.0)?;
                self.root.SetOffsetY2(0.0)?;
            }
            if let Some(s) = &mut self.shape {
                s.fade(1.0, if self.theme.animations { OPEN_S } else { 0.0 })?;
            }
            self.gfx.commit()?;
            self.browse = false;
            self.fav = None;
            self.height = Anim::new(if self.full() { self.h } else { SEARCH });
            self.shown_h = self.height.get();
            // Die Oberkante liegt in beiden Modi gleich, aufgeklappt wird nach unten.
            let (x, y) = self.place(mi.rcWork);
            SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, self.px(self.w), self.px(self.shown_h), SWP_NOACTIVATE)?;
            self.visible = true;
            self.fit_shape()?;
            crate::window::show_own(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            let blink = GetCaretBlinkTime();
            if blink != u32::MAX && blink != 0 {
                SetTimer(Some(self.hwnd), T_BLINK, blink, None);
            }
        }
        Ok(())
    }

    /// Blendet aus. `now` ueberspringt die Animation.
    pub fn hide(&mut self, now: bool) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        self.visible = false;
        self.let_go();
        self.on_bar = false;
        self.close_panel()?;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_BLINK);
            if now || !self.theme.animations {
                self.vanish();
            } else {
                if let Some(s) = &mut self.shape {
                    s.fade(0.0, CLOSE_S)?;
                }
                self.front.animate_opacity(&self.gfx.ease(1.0, 0.0, CLOSE_S)?)?;
                self.gfx.commit()?;
                SetTimer(Some(self.hwnd), T_HIDE, (CLOSE_S * 1000.0) as u32, None);
            }
        }
        Ok(())
    }

    pub fn timer(&mut self, id: usize) -> Result<()> {
        if id == T_BLINK && self.visible {
            self.caret_on = !self.caret_on;
            return self.paint();
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
            if id == T_HIDE && !self.visible {
                self.vanish();
            }
        }
        Ok(())
    }

    fn vanish(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        if let Some(s) = &self.shape {
            s.hide();
        }
    }

    /// Nach jeder Eingabe soll der Cursor sofort sichtbar sein.
    fn touched(&mut self) {
        self.caret_on = true;
        unsafe {
            let blink = GetCaretBlinkTime();
            if blink != u32::MAX && blink != 0 {
                SetTimer(Some(self.hwnd), T_BLINK, blink, None);
            }
        }
    }

    pub fn char(&mut self, c: u16) -> Next {
        if c < 32 || c == 127 || self.record {
            return Next::Nothing;
        }
        let _ = self.close_panel();
        self.edit.insert(&[c]);
        self.flash = None;
        self.touched();
        Next::Search
    }

    pub fn key(&mut self, vk: VIRTUAL_KEY) -> Result<Next> {
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        // AltGr meldet Windows als Strg+Alt; das sind normale Zeichen.
        let cmd = ctrl && !down(VK_MENU);
        let n = self.items.len();
        if self.record {
            let hk = crate::settings::pressed_keys(vk);
            if crate::config::valid_hotkey(hk) {
                return Ok(Next::Keys(hk));
            }
        }
        if let Some((sel, len)) = self.panel.as_ref().map(|p| (p.sel, p.entries.len())) {
            match vk {
                VK_CONTROL | VK_SHIFT | VK_MENU => return Ok(Next::Nothing),
                VK_ESCAPE => return self.close_panel().map(|_| Next::Nothing),
                VK_K if cmd => return self.close_panel().map(|_| Next::Nothing),
                VK_RETURN if !ctrl => return self.panel_run(sel),
                VK_UP | VK_TAB if !ctrl && (vk == VK_UP || shift) => {
                    return self.panel_select((sel + len - 1) % len).map(|_| Next::Nothing);
                }
                VK_DOWN | VK_TAB if !ctrl => return self.panel_select((sel + 1) % len).map(|_| Next::Nothing),
                // Jedes andere Kuerzel wirkt wie sonst auch.
                _ => self.close_panel()?,
            }
        } else if vk == VK_K && cmd {
            self.flash = None;
            self.open_panel(None)?;
            self.paint()?;
            return Ok(Next::Nothing);
        }
        self.flash = None;
        self.touched();
        if !self.full() {
            match vk {
                // Erst zeigen, dann auswaehlen: nie etwas Unsichtbares starten.
                VK_RETURN | VK_DOWN | VK_UP | VK_TAB | VK_NEXT | VK_PRIOR => {
                    self.browse = true;
                    self.fav = None;
                    self.fit_height()?;
                    self.select(0, false)?;
                    return Ok(Next::Nothing);
                }
                VK_P | VK_G | VK_N if cmd => return Ok(Next::Nothing),
                _ => {}
            }
        }
        match vk {
            VK_DELETE if self.auto && self.edit.text.is_empty() => return Ok(Next::Clear),
            VK_ESCAPE if self.form.is_some() => return Ok(Next::Leave),
            VK_RETURN if shift && !ctrl && self.edit.lines => {
                self.edit.insert(&[crate::snippets::BREAK as u16]);
                return Ok(Next::Search);
            }
            VK_T if cmd && self.split() => return Ok(Next::Filters),
            VK_UP | VK_DOWN if cmd && self.split() => {
                let by = if vk == VK_UP { -60.0 } else { 60.0 };
                self.scroll_note(by, self.secs(MOVE_S))?;
                return Ok(Next::Nothing);
            }
            VK_E if cmd => return Ok(Next::Edit),
            VK_D if cmd => return Ok(Next::Remove),
            VK_ESCAPE | VK_BACK if self.sub() && self.edit.text.is_empty() => return Ok(Next::Leave),
            VK_RETURN if cmd && shift => return Ok(Next::Admin),
            VK_RETURN if ctrl && self.clips => return Ok(Next::CopyClip),
            VK_RETURN if ctrl && self.files => return Ok(Next::Reveal),
            VK_C if cmd && shift && self.files => return Ok(Next::CopyPath),
            VK_ESCAPE => return Ok(if self.edit.text.is_empty() { Next::Hide } else {
                self.edit.set("");
                Next::Search
            }),
            VK_RETURN => return Ok(Next::Run),
            VK_UP | VK_DOWN if cmd && self.sortable() => return Ok(Next::Shift(vk == VK_UP)),
            VK_DOWN | VK_TAB if n > 0 && !(vk == VK_TAB && shift) => self.select((self.sel + 1) % n, true)?,
            VK_UP | VK_TAB if n > 0 => self.select((self.sel + n - 1) % n, true)?,
            VK_NEXT if n > 0 => self.select((self.sel + 7).min(n - 1), true)?,
            VK_PRIOR if n > 0 => self.select(self.sel.saturating_sub(7), true)?,
            VK_LEFT => self.edit.arrow(true, ctrl, shift),
            VK_RIGHT => self.edit.arrow(false, ctrl, shift),
            VK_HOME => self.edit.go(0, shift),
            VK_END => self.edit.go(usize::MAX, shift),
            VK_BACK | VK_DELETE => {
                self.edit.delete(vk == VK_BACK, ctrl);
                return Ok(Next::Search);
            }
            VK_A if cmd => self.edit.select_all(),
            VK_C if cmd => self.edit.copy(self.hwnd),
            VK_X if cmd => {
                self.edit.copy(self.hwnd);
                self.edit.delete(true, false);
                return Ok(Next::Search);
            }
            VK_P if cmd => return Ok(Next::Pin),
            VK_G if cmd => return Ok(Next::Game),
            VK_N if cmd => return Ok(Next::Name),
            VK_V if cmd => {
                self.edit.paste(self.hwnd);
                return Ok(Next::Search);
            }
            _ => return Ok(Next::Nothing),
        }
        self.paint()?;
        Ok(Next::Nothing)
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        if !(SEARCH..self.h - FOOT).contains(&y) || x >= self.list_w() {
            return None;
        }
        let y = y - SEARCH + self.scroll.get();
        self.rows().0.iter().position(|(r, _)| (*r..*r + ROW).contains(&y))
    }

    fn fav_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let inside = |r: &D2D_RECT_F| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y);
        self.favs().iter().find(|f| inside(&f.1)).map(|f| f.0)
    }

    pub fn mouse_leave(&mut self) -> Result<()> {
        let bar = std::mem::take(&mut self.on_bar);
        if self.fav.take().is_some() || bar { self.paint() } else { Ok(()) }
    }

    pub fn mouse_move(&mut self, x: i32, y: i32) -> Result<()> {
        if self.grab.is_some() {
            return self.pull(y);
        }
        if self.drag.is_some() {
            return self.drag_to(x, y);
        }
        // Nur echte Bewegungen zaehlen, sonst wuerde ein ruhender Zeiger beim Oeffnen auswaehlen.
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        if (p.x, p.y) == self.mouse {
            return Ok(());
        }
        self.mouse = (p.x, p.y);
        if self.panel.is_some() {
            return self.panel_at(x, y).map_or(Ok(()), |i| self.panel_select(i));
        }
        let (fav, on_bar) = (self.fav_at(x, y), self.bar_at(x, y).is_some());
        if fav != self.fav || on_bar != self.on_bar {
            self.fav = fav;
            self.on_bar = on_bar;
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut t);
            }
            return self.paint();
        }
        if on_bar {
            return Ok(());
        }
        match self.hit(x, y) {
            Some(i) if i != self.sel => {
                self.sel = i;
                self.flash = None;
                self.place_mark(true)?;
                self.paint()
            }
            _ => Ok(()),
        }
    }

    /// Klick ins Suchfeld: setzt den Textcursor, ein Doppelklick markiert alles.
    pub fn press(&mut self, x: i32, y: i32, double: bool) -> Result<()> {
        if let Some(edge) = self.edge_at(x, y) {
            self.drag = Some(Drag { edge, from: self.pointer(x, y), size: (self.w, self.h), still: double });
            unsafe {
                SetCapture(self.hwnd);
            }
            // Ein Doppelklick auf den Rand stellt die uebliche Groesse wieder her.
            return if double { self.set_size(SIZE) } else { Ok(()) };
        }
        if let Some(b) = self.bar_at(x, y) {
            self.grab = Some(b.grab(self.scroll.get(), y as f32 / self.scale));
            unsafe {
                SetCapture(self.hwnd);
            }
            return self.pull(y);
        }
        if self.panel.is_some() || y as f32 / self.scale >= SEARCH || self.fav_at(x, y).is_some() || self.edit.text.is_empty() || (self.split() && !(48.0..self.filter_box().left).contains(&(x as f32 / self.scale))) {
            return Ok(());
        }
        if double {
            self.edit.select_all();
        } else {
            let l = self.gfx.layout(&self.edit.text, &self.fonts.search, 30000.0, SEARCH)?;
            let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
            let at = x as f32 / self.scale - 52.0 + self.text_x;
            unsafe { l.HitTestPoint(at, SEARCH / 2.0, &mut trail, &mut inside, &mut m)? };
            self.edit.go((m.textPosition + if trail.as_bool() { m.length } else { 0 }) as usize, false);
        }
        self.touched();
        self.paint()
    }

    pub fn click(&mut self, x: i32, y: i32) -> Result<Next> {
        // Loslassen nach dem Ziehen startet nichts, egal wo die Maus dann steht.
        if self.let_go() {
            self.on_bar = self.bar_at(x, y).is_some();
            return self.paint().map(|_| Next::Nothing);
        }
        if self.panel.is_some() {
            return match self.panel_at(x, y) {
                Some(i) => self.panel_run(i),
                None => self.close_panel().map(|_| Next::Nothing),
            };
        }
        let (dx, dy) = (x as f32 / self.scale, y as f32 / self.scale);
        if self.split() && dy < SEARCH {
            let b = self.filter_box();
            if dx < 48.0 {
                return Ok(Next::Leave);
            }
            return Ok(if (b.left..b.right).contains(&dx) && (b.top..b.bottom).contains(&dy) { Next::Filters } else { Next::Nothing });
        }
        if self.full() && dx >= self.more.left && dy >= self.more.top {
            return self.open_panel(None).map(|_| Next::Nothing);
        }
        let Some(i) = self.fav_at(x, y).or_else(|| self.hit(x, y)) else { return Ok(Next::Nothing) };
        self.sel = i;
        self.place_mark(false)?;
        Ok(Next::Run)
    }

    /// Rechtsklick auf einen Eintrag: waehlt ihn aus und zeigt dort dieselbe Liste wie Strg+K.
    pub fn context(&mut self, x: i32, y: i32) -> Result<()> {
        if self.grab.is_some() || self.drag.is_some() || self.panel_at(x, y).is_some() {
            return Ok(());
        }
        self.close_panel()?;
        let Some(i) = self.fav_at(x, y).or_else(|| self.hit(x, y)) else { return Ok(()) };
        self.flash = None;
        self.touched();
        if !self.full() {
            // Angepinntes im Kompakt-Modus: erst aufklappen, dann hat die Liste Platz.
            self.browse = true;
            self.fav = None;
            self.fit_height()?;
            self.select(i, false)?;
        } else {
            self.sel = i;
            self.place_mark(false)?;
            self.paint()?;
        }
        self.open_panel(Some((x as f32 / self.scale, y as f32 / self.scale)))
    }

    pub fn wheel(&mut self, delta: i16) -> Result<()> {
        let shown = self.shown();
        if let Some(p) = &mut self.panel {
            let max = p.entries.len().saturating_sub(shown);
            let to = if delta > 0 { p.first.saturating_sub(1) } else { (p.first + 1).min(max) };
            if to == p.first {
                return Ok(());
            }
            // Die Auswahl bleibt unter dem Zeiger.
            p.sel = (p.sel + to - p.first).min(p.entries.len() - 1);
            p.first = to;
            return self.paint_panel();
        }
        if self.items.is_empty() || !self.full() || self.grab.is_some() {
            return Ok(());
        }
        let mut lines = 3u32;
        unsafe {
            let p = Some(&mut lines as *mut _ as _);
            let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, p, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
        // Weite pro Raste wie in Windows eingestellt; "ganze Seite" ist auf die Liste begrenzt.
        let notch = (lines as f32 * ROW * 0.8).min(self.list_h() - ROW);
        // Touchpads liefern viele kleine Schritte, die sollen direkt am Finger bleiben.
        let secs = self.secs(if delta.unsigned_abs() >= 120 { SCROLL_S } else { 0.06 });
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        let (x, y) = (p.x as f32 / self.scale, p.y as f32 / self.scale - SEARCH);
        // Rechts scrollt das Rad die Vorschau.
        if self.split() && (self.list_w()..self.w).contains(&x) {
            return self.scroll_note(-(delta as f32) / 120.0 * notch, secs).map(|_| ());
        }
        self.scroll_to(self.scroll.target() - delta as f32 / 120.0 * notch, secs);

        // Ausgewaehlt ist, was am Ende unter dem Zeiger liegt, sonst der naechste sichtbare Eintrag.
        let (rows, to) = (self.rows().0, self.scroll.target());
        let under = ((0.0..self.list_w()).contains(&x) && (0.0..self.list_h()).contains(&y))
            .then(|| rows.iter().position(|(r, _)| (*r..*r + ROW).contains(&(y + to))))
            .flatten();
        if let Some(i) = under {
            self.sel = i;
        } else {
            self.keep_seen();
        }
        // Gleiche Dauer wie die Liste, damit der Balken ruhig unter dem Zeiger bleibt.
        let y = rows[self.sel].0;
        self.mark_y.restart(self.mark_y.get(), y, secs);
        self.sync_mark()?;
        self.paint()
    }
}

/// Zeichnet das Symbol, falls es schon geladen ist.
/// Kuerzt in der Mitte, damit bei Pfaden Anfang und Ende lesbar bleiben.
fn shorten<'a>(g: &Gfx, s: &'a str, f: &IDWriteTextFormat, room: f32) -> std::borrow::Cow<'a, str> {
    let wide = g.width(s, f);
    if wide <= room {
        return s.into();
    }
    let all: Vec<char> = s.chars().collect();
    let mut keep = (all.len() as f32 * room / wide) as usize;
    loop {
        let (a, b) = (keep / 3, keep - keep / 3);
        let t: String = all[..a].iter().chain(&['…']).chain(&all[all.len() - b..]).collect();
        if keep <= 4 || g.width(&t, f) <= room {
            return t.into();
        }
        keep -= 1 + keep / 20;
    }
}

/// Dateigroesse zum Lesen
pub fn size_text(n: u64) -> String {
    let short = |v: f64, unit| {
        let s = if v < 10.0 { format!("{v:.1}") } else { format!("{v:.0}") };
        format!("{} {unit}", if crate::lang::en() { s } else { s.replace('.', ",") })
    };
    match n as f64 {
        v if v < 1024.0 => format!("{n} Byte"),
        v if v < 1024.0 * 1024.0 => short(v / 1024.0, "KB"),
        v if v < 1024.0 * 1024.0 * 1024.0 => short(v / 1048576.0, "MB"),
        v => short(v / 1073741824.0, "GB"),
    }
}

/// Symbole aus dem Vorrat, fertig zum Zeichnen
pub fn ready(s: stock::Stock, size: u32) -> HashMap<Rc<str>, Icon> {
    s.icons.into_iter().map(|(id, data)| (id.into(), Icon::Raw(Pixels { size, data }))).collect()
}

fn draw_item(icons: &RefCell<HashMap<Rc<str>, Icon>>, c: &Canvas, a: &Action, r: D2D_RECT_F) -> bool {
    let (Action::App(id) | Action::File(_, id) | Action::Clip(_, id, _) | Action::Act(_, id) | Action::Kill(_, id)) = a else { return false };
    draw_icon(icons, c, id, r)
}

/// Zeichnet ein geladenes Symbol. `false` = es ist noch keins da.
pub fn draw_icon(icons: &RefCell<HashMap<Rc<str>, Icon>>, c: &Canvas, id: &str, r: D2D_RECT_F) -> bool {
    let mut map = icons.borrow_mut();
    let Some(e) = map.get_mut(id) else { return false };
    if let Icon::Raw(p) = e {
        let prop = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let size = D2D_SIZE_U { width: p.size, height: p.size };
        let b = unsafe {
            let dc: &ID2D1RenderTarget = c.dc;
            dc.CreateBitmap(size, Some(p.data.as_ptr() as _), p.size * 4, &prop)
        };
        *e = b.map_or(Icon::Missing, Icon::Ready);
    }
    let Icon::Ready(b) = e else { return false };
    unsafe {
        let dc: &ID2D1RenderTarget = c.dc;
        dc.DrawBitmap(&*b, Some(&r), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
    }
    true
}
