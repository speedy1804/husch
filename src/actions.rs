//! Aktionen fuer installierte Programme, etwa "Neues Word-Dokument".
//! Husch startet dafuer das Programm mit einem Auftrag, mehr steckt nicht dahinter.
use crate::{apps::App, commands::Command, lang::{english, tr}, search};
use std::rc::Rc;

/// Zusammen abschaltbar
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    Office,
    Browser,
    Code,
    Outlook,
    Terminal,
    /// Hat mit Abstand die meisten Aktionen, deshalb zuletzt
    ShareX,
}

/// Gruppe, Name in der Einstellungsdatei, Ueberschrift, was es gibt
pub const GROUPS: [(Group, &str, &str, &str); 6] = [
    (Group::Office, "office", "Word, Excel und PowerPoint", "Neues Dokument, neue Tabelle, neue Präsentation"),
    (Group::Browser, "browser", "Browser", "Neues Fenster und neues privates Fenster"),
    (Group::Code, "vscode", "VS Code", "Neues Fenster, Ordner und Dateien öffnen"),
    (Group::Outlook, "outlook", "Outlook", "Neue E-Mail, neuer Termin"),
    (Group::Terminal, "terminal", "Terminal", "Neues Fenster, Ordner im Terminal öffnen"),
    (Group::ShareX, "sharex", "ShareX", "Aufnahmen, Texterkennung, Werkzeuge und Uploads"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Prog {
    Word,
    Excel,
    PowerPoint,
    Chromium,
    Edge,
    Mozilla,
    Code,
    ShareX,
    OutlookOld,
    OutlookNew,
    Terminal,
}

fn prog(id: &str, name: &str) -> Option<Prog> {
    let up = id.to_uppercase();
    // Eigene Eintraege fuer private Fenster und Web-Apps sind keine Browser.
    if up.contains("PRIVATEBROWSING") || up.contains("_CRX_") {
        return None;
    }
    let is = |all: &[&str]| all.contains(&name);
    Some(match () {
        _ if up.contains("WINWORD.EXE") => Prog::Word,
        _ if up.contains("EXCEL.EXE") => Prog::Excel,
        _ if up.contains("POWERPNT.EXE") => Prog::PowerPoint,
        _ if up.contains("OUTLOOK.EXE") => Prog::OutlookOld,
        _ if up.starts_with("MICROSOFT.OUTLOOKFORWINDOWS_") => Prog::OutlookNew,
        _ if up.starts_with("MICROSOFT.WINDOWSTERMINAL_") => Prog::Terminal,
        _ if up == "MICROSOFT.VISUALSTUDIOCODE" => Prog::Code,
        _ if up.ends_with("SHAREX.EXE") || is(&["ShareX"]) => Prog::ShareX,
        _ if up == "MSEDGE" => Prog::Edge,
        _ if is(&["Google Chrome", "Brave", "Helium", "Vivaldi", "Chromium"]) => Prog::Chromium,
        _ if is(&["Firefox", "Firefox Developer Edition", "Zen", "Zen Browser", "LibreWolf", "Waterfox", "Floorp"]) => Prog::Mozilla,
        _ => return None,
    })
}

/// Was die Aktion ausser dem Programm noch braucht
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Needs {
    Nothing,
    Folder,
    /// Ordner, im Suchfenster gehen auch Dateien
    Path,
}

pub struct Spec {
    id: &'static str,
    prog: Prog,
    pub group: Group,
    /// Eigene Ueberschrift auf der Seite mit allen Aktionen, sonst leer
    section: &'static str,
    /// `{}` steht fuer den Namen des Programms.
    title: &'static str,
    /// Kurz fuer die Liste der Aktionen (Strg+K)
    pub label: &'static str,
    words: &'static str,
    pub glyph: char,
    /// Startangaben, `{}` steht fuer den Pfad.
    args: &'static str,
    pub needs: Needs,
}

const WINDOW: &str = "neues neue new window öffnen";
const PRIVATE: &str = "neues inkognito incognito inprivate private window";

#[allow(clippy::too_many_arguments)]
const fn spec(id: &'static str, prog: Prog, group: Group, title: &'static str, label: &'static str, words: &'static str, glyph: char, args: &'static str) -> Spec {
    Spec { id, prog, group, section: "", title, label, words, glyph, args, needs: Needs::Nothing }
}

/// Der Titel ist hier immer "ShareX: " und die Kurzform.
const fn sharex(id: &'static str, section: &'static str, label: &'static str, words: &'static str, glyph: char, args: &'static str) -> Spec {
    Spec { section, ..spec(id, Prog::ShareX, Group::ShareX, "", label, words, glyph, args) }
}

const ALL: &[Spec] = &[
    spec("word-new", Prog::Word, Group::Office, "Neues Word-Dokument", "Neues Dokument", "new document erstellen leer datei text", '\u{E8A5}', "/w"),
    // Die leere Vorlage dazu legt `apps::act` bereit.
    spec("excel-new", Prog::Excel, Group::Office, "Neue Excel-Tabelle", "Neue Tabelle", "new spreadsheet workbook erstellen leer datei arbeitsmappe mappe", '\u{E80A}', "/t {}"),
    spec("powerpoint-new", Prog::PowerPoint, Group::Office, "Neue PowerPoint-Präsentation", "Neue Präsentation", "new presentation erstellen leer datei folien", '\u{E8A1}', "/B"),
    spec("chromium-window", Prog::Chromium, Group::Browser, "{}: Neues Fenster", "Neues Fenster", WINDOW, '\u{E78B}', "--new-window"),
    spec("chromium-private", Prog::Chromium, Group::Browser, "{}: Neues privates Fenster", "Neues privates Fenster", PRIVATE, '\u{E727}', "--incognito"),
    spec("edge-window", Prog::Edge, Group::Browser, "{}: Neues Fenster", "Neues Fenster", WINDOW, '\u{E78B}', "--new-window"),
    spec("edge-private", Prog::Edge, Group::Browser, "{}: Neues privates Fenster", "Neues privates Fenster", PRIVATE, '\u{E727}', "--inprivate"),
    spec("mozilla-window", Prog::Mozilla, Group::Browser, "{}: Neues Fenster", "Neues Fenster", WINDOW, '\u{E78B}', "-new-window about:home"),
    spec("mozilla-private", Prog::Mozilla, Group::Browser, "{}: Neues privates Fenster", "Neues privates Fenster", PRIVATE, '\u{E727}', "-private-window"),
    spec("vscode-window", Prog::Code, Group::Code, "VS Code: Neues Fenster", "Neues Fenster", WINDOW, '\u{E78B}', "--new-window"),
    Spec { needs: Needs::Path, ..spec("vscode-open", Prog::Code, Group::Code, "VS Code: Ordner öffnen", "In VS Code öffnen", "open folder projekt", '\u{E838}', "{}") },
    spec("outlook-mail", Prog::OutlookOld, Group::Outlook, "{}: Neue E-Mail", "Neue E-Mail", "new mail email schreiben", '\u{E715}', "/c ipm.note"),
    spec("outlook-date", Prog::OutlookOld, Group::Outlook, "{}: Neuer Termin", "Neuer Termin", "new appointment event kalender", '\u{E787}', "/c ipm.appointment"),
    spec("olk-mail", Prog::OutlookNew, Group::Outlook, "{}: Neue E-Mail", "Neue E-Mail", "new mail email schreiben", '\u{E715}', "mailto:"),
    spec("terminal-window", Prog::Terminal, Group::Terminal, "{}: Neues Fenster", "Neues Fenster", WINDOW, '\u{E78B}', "-w new"),
    Spec { needs: Needs::Folder, ..spec("terminal-open", Prog::Terminal, Group::Terminal, "{}: Ordner öffnen", "Im Terminal öffnen", "open folder hier", '\u{E838}', "-w new new-tab -d {}") },
    // Die Namen der Auftraege sind die von ShareX (HotkeyType). Es fehlt, was dort erst eingerichtet sein muss, und
    // ClipboardUpload: das wuerde die Zwischenablage ohne Nachfrage ins Internet stellen.
    // Aufnehmen
    sharex("sharex-region", "ShareX: Aufnehmen", "Bereich aufnehmen", "screenshot bildschirmfoto", '\u{E7A8}', "-RectangleRegion"),
    sharex("sharex-window", "ShareX: Aufnehmen", "Aktives Fenster aufnehmen", "screenshot bildschirmfoto", '\u{E78B}', "-ActiveWindow"),
    sharex("sharex-screen", "ShareX: Aufnehmen", "Ganzen Bildschirm aufnehmen", "screenshot fullscreen bildschirmfoto", '\u{E7F4}', "-PrintScreen"),
    sharex("sharex-monitor", "ShareX: Aufnehmen", "Aktiven Monitor aufnehmen", "screenshot bildschirmfoto", '\u{E7F4}', "-ActiveMonitor"),
    sharex("sharex-clear", "ShareX: Aufnehmen", "Bereich aufnehmen (durchsichtig)", "screenshot bildschirmfoto", '\u{E7A8}', "-RectangleTransparent"),
    sharex("sharex-last", "ShareX: Aufnehmen", "Letzten Bereich aufnehmen", "screenshot bildschirmfoto nochmal", '\u{E81C}', "-LastRegion"),
    sharex("sharex-scroll", "ShareX: Aufnehmen", "Scrollende Aufnahme", "screenshot lange webseite ganze seite", '\u{E8CB}', "-ScrollingCapture"),
    sharex("sharex-auto", "ShareX: Aufnehmen", "Automatische Aufnahme", "screenshot serie intervall", '\u{E916}', "-AutoCapture"),
    sharex("sharex-auto-start", "ShareX: Aufnehmen", "Automatische Aufnahme mit letztem Bereich starten", "screenshot serie intervall", '\u{E768}', "-StartAutoCapture"),
    sharex("sharex-auto-stop", "ShareX: Aufnehmen", "Automatische Aufnahme stoppen", "beenden", '\u{E71A}', "-StopAutoCapture"),
    // Video und GIF
    sharex("sharex-video", "ShareX: Video und GIF", "Video aufnehmen", "bildschirmaufnahme screen recording", '\u{E714}', "-ScreenRecorder"),
    sharex("sharex-video-window", "ShareX: Video und GIF", "Video vom aktiven Fenster aufnehmen", "bildschirmaufnahme screen recording", '\u{E714}', "-ScreenRecorderActiveWindow"),
    sharex("sharex-video-last", "ShareX: Video und GIF", "Video vom letzten Bereich aufnehmen", "bildschirmaufnahme screen recording", '\u{E714}', "-StartScreenRecorder"),
    sharex("sharex-gif", "ShareX: Video und GIF", "GIF aufnehmen", "bildschirmaufnahme screen recording", '\u{E8B2}', "-ScreenRecorderGIF"),
    sharex("sharex-gif-window", "ShareX: Video und GIF", "GIF vom aktiven Fenster aufnehmen", "bildschirmaufnahme screen recording", '\u{E8B2}', "-ScreenRecorderGIFActiveWindow"),
    sharex("sharex-gif-last", "ShareX: Video und GIF", "GIF vom letzten Bereich aufnehmen", "bildschirmaufnahme screen recording", '\u{E8B2}', "-StartScreenRecorderGIF"),
    sharex("sharex-rec-stop", "ShareX: Video und GIF", "Aufnahme stoppen", "video gif beenden speichern screen recording", '\u{E71A}', "-StopScreenRecording"),
    sharex("sharex-rec-pause", "ShareX: Video und GIF", "Aufnahme pausieren", "video gif fortsetzen anhalten screen recording", '\u{E769}', "-PauseScreenRecording"),
    sharex("sharex-rec-abort", "ShareX: Video und GIF", "Aufnahme abbrechen", "video gif verwerfen screen recording", '\u{E711}', "-AbortScreenRecording"),
    // Text, Farbe und Messen
    sharex("sharex-ocr", "ShareX: Text, Farbe und Messen", "Text erkennen (OCR)", "texterkennung ablesen auslesen kopieren bild", '\u{E8C1}', "-OCR"),
    sharex("sharex-qr-screen", "ShareX: Text, Farbe und Messen", "QR-Code vom Bildschirm lesen", "scan scannen", '\u{ED14}', "-QRCodeDecodeFromScreen"),
    sharex("sharex-qr-region", "ShareX: Text, Farbe und Messen", "QR-Code im Bereich lesen", "scan scannen", '\u{ED14}', "-QRCodeScanRegion"),
    sharex("sharex-qr", "ShareX: Text, Farbe und Messen", "QR-Code erstellen", "generator", '\u{ED14}', "-QRCode"),
    sharex("sharex-color", "ShareX: Text, Farbe und Messen", "Farbe vom Bildschirm aufnehmen", "pipette picker farbcode hex", '\u{EF3C}', "-ScreenColorPicker"),
    sharex("sharex-palette", "ShareX: Text, Farbe und Messen", "Farbauswahl", "farbwähler farbcode hex rgb", '\u{E790}', "-ColorPicker"),
    sharex("sharex-measure", "ShareX: Text, Farbe und Messen", "Messen", "abstand pixel größe lineal", '\u{ED5E}', "-Ruler"),
    sharex("sharex-ruler", "ShareX: Text, Farbe und Messen", "Lineal", "messen abstand pixel größe", '\u{ED5E}', "-ClassicRuler"),
    // Anpinnen
    sharex("sharex-pin", "ShareX: Anpinnen", "Am Bildschirm anpinnen", "anheften bild vordergrund", '\u{E718}', "-PinToScreen"),
    sharex("sharex-pin-screen", "ShareX: Anpinnen", "Bildausschnitt anpinnen", "anheften bereich vordergrund", '\u{E718}', "-PinToScreenFromScreen"),
    sharex("sharex-pin-clip", "ShareX: Anpinnen", "Aus der Zwischenablage anpinnen", "anheften bild vordergrund", '\u{E77F}', "-PinToScreenFromClipboard"),
    sharex("sharex-pin-file", "ShareX: Anpinnen", "Bilddatei anpinnen", "anheften vordergrund", '\u{E91B}', "-PinToScreenFromFile"),
    sharex("sharex-pin-close", "ShareX: Anpinnen", "Alle angepinnten Bilder schließen", "lösen entfernen", '\u{E77A}', "-PinToScreenCloseAll"),
    // Bilder und Videos bearbeiten
    sharex("sharex-edit", "ShareX: Bilder und Videos bearbeiten", "Bildeditor", "bearbeiten zeichnen pfeil markieren", '\u{E70F}', "-ImageEditor"),
    sharex("sharex-photo", "ShareX: Bilder und Videos bearbeiten", "Fotoeditor", "bearbeiten", '\u{E91B}', "-PhotoEditor"),
    sharex("sharex-pixel", "ShareX: Bilder und Videos bearbeiten", "Pixeleditor", "bearbeiten", '\u{E80A}', "-PixelEditor"),
    sharex("sharex-beauty", "ShareX: Bilder und Videos bearbeiten", "Bild verschönern", "hintergrund rahmen schatten", '\u{E771}', "-ImageBeautifier"),
    sharex("sharex-effects", "ShareX: Bilder und Videos bearbeiten", "Bildeffekte", "filter", '\u{E706}', "-ImageEffects"),
    sharex("sharex-view", "ShareX: Bilder und Videos bearbeiten", "Bildbetrachter", "ansehen", '\u{E890}', "-ImageViewer"),
    sharex("sharex-cutout", "ShareX: Bilder und Videos bearbeiten", "Hintergrund entfernen", "bild freistellen", '\u{E75C}', "-BackgroundRemover"),
    sharex("sharex-compare", "ShareX: Bilder und Videos bearbeiten", "Bilder vergleichen", "unterschied", '\u{E8AB}', "-ImageComparer"),
    sharex("sharex-icon", "ShareX: Bilder und Videos bearbeiten", "In Symbol umwandeln", "ico konvertieren bild", '\u{E8AB}', "-IconConverter"),
    sharex("sharex-join", "ShareX: Bilder und Videos bearbeiten", "Bilder zusammenfügen", "verbinden", '\u{E91B}', "-ImageCombiner"),
    sharex("sharex-split", "ShareX: Bilder und Videos bearbeiten", "Bild teilen", "zerlegen schneiden", '\u{E8C6}', "-ImageSplitter"),
    sharex("sharex-resize", "ShareX: Bilder und Videos bearbeiten", "Bildgröße ändern", "skalieren verkleinern", '\u{E740}', "-ImageResizer"),
    sharex("sharex-convert", "ShareX: Bilder und Videos bearbeiten", "Bild umwandeln", "konvertieren png jpg webp format", '\u{E8AB}', "-ImageConverter"),
    sharex("sharex-mark", "ShareX: Bilder und Videos bearbeiten", "Wasserzeichen", "bild", '\u{E91B}', "-ImageWatermark"),
    sharex("sharex-thumbs", "ShareX: Bilder und Videos bearbeiten", "Vorschaubilder erstellen", "thumbnails", '\u{E91B}', "-ImageThumbnailer"),
    sharex("sharex-analyze", "ShareX: Bilder und Videos bearbeiten", "Bild analysieren", "ki beschreiben", '\u{E721}', "-AnalyzeImage"),
    sharex("sharex-video-convert", "ShareX: Bilder und Videos bearbeiten", "Video umwandeln", "konvertieren mp4 format", '\u{E8AB}', "-VideoConverter"),
    sharex("sharex-video-trim", "ShareX: Bilder und Videos bearbeiten", "Video zuschneiden", "kürzen schneiden", '\u{E8C6}', "-VideoTrimmer"),
    sharex("sharex-gif-trim", "ShareX: Bilder und Videos bearbeiten", "GIF zuschneiden", "kürzen schneiden", '\u{E8C6}', "-AnimatedGifTrimmer"),
    sharex("sharex-video-thumbs", "ShareX: Bilder und Videos bearbeiten", "Vorschaubilder aus Video", "thumbnails", '\u{E8B2}', "-VideoThumbnailer"),
    // Weitere Werkzeuge
    sharex("sharex-hash", "ShareX: Weitere Werkzeuge", "Prüfsumme prüfen", "sha256 md5 hash datei", '\u{E73E}', "-HashCheck"),
    sharex("sharex-meta", "ShareX: Weitere Werkzeuge", "Metadaten ansehen", "exif bild datei", '\u{E946}', "-Metadata"),
    sharex("sharex-meta-strip", "ShareX: Weitere Werkzeuge", "Metadaten entfernen", "exif bild datei löschen", '\u{E74D}', "-StripMetadata"),
    sharex("sharex-index", "ShareX: Weitere Werkzeuge", "Ordnerinhalt auflisten", "index verzeichnis liste", '\u{E8FD}', "-IndexFolder"),
    sharex("sharex-clip", "ShareX: Weitere Werkzeuge", "Inhalt der Zwischenablage ansehen", "formate", '\u{E77F}', "-ClipboardViewer"),
    sharex("sharex-borderless", "ShareX: Weitere Werkzeuge", "Randloses Fenster", "spiel vollbild rahmen", '\u{E78B}', "-BorderlessWindow"),
    sharex("sharex-borderless-now", "ShareX: Weitere Werkzeuge", "Aktives Fenster randlos machen", "spiel vollbild rahmen", '\u{E78B}', "-ActiveWindowBorderless"),
    sharex("sharex-top", "ShareX: Weitere Werkzeuge", "Aktives Fenster immer im Vordergrund", "anpinnen always topmost", '\u{E718}', "-ActiveWindowTopMost"),
    sharex("sharex-inspect", "ShareX: Weitere Werkzeuge", "Fenster untersuchen", "titel klasse prozess", '\u{E721}', "-InspectWindow"),
    sharex("sharex-network", "ShareX: Weitere Werkzeuge", "Netzwerkmonitor", "internet geschwindigkeit", '\u{E968}', "-NetworkMonitor"),
    sharex("sharex-test", "ShareX: Weitere Werkzeuge", "Monitortest", "pixelfehler bildschirm farben", '\u{E7F4}', "-MonitorTest"),
    sharex("sharex-mouse", "ShareX: Weitere Werkzeuge", "Mausklicks hervorheben", "zeiger an aus", '\u{E962}', "-MouseHighlighter"),
    // Hochladen
    sharex("sharex-up-file", "ShareX: Hochladen", "Datei hochladen", "teilen link", '\u{E898}', "-FileUpload"),
    sharex("sharex-up-folder", "ShareX: Hochladen", "Ordner hochladen", "teilen link", '\u{E898}', "-FolderUpload"),
    sharex("sharex-up-clip", "ShareX: Hochladen", "Aus der Zwischenablage hochladen", "teilen link", '\u{E898}', "-ClipboardUploadWithContentViewer"),
    sharex("sharex-up-text", "ShareX: Hochladen", "Text hochladen", "teilen link pastebin", '\u{E898}', "-UploadText"),
    sharex("sharex-up-url", "ShareX: Hochladen", "Von URL hochladen", "teilen link", '\u{E71B}', "-UploadURL"),
    sharex("sharex-up-drop", "ShareX: Hochladen", "Hochladen per Drag-and-drop", "teilen link ziehen", '\u{E898}', "-DragDropUpload"),
    sharex("sharex-up-short", "ShareX: Hochladen", "Link kürzen", "url kurz", '\u{E71B}', "-ShortenURL"),
    sharex("sharex-up-stop", "ShareX: Hochladen", "Alle Uploads stoppen", "abbrechen hochladen", '\u{E71A}', "-StopUploads"),
    // Öffnen und Steuern
    sharex("sharex-main", "ShareX: Öffnen und Steuern", "Hauptfenster öffnen", "", '\u{E80F}', "-OpenMainWindow"),
    sharex("sharex-folder", "ShareX: Öffnen und Steuern", "Screenshot-Ordner öffnen", "bildschirmfotos", '\u{E838}', "-OpenScreenshotsFolder"),
    sharex("sharex-history", "ShareX: Öffnen und Steuern", "Verlauf öffnen", "chronik", '\u{E81C}', "-OpenHistory"),
    sharex("sharex-images", "ShareX: Öffnen und Steuern", "Bilderverlauf öffnen", "chronik screenshots", '\u{E8B9}', "-OpenImageHistory"),
    sharex("sharex-toolbar", "ShareX: Öffnen und Steuern", "Aktionsleiste ein-/ausblenden", "symbolleiste", '\u{E712}', "-ToggleActionsToolbar"),
    sharex("sharex-keys", "ShareX: Öffnen und Steuern", "Tastenkürzel ein-/ausschalten", "hotkeys deaktivieren aktivieren", '\u{E765}', "-DisableHotkeys"),
    sharex("sharex-exit", "ShareX: Öffnen und Steuern", "ShareX beenden", "schließen", '\u{E7E8}', "-ExitShareX"),
];

const PRE: &str = "act:";

/// Kennung des Programms, dem eine Aktion gehoert. Alles andere bleibt, wie es ist.
pub fn owner(id: &str) -> &str {
    id.strip_prefix(PRE).and_then(|r| r.split_once('|')).map_or(id, |x| x.1)
}

pub fn by_id(id: &str) -> Option<&'static Spec> {
    let key = id.strip_prefix(PRE)?.split_once('|')?.0;
    ALL.iter().find(|s| s.id == key)
}

/// Aktion eines wirklich installierten Programms
pub struct Act {
    pub spec: &'static Spec,
    pub id: Rc<str>,
    pub app: Rc<str>,
    pub title: Rc<str>,
    key: Vec<char>,
    words: Vec<char>,
}

impl Act {
    /// Etwas weniger als Programme und Befehle: wer "Brave" tippt, will meist Brave.
    pub fn score(&self, q: &str) -> Option<f32> {
        let (title, all) = (search::score(q, &self.key), search::score(q, &self.words));
        title.into_iter().chain(all.map(|s| s - 5.0)).max_by(f32::total_cmp).map(|s| s - 5.0)
    }
}

/// Alle Aktionen, sortiert nach Gruppen
pub fn build(apps: &[App]) -> Vec<Act> {
    let of = |a: &App| prog(&a.id, &a.name).map(|p| (p, a.id.clone(), a.name.clone()));
    let mut own: Vec<_> = apps.iter().filter_map(of).collect();
    own.sort_by_key(|x| ALL.iter().position(|s| s.prog == x.0));
    let acts = own.iter().flat_map(|(p, id, name)| {
        ALL.iter().filter(move |s| s.prog == *p).map(move |spec| {
            let (title, de, en) = if spec.title.is_empty() {
                let full = |s: &str| format!("ShareX: {s}");
                (full(tr(spec.label)), full(spec.label), full(english(spec.label)))
            } else {
                (tr(spec.title).replace("{}", name), spec.title.into(), english(spec.title).into())
            };
            Act {
                spec,
                id: format!("{PRE}{}|{id}", spec.id).into(),
                app: id.clone(),
                key: search::normalize(&title),
                words: search::normalize(&format!("{de} {en} {name} {}", spec.words)),
                title: title.into(),
            }
        })
    });
    let mut v: Vec<Act> = acts.collect();
    v.sort_by_key(|a| a.spec.group as usize);
    v
}

/// Gibt es fuer diese Gruppe ein Programm?
pub fn has(group: Group, programs: &[(String, String)]) -> bool {
    programs.iter().filter_map(|(id, name)| prog(id, name)).any(|p| ALL.iter().any(|s| s.prog == p && s.group == group))
}

impl Spec {
    /// Ueberschrift auf der Seite mit allen Aktionen
    pub fn section(&self) -> &'static str {
        tr(if self.section.is_empty() { GROUPS[self.group as usize].2 } else { self.section })
    }

    pub fn is_excel(&self) -> bool {
        self.prog == Prog::Excel
    }

    /// Store-Programme haben keine Verknuepfung, sondern diesen Startnamen.
    pub fn alias(&self) -> Option<&'static str> {
        match self.prog {
            Prog::Terminal => Some("wt.exe"),
            Prog::OutlookNew => Some("olk.exe"),
            _ => None,
        }
    }

    /// Startangaben mit eingesetztem Pfad. Anfuehrungszeichen kann ein Pfad in Windows nicht enthalten.
    pub fn args(&self, path: &str) -> Option<String> {
        if !self.args.contains("{}") {
            return Some(self.args.into());
        }
        if path.is_empty() || path.contains('"') {
            return None;
        }
        // Ein Backslash vor dem Schlusszeichen wuerde es aufheben, etwa bei C:\.
        let end = if path.ends_with('\\') { "\\" } else { "" };
        // Fuer das Terminal trennt ein Strichpunkt Befehle.
        let path = if self.prog == Prog::Terminal { path.replace(';', "\\;") } else { path.into() };
        Some(self.args.replace("{}", &format!("\"{path}{end}\"")))
    }
}

