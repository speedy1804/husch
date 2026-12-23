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
    ShareX,
    Outlook,
    Terminal,
}

/// Gruppe, Name in der Einstellungsdatei, Ueberschrift, was es gibt
pub const GROUPS: [(Group, &str, &str, &str); 6] = [
    (Group::Office, "office", "Word, Excel und PowerPoint", "Neues Dokument, neue Tabelle, neue Präsentation"),
    (Group::Browser, "browser", "Browser", "Neues Fenster und neues privates Fenster"),
    (Group::Code, "vscode", "VS Code", "Neues Fenster, Ordner und Dateien öffnen"),
    (Group::ShareX, "sharex", "ShareX", "Bildschirm, Video und GIF aufnehmen, Farbe aufnehmen"),
    (Group::Outlook, "outlook", "Outlook", "Neue E-Mail, neuer Termin"),
    (Group::Terminal, "terminal", "Terminal", "Neues Fenster, Ordner im Terminal öffnen"),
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
    Spec { id, prog, group, title, label, words, glyph, args, needs: Needs::Nothing }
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
    spec("sharex-region", Prog::ShareX, Group::ShareX, "ShareX: Bereich aufnehmen", "Bereich aufnehmen", "screenshot capture region bildschirmfoto", '\u{E7A8}', "-RectangleRegion"),
    spec("sharex-window", Prog::ShareX, Group::ShareX, "ShareX: Aktives Fenster aufnehmen", "Aktives Fenster aufnehmen", "screenshot capture active window bildschirmfoto", '\u{E78B}', "-ActiveWindow"),
    spec("sharex-screen", Prog::ShareX, Group::ShareX, "ShareX: Ganzen Bildschirm aufnehmen", "Ganzen Bildschirm aufnehmen", "screenshot capture fullscreen bildschirmfoto", '\u{E7F4}', "-PrintScreen"),
    spec("sharex-video", Prog::ShareX, Group::ShareX, "ShareX: Video aufnehmen", "Video aufnehmen", "bildschirmaufnahme screen recording", '\u{E714}', "-ScreenRecorder"),
    spec("sharex-gif", Prog::ShareX, Group::ShareX, "ShareX: GIF aufnehmen", "GIF aufnehmen", "bildschirmaufnahme screen recording", '\u{E8B2}', "-ScreenRecorderGIF"),
    spec("sharex-color", Prog::ShareX, Group::ShareX, "ShareX: Farbe vom Bildschirm aufnehmen", "Farbe vom Bildschirm aufnehmen", "pipette color picker farbcode hex", '\u{EF3C}', "-ScreenColorPicker"),
    spec("outlook-mail", Prog::OutlookOld, Group::Outlook, "{}: Neue E-Mail", "Neue E-Mail", "new mail email schreiben", '\u{E715}', "/c ipm.note"),
    spec("outlook-date", Prog::OutlookOld, Group::Outlook, "{}: Neuer Termin", "Neuer Termin", "new appointment event kalender", '\u{E787}', "/c ipm.appointment"),
    spec("olk-mail", Prog::OutlookNew, Group::Outlook, "{}: Neue E-Mail", "Neue E-Mail", "new mail email schreiben", '\u{E715}', "mailto:"),
    spec("terminal-window", Prog::Terminal, Group::Terminal, "{}: Neues Fenster", "Neues Fenster", WINDOW, '\u{E78B}', "-w new"),
    Spec { needs: Needs::Folder, ..spec("terminal-open", Prog::Terminal, Group::Terminal, "{}: Ordner öffnen", "Im Terminal öffnen", "open folder hier", '\u{E838}', "-w new new-tab -d {}") },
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
            let title = tr(spec.title).replace("{}", name);
            Act {
                spec,
                id: format!("{PRE}{}|{id}", spec.id).into(),
                app: id.clone(),
                key: search::normalize(&title),
                words: search::normalize(&format!("{} {} {name} {}", spec.title, english(spec.title), spec.words)),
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
    GROUPS.iter().flat_map(|g| [g.2, g.3]).chain(ALL.iter().flat_map(|s| [s.title, s.label]))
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
        assert_eq!(all.len(), 3 + 2 + 2 + 2 + 6 + 3 + 2);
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
