//! Alle Befehle an einer Stelle. Die feste `id` steht in Nutzungsdaten und kann
//! spaeter auch in den Einstellungen einem Hotkey zugeordnet werden.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Center,
    AlmostMax,
    ToggleTheme,
    Settings,
    Quit,
}

pub struct Command {
    pub cmd: Cmd,
    pub id: &'static str,
    pub title: &'static str,
    /// Weitere Suchwoerter.
    pub words: &'static str,
    pub glyph: char,
}

const fn c(cmd: Cmd, id: &'static str, title: &'static str, words: &'static str, glyph: char) -> Command {
    Command { cmd, id, title, words, glyph }
}

pub const ALL: &[Command] = &[
    c(Cmd::Center, "husch:center", "Zentrieren", "fenster mitte center window", '\u{E9A6}'),
    c(Cmd::AlmostMax, "husch:almost-max", "Fast maximieren", "fenster gross almost maximize window", '\u{E740}'),
    c(
        Cmd::ToggleTheme,
        "husch:toggle-theme",
        "Dark/Light Mode umschalten",
        "dunkel hell theme design nacht tag dunkelmodus hellmodus",
        '\u{E793}',
    ),
    c(Cmd::Settings, "husch:settings", "Husch-Einstellungen", "optionen settings hotkey autostart", '\u{E713}'),
    c(Cmd::Quit, "husch:quit", "Husch beenden", "quit exit schliessen", '\u{E7E8}'),
];
