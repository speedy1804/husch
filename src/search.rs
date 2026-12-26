//! Unscharfe Suche und Rangfolge nach Nutzung.
use crate::store;
use std::{collections::HashMap, time::SystemTime};

/// Kleinschreibung ohne Akzente: "Übersicht" wird auch mit "ubersicht" gefunden.
pub fn normalize(s: &str) -> Vec<char> {
    let mut v = Vec::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        if c == 'ß' {
            v.push('s');
        }
        v.push(match c {
            'ä' | 'à' | 'á' | 'â' | 'å' => 'a',
            'ö' | 'ò' | 'ó' | 'ô' => 'o',
            'ü' | 'ù' | 'ú' | 'û' => 'u',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ç' => 'c',
            'ß' => 's',
            c => c,
        });
    }
    v
}

fn starts(text: &[char]) -> impl Iterator<Item = usize> + '_ {
    (0..text.len()).filter(|&i| text[i].is_alphanumeric() && (i == 0 || !text[i - 1].is_alphanumeric()))
}

/// Hoechstens ein Tippfehler (falsch, fehlend, zu viel oder vertauscht).
fn one_typo(q: &[char], word: &[char]) -> bool {
    let same = q.iter().zip(word).take_while(|(a, b)| a == b).count();
    let (q, w) = (&q[same..], &word[same..]);
    let pre = |a: &[char], b: &[char]| b.starts_with(a);
    q.is_empty()
        || (!w.is_empty() && (pre(&q[1..], &w[1..]) || pre(q, &w[1..])))
        || pre(&q[1..], w)
        || (q.len() > 1 && w.len() > 1 && q[0] == w[1] && q[1] == w[0] && pre(&q[2..], &w[2..]))
}

/// Wer den ganzen Namen tippt, meint genau das. Kein noch so oft benutzter anderer Eintrag
/// (hoechstens `100 + BOOST`) kommt daran vorbei.
const EXACT: f32 = 140.0;
/// So viel zaehlt haeufige Nutzung hoechstens.
const BOOST: f32 = 24.0;

/// Ab hier passt ein Wortanfang oder mehr, darunter nur mit Tippfehler oder Luecken.
const SURE: f32 = 60.0;
const LOOSE: f32 = 42.0;

/// Ab dieser Guete zaehlt ein Treffer. Aehnliches hilft bei Vertippern, stoert aber neben echten Treffern.
pub fn least(scores: impl Iterator<Item = f32>) -> f32 {
    match scores.fold(0.0, f32::max) {
        // Der ganze Name steht da: auch Treffer mitten im Wort sind dann Zufall, etwa "Ganzen" bei "zen".
        s if s >= EXACT - 15.0 => SURE,
        s if s >= SURE => LOOSE,
        _ => f32::MIN,
    }
}

fn token(q: &[char], t: &[char]) -> Option<f32> {
    if t.starts_with(q) {
        return Some(if t.len() == q.len() { EXACT } else { 100.0 });
    }
    if starts(t).any(|i| t[i..].starts_with(q)) {
        return Some(80.0);
    }
    // Anfangsbuchstaben: "vsc" findet "Visual Studio Code".
    let initials: Vec<char> = starts(t).map(|i| t[i]).collect();
    if q.len() > 1 && initials.starts_with(q) {
        return Some(75.0);
    }
    if q.len() > 1 && t.windows(q.len()).any(|w| w == q) {
        return Some(55.0);
    }
    if q.len() < 3 {
        return None;
    }
    if q.len() > 3 && starts(t).any(|i| t[i] == q[0] && one_typo(q, &t[i..])) {
        return Some(40.0);
    }
    // Buchstaben in Reihenfolge mit Luecken, beginnend an einem Wortanfang.
    starts(t)
        .filter(|&i| t[i] == q[0])
        .filter_map(|i| {
            let (mut p, mut gaps) = (i, 0);
            for c in &q[1..] {
                let n = t[p + 1..].iter().position(|x| x == c)?;
                gaps += n;
                p += n + 1;
            }
            (gaps <= q.len() * 2).then_some(38.0 - gaps as f32 * 2.0)
        })
        .max_by(f32::total_cmp)
}

/// Alle Woerter der Suche muessen passen. `None` = kein Treffer.
pub fn score(query: &str, text: &[char]) -> Option<f32> {
    let q = normalize(query.trim());
    // Zuerst als Ganzes: "visual studio" soll genau so gefunden werden.
    let whole = token(&q, text).filter(|s| *s >= 55.0);
    let parts = q.split(|c| *c == ' ').filter(|p| !p.is_empty());
    let mut sum = 0.0;
    let mut n = 0.0;
    for p in parts {
        match token(p, text) {
            Some(s) => sum += s,
            None => {
                sum = f32::NEG_INFINITY;
            }
        }
        n += 1.0;
    }
    let split = (n > 0.0 && sum.is_finite()).then(|| sum / n - (n - 1.0) * 5.0);
    let best = match (whole, split) {
        (Some(a), Some(b)) => a.max(b),
        (a, b) => a.or(b)?,
    };
    // Bei gleicher Guete gewinnt der kuerzere Name.
    Some(best - (text.len() as f32 * 0.1).min(6.0))
}

