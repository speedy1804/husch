//! Alle Befehle an einer Stelle. Die feste `id` steht in Nutzungsdaten und kann
//! spaeter auch in den Einstellungen einem Hotkey zugeordnet werden.
use crate::{search, system::Sys};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Center,
    AlmostMax,
    ToggleTheme,
    AutoDark,
    /// Seite mit der Transparenz des Suchfensters
    Glass,
    Files,
    /// Seite mit allen Spielen
    Games,
    /// Datei-Index neu aufbauen
    Reindex,
    /// Seite mit den Aktionen der Programme
    Acts,
    /// Seite mit allen Textbausteinen
    Texts,
    NewText,
    /// Seite mit den Kuerzeln fuer Programme
    Names,
    /// Seite mit dem Zwischenablage-Verlauf
    Clips,
    Settings,
    Export,
    Import,
    Quit,
    Sys(Sys),
    /// Seite der Windows-Einstellungen
    Page(&'static str),
}

pub struct Command {
    pub cmd: Cmd,
    pub id: &'static str,
    pub title: &'static str,
    /// Weitere volle Namen, auch englische wie in anderen Launchern; zaehlen so viel wie der Titel.
    pub names: &'static [&'static str],
    /// Weitere Suchwoerter.
    pub words: &'static str,
    pub glyph: char,
}

impl Command {
    pub fn score(&self, q: &str) -> Option<f32> {
        let s = |t: &str| search::score(q, &search::normalize(t));
        let names = self.names.iter().filter_map(|n| s(n));
        names.chain(s(self.title)).chain(s(self.words).map(|v| v - 10.0)).max_by(f32::total_cmp)
    }
}

pub const ALL: &[Command] = &[
    Command {
        cmd: Cmd::Center,
        id: "husch:center",
        title: "Zentrieren",
        names: &["Center Window"],
        words: "fenster mitte centre",
        glyph: '\u{E9A6}',
    },
    Command {
        cmd: Cmd::AlmostMax,
        id: "husch:almost-max",
        title: "Fast maximieren",
        names: &["Almost Maximize"],
        words: "fenster gross window maximise",
        glyph: '\u{E740}',
    },
    Command {
        cmd: Cmd::ToggleTheme,
        id: "husch:toggle-theme",
        title: "Dark/Light Mode umschalten",
        names: &["Toggle System Appearance"],
        words: "dunkel hell theme design nacht tag dunkelmodus hellmodus switch",
        glyph: '\u{E793}',
    },
    Command {
        cmd: Cmd::AutoDark,
        id: "husch:auto-dark",
        title: "Auto Dark Mode",
        names: &["Automatischer Dark Mode"],
        words: "zeitplan schedule sonne sunrise sunset uhrzeit wallpaper hintergrundbild automatisch dunkel hell",
        glyph: '\u{E706}',
    },
    Command {
        cmd: Cmd::Glass,
        id: "husch:glass",
        title: "Transparenz",
        names: &["Window Transparency", "Husch-Transparenz", "Deckkraft"],
        words: "fenster durchsichtig opacity acrylic glas hintergrund aussehen",
        glyph: '\u{E790}',
    },
    Command {
        cmd: Cmd::Games,
        id: "husch:games",
        title: "Spiele",
        names: &["Games", "Game Launcher", "Search Games", "Spielebibliothek"],
        words: "steam epic gog ubisoft ea riot rockstar xbox gaming zocken bibliothek library",
        glyph: '\u{E7FC}',
    },
    crate::actions::PAGE,
    Command {
        cmd: Cmd::Files,
        id: "husch:files",
        title: "Dateien suchen",
        names: &["Search Files", "File Search", "Dateisuche"],
        words: "ordner find explorer folder",
        glyph: '\u{EC50}',
    },
    Command {
        cmd: Cmd::Reindex,
        id: "husch:reindex",
        title: "Datei-Index neu aufbauen",
        names: &["Rebuild File Index", "Reindex Files", "Index neu aufbauen", "Dateiindex neu aufbauen"],
        words: "dateisuche ordner aktualisieren erstellen refresh",
        glyph: '\u{E72C}',
    },
    Command {
        cmd: Cmd::Clips,
        id: "husch:clips",
        title: "Zwischenablage-Verlauf",
        names: &["Clipboard History", "Zwischenablage", "Verlauf der Zwischenablage"],
        words: "kopiert kopieren einfügen copy paste clipboard bilder screenshots dateien",
        glyph: '\u{F0E3}',
    },
    Command {
        cmd: Cmd::Texts,
        id: "husch:texts",
        title: "Textbausteine",
        names: &["Snippets", "Search Snippets"],
        words: "text ersetzung kürzel vorlagen einfügen bearbeiten löschen",
        glyph: '\u{E8D2}',
    },
    Command {
        cmd: Cmd::Names,
        id: "husch:names",
        title: "Kürzel",
        names: &["Eigene Namen", "Shortcuts", "Aliases", "Alias", "Spitznamen", "Kurznamen"],
        words: "programme apps umbenennen abkürzung name",
        glyph: '\u{E8EC}',
    },
    Command {
        cmd: Cmd::NewText,
        id: "husch:new-text",
        title: "Neuer Textbaustein",
        names: &["Create Snippet", "New Snippet", "Textbaustein anlegen"],
        words: "text ersetzung hinzufügen erstellen",
        glyph: '\u{E710}',
    },
    Command {
        cmd: Cmd::Settings,
        id: "husch:settings",
        title: "Husch-Einstellungen",
        names: &["Settings", "Einstellungen", "Husch Settings"],
        words: "optionen preferences hotkey autostart",
        glyph: '\u{E713}',
    },
    Command {
        cmd: Cmd::Export,
        id: "husch:export",
        title: "Husch-Einstellungen exportieren",
        names: &["Export Settings"],
        words: "sichern speichern backup sync",
        glyph: '\u{EDE1}',
    },
    Command {
        cmd: Cmd::Import,
        id: "husch:import",
        title: "Husch-Einstellungen importieren",
        names: &["Import Settings"],
        words: "laden wiederherstellen restore sync",
        glyph: '\u{E8B5}',
    },
    Command {
        cmd: Cmd::Quit,
        id: "husch:quit",
        title: "Husch beenden",
        names: &["Quit Husch"],
        words: "exit close schliessen",
        glyph: '\u{E7E8}',
    },
];

