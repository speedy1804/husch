//! Alle Befehle an einer Stelle. Die feste `id` steht in Nutzungsdaten und kann
//! spaeter auch in den Einstellungen einem Hotkey zugeordnet werden.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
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

pub const ALL: &[Command] = &[Command {
    cmd: Cmd::Quit,
    id: "husch:quit",
    title: "Husch beenden",
    words: "quit exit schliessen",
    glyph: '\u{E7E8}',
}];