/// Alles, was zu uebersetzen ist
#[cfg(test)]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().flat_map(|g| [g.2, g.3]).chain(ALL.iter().flat_map(|s| [s.section, s.title, s.label])).filter(|s| !s.is_empty())
}

/// Befehl, der die Seite mit allen Aktionen oeffnet
pub const PAGE: Command = Command {
    cmd: crate::commands::Cmd::Acts,
    id: "husch:actions",
    de: "Aktionen für Programme",
    names: &["App Actions", "Programmaktionen", "Integrationen"],
    words: "word excel powerpoint browser vs code sharex outlook terminal neu erstellen",
    glyph: '\u{E945}',
};

#[cfg(test)]
mod tests {
    use super::*;
    fn apps() -> Vec<App> {
        let raw = [
            ("Microsoft.Office.WINWORD.EXE.15", "Word"),
            ("Microsoft.Office.EXCEL.EXE.15", "Excel"),
            ("Microsoft.Office.POWERPNT.EXE.15", "PowerPoint"),
            ("Microsoft.Office.OUTLOOK.EXE.15", "Outlook (classic)"),
            ("Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows", "Outlook"),
            ("Brave", "Brave"),
            ("Chrome._crx_abc", "Google Chrome"),
            ("308046B0AF4A39CB", "Firefox"),
            ("308046B0AF4A39CB;PrivateBrowsingAUMID", "Firefox"),
            ("Microsoft.VisualStudioCode", "Visual Studio Code"),
            ("{6D80}\\ShareX\\ShareX.exe", "ShareX"),
            ("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal"),
            ("x", "WordPad"),
        ];
        let raw: Vec<_> = raw.iter().map(|(a, b)| (a.to_string(), b.to_string(), String::new())).collect();
        crate::apps::build(&raw, &Default::default())
    }