/// Sperren, Ausschalten, Lautstaerke und Aehnliches
pub const SYSTEM: &[Command] = &[
    Command {
        cmd: Cmd::Sys(Sys::Lock),
        id: "system:lock",
        title: "Sperren",
        names: &["Lock Screen", "PC sperren"],
        words: "bildschirm abschliessen",
        glyph: '\u{E72E}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Sleep),
        id: "system:sleep",
        title: "Energie sparen",
        names: &["Sleep", "Standby"],
        words: "schlafen schlafmodus pc",
        glyph: '\u{E708}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Hibernate),
        id: "system:hibernate",
        title: "Ruhezustand",
        names: &["Hibernate"],
        words: "schlafen pc",
        glyph: '\u{E708}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Restart),
        id: "system:restart",
        title: "Neu starten",
        names: &["Restart", "Neustart", "Reboot"],
        words: "pc computer windows",
        glyph: '\u{E777}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Shutdown),
        id: "system:shutdown",
        title: "Herunterfahren",
        names: &["Shut Down", "Shutdown", "Ausschalten"],
        words: "pc computer windows power off",
        glyph: '\u{E7E8}',
    },
    Command {
        cmd: Cmd::Sys(Sys::LogOff),
        id: "system:logoff",
        title: "Abmelden",
        names: &["Log Out", "Sign Out", "Logoff"],
        words: "benutzer konto windows",
        glyph: '\u{F3B1}',
    },
    Command {
        cmd: Cmd::Sys(Sys::EmptyBin),
        id: "system:empty-bin",
        title: "Papierkorb leeren",
        names: &["Empty Recycle Bin", "Empty Trash"],
        words: "müll löschen",
        glyph: '\u{E74D}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Mute),
        id: "system:mute",
        title: "Ton an/aus",
        names: &["Mute", "Stummschalten"],
        words: "lautstärke lautlos sound unmute",
        glyph: '\u{E74F}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Louder),
        id: "system:louder",
        title: "Lauter",
        names: &["Volume Up"],
        words: "lautstärke ton sound",
        glyph: '\u{E995}',
    },
    Command {
        cmd: Cmd::Sys(Sys::Quieter),
        id: "system:quieter",
        title: "Leiser",
        names: &["Volume Down"],
        words: "lautstärke ton sound",
        glyph: '\u{E993}',
    },
];

