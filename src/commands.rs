//! Alle Befehle an einer Stelle. Die feste `id` steht in Nutzungsdaten und kann
//! spaeter auch in den Einstellungen einem Hotkey zugeordnet werden.
use crate::search;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Center,
    AlmostMax,
    ToggleTheme,
    AutoDark,
    Files,
    Settings,
    Export,
    Import,
    Quit,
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
        cmd: Cmd::Files,
        id: "husch:files",
        title: "Dateien suchen",
        names: &["Search Files", "File Search", "Dateisuche"],
        words: "ordner find explorer folder",
        glyph: '\u{EC50}',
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
            ("toggle", Cmd::ToggleTheme),
            ("dark", Cmd::ToggleTheme),
            ("settings", Cmd::Settings),
            ("quit", Cmd::Quit),
            ("einstellungen", Cmd::Settings),
            ("export", Cmd::Export),
            ("import settings", Cmd::Import),
            ("einstellungen imp", Cmd::Import),
            ("search files", Cmd::Files),
            ("datei", Cmd::Files),
        ] {
            let best = ALL.iter().filter_map(|c| c.score(q).map(|s| (s, c.cmd))).max_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(best.map(|b| b.1), Some(want), "Suche: {q}");
        }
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
