//! Angepinnte Eintraege: Apps und Befehle, die immer ganz oben stehen.
use crate::store;

const FILE: &str = "pins.txt";
pub const MAX: usize = 5;

#[derive(Default)]
pub struct Pins(Vec<String>);

#[derive(PartialEq, Debug)]
pub enum Change {
    Added,
    Removed,
    Full,
}

impl Pins {
    fn parse(s: &str) -> Self {
        let mut v: Vec<String> = Vec::new();
        for l in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if v.len() < MAX && !v.iter().any(|x| x == l) {
                v.push(l.into());
            }
        }
        Self(v)
    }
    pub fn load() -> Self {
        Self::parse(&store::load(FILE))
    }
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
    /// Ersetzt alles, etwa beim Import. Regeln wie beim Laden.
    pub fn replace(&mut self, ids: &[String]) {
        *self = Self::parse(&ids.join("\n"));
        self.save();
    }
    pub fn has(&self, id: &str) -> bool {
        self.ids().any(|x| x == id)
    }
    /// `exists`: gibt es den Eintrag noch? Deinstallierte Apps sollen keinen Platz belegen.
    fn change(&mut self, id: &str, exists: impl Fn(&str) -> bool) -> Change {
        if self.has(id) {
            self.0.retain(|x| x != id);
            return Change::Removed;
        }
        if self.0.len() >= MAX {
            self.0.retain(|x| exists(x));
        }
        if self.0.len() >= MAX {
            return Change::Full;
        }
        self.0.push(id.into());
        Change::Added
    }
    /// Tauscht den Platz mit dem naechsten sichtbaren Nachbarn. Eintraege, die es nicht mehr gibt, werden uebersprungen.
    fn swap(&mut self, id: &str, up: bool, exists: impl Fn(&str) -> bool) -> bool {
        let Some(i) = self.ids().position(|x| x == id) else { return false };
        let near = |j: &usize| exists(&self.0[*j]);
        let to = if up { (0..i).rev().find(near) } else { (i + 1..self.0.len()).find(near) };
        if let Some(j) = to {
            self.0.swap(i, j);
        }
        to.is_some()
    }
    pub fn shift(&mut self, id: &str, up: bool, exists: impl Fn(&str) -> bool) -> bool {
        let moved = self.swap(id, up, exists);
        if moved {
            self.save();
        }
        moved
    }
    fn save(&self) {
        store::save(FILE, &(self.0.join("\n") + "\n"));
    }
    pub fn toggle(&mut self, id: &str, exists: impl Fn(&str) -> bool) -> Change {
        let c = self.change(id, exists);
        if c != Change::Full {
            self.save();
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder() {
        let mut p = Pins::parse("a\nb\nc\nd");
        let order = |p: &Pins| p.ids().collect::<String>();
        assert!(!p.swap("a", true, |_| true) && !p.swap("d", false, |_| true) && !p.swap("x", true, |_| true));
        assert!(p.swap("c", true, |_| true));
        assert_eq!(order(&p), "acbd");
        // "c" gibt es nicht mehr: "b" springt darueber hinweg
        assert!(p.swap("b", true, |x| x != "c"));
        assert_eq!(order(&p), "bcad");
    }
    #[test]
    fn limit_order_and_cleanup() {
        let mut p = Pins::parse("a\nb\n\na\nc\nd\n");
        assert_eq!(p.ids().collect::<Vec<_>>(), ["a", "b", "c", "d"]);
        assert_eq!(p.change("e", |_| true), Change::Added);
        assert_eq!(p.change("f", |_| true), Change::Full);
        assert_eq!(p.change("f", |x| x != "b"), Change::Added);
        assert_eq!(p.change("a", |_| true), Change::Removed);
        assert_eq!(p.ids().collect::<Vec<_>>(), ["c", "d", "e", "f"]);
    }
}