    #[test]
    fn finds_actions() {
        let all = build(&apps());
        assert_eq!(all.len(), 3 + 2 + 2 + 2 + 79 + 3 + 2);
        for (q, want) in [
            ("neues word", "Neues Word-Dokument"),
            ("word dokument", "Neues Word-Dokument"),
            ("neue excel", "Neue Excel-Tabelle"),
            ("new powerpoint", "Neue PowerPoint-Präsentation"),
            ("präsentation", "Neue PowerPoint-Präsentation"),
            ("brave privat", "Brave: Neues privates Fenster"),
            ("firefox inkognito", "Firefox: Neues privates Fenster"),
            ("visual studio code neues", "VS Code: Neues Fenster"),
            ("sharex gif", "ShareX: GIF aufnehmen"),
            ("ocr", "ShareX: Text erkennen (OCR)"),
            ("texterkennung", "ShareX: Text erkennen (OCR)"),
            ("text erkennen", "ShareX: Text erkennen (OCR)"),
            ("lineal", "ShareX: Lineal"),
            ("scroll", "ShareX: Scrollende Aufnahme"),
            ("aufnahme stoppen", "ShareX: Aufnahme stoppen"),
            ("pipette", "ShareX: Farbe vom Bildschirm aufnehmen"),
            ("neuer termin", "Outlook (classic): Neuer Termin"),
            ("neue mail", "Outlook: Neue E-Mail"),
            ("terminal ordner", "Terminal: Ordner öffnen"),
        ] {
            let best = all.iter().filter_map(|a| Some((a.score(q)?, &*a.title))).max_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(best.map(|b| b.1), Some(want), "Suche: {q}");
        }
        // Der Name allein meint das Programm.
        for a in apps() {
            let own = search::score(&a.name, &a.key).unwrap();
            assert!(all.iter().filter_map(|x| x.score(&a.name)).all(|s| s < own), "{}", a.name);
        }
    }

    #[test]
    fn ids_and_args() {
        let all = build(&apps());
        let mut ids: Vec<_> = all.iter().map(|a| a.id.to_string()).collect();
        assert!(all.iter().all(|a| owner(&a.id) == &*a.app && std::ptr::eq(by_id(&a.id).unwrap(), a.spec)));
        ids.sort();
        ids.dedup();
        assert_eq!((ids.len(), owner("Brave"), by_id("Brave").is_none()), (all.len(), "Brave", true));
        let args = |id: &str, p: &str| ALL.iter().find(|s| s.id == id).unwrap().args(p);
        assert_eq!(args("word-new", "").as_deref(), Some("/w"));
        assert_eq!(args("vscode-open", r"C:\a b").as_deref(), Some(r#""C:\a b""#));
        assert_eq!(args("terminal-open", r"C:\").as_deref(), Some(r#"-w new new-tab -d "C:\\""#));
        assert_eq!(args("terminal-open", r"C:\a;b").as_deref(), Some(r#"-w new new-tab -d "C:\a\;b""#));
        assert!(args("vscode-open", "").is_none() && args("vscode-open", "a\" --x").is_none());
    }
}
