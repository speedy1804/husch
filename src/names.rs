//! Kuerzel fuer Programme und Befehle: "DC" findet dann Discord.
use crate::search::{normalize, score};

pub const MAX: usize = 300;

#[derive(Clone, PartialEq, Debug)]
pub struct Name {
    /// Kennung wie in pins.txt
    pub id: String,
    /// Eigentlicher Name, fuer die Einstellungen und falls sich die Kennung aendert
    pub title: String,
    /// Selbst vergeben
    pub own: String,
}

impl Name {
    pub fn new(id: &str, title: &str, own: &str) -> Self {
        let clean = |s: &str| s.replace(|c: char| c.is_control(), " ").trim().to_string();
        Self { id: clean(id), title: clean(title), own: clean(own) }
    }

    /// Zeile fuer die Einstellungsdatei
    pub fn line(&self) -> String {
        let n = Self::new(&self.id, &self.title, &self.own);
        format!("{}\t{}\t{}", n.id, n.title, n.own)
    }

    pub fn parse(s: &str) -> Option<Self> {
        let mut p = s.splitn(3, '\t');
        let n = Self::new(p.next()?, p.next()?, p.next()?);
        (!n.id.is_empty() && !n.own.is_empty()).then_some(n)
    }

    /// Genau getroffen steht der eigene Name vor allem anderen, auch vor oft Genutztem.
    pub fn score(&self, q: &str) -> Option<f32> {
        let own = normalize(&self.own);
        let extra = if normalize(q.trim()) == own { 60.0 } else { 5.0 };
        score(q, &own).map(|s| s + extra)
    }
}

/// Eintrag zu einer Kennung. Der Titel zaehlt nur, wenn es die gemerkte Kennung nicht mehr gibt,
/// denn manche Programme aendern sie bei Updates.
pub fn find<'a>(all: &'a [Name], id: &str, title: &str, exists: impl Fn(&str) -> bool) -> Option<&'a Name> {
    let all = || all.iter().filter(|n| !n.own.is_empty());
    all().find(|n| n.id == id).or_else(|| all().find(|n| n.title == title && !exists(&n.id)))
}

/// Vergibt ein Kuerzel, leer entfernt es.
pub fn set(all: &mut Vec<Name>, id: &str, title: &str, own: &str, exists: impl Fn(&str) -> bool) {
    let new = Name::new(id, title, own);
    let old = find(all, id, title, exists).map(|n| n.id.clone());
    match old.and_then(|o| all.iter().position(|n| n.id == o)) {
        Some(i) if new.own.is_empty() => drop(all.remove(i)),
        Some(i) if all[i].own != new.own => all[i] = new,
        None if !new.own.is_empty() && all.len() < MAX => all.push(new),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines() {
        let n = Name::new("a=b!App", "Discord", " DC ");
        assert_eq!((Name::parse(&n.line()), n.own.as_str()), (Some(n.clone()), "DC"));
        for bad in ["", "a", "a\tb", "a\tb\t ", "\tb\tc"] {
            assert_eq!(Name::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn ranking() {
        let n = Name::new("x", "Discord", "DC");
        // Ein oft genutztes Programm, das genauso heisst, bekommt hoechstens 110 + 24.
        assert!(n.score("dc").unwrap() > 134.0 && n.score("DC ").unwrap() > 134.0);
        assert!(n.score("d").unwrap() < 134.0 && n.score("xy").is_none());
    }

    #[test]
    fn setting() {
        let mut all = vec![Name::new("alt", "Roblox Player", "RB")];
        set(&mut all, "x", "Discord", "DC", |_| true);
        set(&mut all, "y", "Editor", " ", |_| true);
        assert_eq!(all.len(), 2);
        // Die Kennung hat sich geaendert: der alte Eintrag wird ersetzt, nicht verdoppelt.
        set(&mut all, "neu", "Roblox Player", "RO", |x| x != "alt");
        assert_eq!((all.len(), all[0].id.as_str(), all[0].own.as_str()), (2, "neu", "RO"));
        set(&mut all, "x", "Discord", "", |_| true);
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn changed_ids() {
        let all = [Name::new("alt", "Roblox Player", "RB"), Name::new("leer", "Leer", "")];
        assert!(find(&all, "alt", "Anders", |_| true).is_some());
        assert!(find(&all, "neu", "Roblox Player", |_| false).is_some());
        assert!(find(&all, "neu", "Roblox Player", |_| true).is_none());
        assert!(find(&all, "leer", "Leer", |_| true).is_none());
    }
}
