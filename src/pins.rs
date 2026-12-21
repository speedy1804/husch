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
    pub fn toggle(&mut self, id: &str, exists: impl Fn(&str) -> bool) -> Change {
        let c = self.change(id, exists);
        if c != Change::Full {
            store::save(FILE, &(self.0.join("\n") + "\n"));
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