/// Husch, System und die Seiten der Windows-Einstellungen
pub fn all() -> impl Iterator<Item = &'static Command> {
    ALL.iter().chain(SYSTEM).chain(crate::pages::ALL)
}

pub fn by_id(id: &str) -> Option<&'static Command> {
    all().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn english_and_german_names() {
        for (q, want) in [
            ("center", Cmd::Center),
            ("cent", Cmd::Center),
            ("zen", Cmd::Center),
            ("almost maximize", Cmd::AlmostMax),
            ("almost", Cmd::AlmostMax),
            ("almsot", Cmd::AlmostMax),
            ("maximize", Cmd::AlmostMax),
            ("fast max", Cmd::AlmostMax),
            ("auto dark", Cmd::AutoDark),
            ("auto", Cmd::AutoDark),
            ("sunset", Cmd::AutoDark),
            ("spiele", Cmd::Games),
            ("games", Cmd::Games),
            ("game launcher", Cmd::Games),
            ("transparenz", Cmd::Glass),
            ("transp", Cmd::Glass),
            ("durchsichtig", Cmd::Glass),
            ("opacity", Cmd::Glass),
            ("toggle", Cmd::ToggleTheme),
            ("dark", Cmd::ToggleTheme),
            ("settings", Cmd::Settings),
            ("quit", Cmd::Quit),
            ("einstellungen", Cmd::Settings),
            ("export", Cmd::Export),
            ("import settings", Cmd::Import),
            ("einstellungen imp", Cmd::Import),
            ("aktionen", Cmd::Acts),
            ("integrationen", Cmd::Acts),
            ("search files", Cmd::Files),
            ("datei", Cmd::Files),
            ("index", Cmd::Reindex),
            ("dateiindex", Cmd::Reindex),
            ("datei-index", Cmd::Reindex),
            ("reindex", Cmd::Reindex),
            ("textbausteine", Cmd::Texts),
            ("snippets", Cmd::Texts),
            ("eigene namen", Cmd::Names),
            ("alias", Cmd::Names),
            ("kürzel", Cmd::Names),
            ("neuer text", Cmd::NewText),
            ("create snippet", Cmd::NewText),
            ("zwischenablage", Cmd::Clips),
            ("clipboard", Cmd::Clips),
            ("verlauf", Cmd::Clips),
            ("sperren", Cmd::Sys(Sys::Lock)),
            ("lock", Cmd::Sys(Sys::Lock)),
            ("sleep", Cmd::Sys(Sys::Sleep)),
            ("ruhe", Cmd::Sys(Sys::Hibernate)),
            ("neustart", Cmd::Sys(Sys::Restart)),
            ("restart", Cmd::Sys(Sys::Restart)),
            ("herunter", Cmd::Sys(Sys::Shutdown)),
            ("shutdown", Cmd::Sys(Sys::Shutdown)),
            ("abmelden", Cmd::Sys(Sys::LogOff)),
            ("papierkorb", Cmd::Sys(Sys::EmptyBin)),
            ("mute", Cmd::Sys(Sys::Mute)),
            ("lauter", Cmd::Sys(Sys::Louder)),
            ("leiser", Cmd::Sys(Sys::Quieter)),
        ] {
            let best = ALL.iter().chain(SYSTEM).filter_map(|c| c.score(q).map(|s| (s, c.cmd))).max_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(best.map(|b| b.1), Some(want), "Suche: {q}");
        }
        let mut ids: Vec<_> = all().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all().count());
        // Gegen Apps, die das Wort nur weiter hinten im Namen haben
        // Gleichauf mit gleichnamigen Apps (Windows-Einstellungen) und vor "WSL Settings"
        let settings = ALL.iter().find(|c| c.cmd == Cmd::Settings).unwrap();
        let of = |q: &str, app: &str| search::score(q, &search::normalize(app)).unwrap();
        for q in ["set", "settings", "SETTINGS"] {
            assert!(settings.score(q).unwrap() > of(q, "WSL Settings"));
        }
        for q in ["ein", "einst", "einstellungen"] {
            assert!(settings.score(q).unwrap() >= of(q, "Einstellungen"), "Suche: {q}");
        }
        let app = search::score("center", &search::normalize("Security Center")).unwrap();
        assert!(ALL[0].score("center").unwrap() > app);
    }
}