/// Merkt sich Starts. Alte Starts verlieren alle 14 Tage die Haelfte an Gewicht.
#[derive(Default)]
pub struct Usage(HashMap<String, Used>);

/// Gewicht, letzter Start (Unixzeit) und Anzahl aller Starts
type Used = (f32, u64, u32);

const FILE: &str = "usage.txt";

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn decayed((v, at, _): Used, now: u64) -> f32 {
    v * 0.5f32.powf(now.saturating_sub(at) as f32 / (14.0 * 86400.0))
}

impl Usage {
    fn parse(s: &str) -> Self {
        Self(
            s.lines()
                .filter_map(|l| {
                    let mut p = l.splitn(4, '\t');
                    let v: f32 = p.next()?.parse().ok()?;
                    let at = p.next()?.parse().ok()?;
                    let id = p.next()?.to_string();
                    // Aeltere Dateien kennen die Anzahl noch nicht.
                    let n = p.next().and_then(|n| n.parse().ok()).unwrap_or(v.round().max(1.0) as u32);
                    v.is_finite().then_some((id, (v, at, n)))
                })
                .collect(),
        )
    }
    pub fn load() -> Self {
        Self::parse(&store::load(FILE))
    }
    pub fn get(&self, id: &str) -> f32 {
        self.0.get(id).map_or(0.0, |e| decayed(*e, now()))
    }
    /// Wann zuletzt benutzt (Unixzeit) und wie oft insgesamt
    pub fn last(&self, id: &str) -> Option<(i64, u32)> {
        self.0.get(id).map(|e| (e.1 as i64, e.2))
    }
    pub fn boost(&self, id: &str) -> f32 {
        (8.0 * self.get(id).ln_1p()).min(BOOST)
    }
    pub fn add(&mut self, id: &str) {
        let t = now();
        let v = self.get(id) + 1.0;
        let n = self.0.get(id).map_or(0, |e| e.2).saturating_add(1);
        self.0.insert(id.to_string(), (v, t, n));
        // Bei Snippets bleibt der Zaehler, er steht in ihrer Ansicht.
        self.0.retain(|k, e| k.starts_with("text:") || decayed(*e, t) > 0.02);
        let text: String = self.0.iter().map(|(k, (v, at, n))| format!("{v}\t{at}\t{k}\t{n}\n")).collect();
        store::save(FILE, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best<'a>(q: &str, all: &[&'a str]) -> Option<&'a str> {
        all.iter()
            .filter_map(|t| score(q, &normalize(t)).map(|s| (s, *t)))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }

    #[test]
    fn ranking() {
        let all = [
            "Visual Studio Code", "Microsoft Edge", "Editor", "Einstellungen", "Rechner", "Firefox",
            "Spotify", "Fast maximieren", "Zentrieren", "Übersicht", "Word", "WordPad", "Git Bash",
        ];
        for (q, want) in [
            ("vsc", "Visual Studio Code"), ("code", "Visual Studio Code"), ("edge", "Microsoft Edge"),
            ("edi", "Editor"), ("firefix", "Firefox"), ("fierfox", "Firefox"), ("sptfy", "Spotify"),
            ("zen", "Zentrieren"), ("fast max", "Fast maximieren"), ("max fast", "Fast maximieren"),
            ("ubersicht", "Übersicht"), ("word", "Word"), ("GIT", "Git Bash"), ("spotifyy", "Spotify"),
        ] {
            assert_eq!(best(q, &all), Some(want), "Suche: {q}");
        }
        assert_eq!(best("zen", &["Zentrieren", "Zen Private Browsing", "Zen"]), Some("Zen"));
        let of = |t: &str| score("zen", &normalize(t));
        assert!(of("Zen").unwrap() > of("Zentrieren").unwrap() + BOOST);
        // Neben "Zen" stoeren Woerter, in denen nur die Buchstaben vorkommen; ohne echten Treffer helfen sie.
        let loose = of("Zwischenablage-Verlauf").unwrap();
        assert!(loose < least([of("Zen").unwrap(), loose].into_iter()) && loose > least([loose].into_iter()));
        let (inside, start) = (of("Ganzen Bildschirm").unwrap(), of("Zen Private Browsing").unwrap());
        assert!(inside < least([of("Zen").unwrap()].into_iter()) && start > least([of("Zen").unwrap()].into_iter()));
        assert!(inside > least([start].into_iter()));
        assert_eq!(best("xyzq", &all), None);
        assert_eq!(best("fast xyz", &all), None);
    }

    #[test]
    fn usage_decays_and_ignores_garbage() {
        assert!((decayed((4.0, 0, 9), 14 * 86400) - 2.0).abs() < 0.01);
        let u = Usage::parse("3\t99\tapp\nkaputt\nNaN\t1\tx\n\t\t\n");
        assert_eq!(u.0.len(), 1);
        assert_eq!(u.last("app"), Some((99, 3)));
        assert_eq!(Usage::parse("0.5\t7\ttext:x\t12\n").last("text:x"), Some((7, 12)));
    }
}
