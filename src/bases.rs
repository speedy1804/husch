//! Zahlensysteme: "100 in binär", "1001 in dezimal", "ff in oktal", "1001 binär".
use crate::{calc, lang::tr};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Base {
    Bin,
    Oct,
    Dec,
    Hex,
}
use Base::*;

#[derive(Debug)]
pub struct Hit {
    pub from: Base,
    pub to: Base,
    pub text: String,
    /// Zum Kopieren, ohne Tausendertrennung
    pub copy: String,
}

const NAMES: [(Base, &[&str]); 4] = [
    (Bin, &["binär", "binary", "binaer", "dual", "bin"]),
    // "Oktett" ist eigentlich ein Byte, gemeint ist hier aber das Achtersystem.
    (Oct, &["oktal", "octal", "oktett", "oktär", "oktair", "octet", "okt", "oct"]),
    (Dec, &["dezimal", "decimal", "dez", "dec"]),
    (Hex, &["hexadezimal", "hexadecimal", "hexa", "hex"]),
];

impl Base {
    fn radix(self) -> u32 {
        match self {
            Bin => 2,
            Oct => 8,
            Dec => 10,
            Hex => 16,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Bin => tr("Binär"),
            Oct => tr("Oktal"),
            Dec => tr("Dezimal"),
            Hex => tr("Hexadezimal"),
        }
    }

    /// `part`: Beim Tippen reicht auch der Anfang eines Namens.
    fn named(s: &str, part: bool) -> Option<Self> {
        let s = ["system", "zahlen", "zahl", "zahlensystem"].iter().find_map(|e| s.strip_suffix(e)).filter(|s| !s.is_empty()).unwrap_or(s);
        let fits = |n: &&str| *n == s || (part && s.chars().count() > 2 && n.starts_with(s));
        NAMES.iter().find(|n| n.1.iter().any(&fits)).map(|n| n.0)
    }

    /// Liest Ziffern ohne Vorzeichen.
    fn read(self, s: &str) -> Option<i128> {
        let digits = !s.is_empty() && s.chars().all(|c| c.is_digit(self.radix()));
        digits.then(|| i128::from_str_radix(s, self.radix()).ok()).flatten()
    }

    fn write(self, n: i128) -> (String, String) {
        let (sign, u) = (if n < 0 { "-" } else { "" }, n.unsigned_abs());
        let s = match self {
            Bin => format!("{sign}{u:b}"),
            Oct => format!("{sign}{u:o}"),
            Hex => format!("{sign}{u:X}"),
            Dec => {
                let n = calc::Num::int(n);
                return (n.format(12, true), n.format(12, false));
            }
        };
        (s.clone(), s)
    }
}

/// Umrechnungen, die wahrscheinlichste zuerst, und ob ein Ziel genannt ist.
pub fn convert(s: &str) -> Option<(Vec<Hit>, bool)> {
    if s.chars().count() > 160 {
        return None;
    }
    let s = s.to_lowercase().replace("->", " → ").replace('=', " = ").replace('?', " ").replace('−', "-");
    let words: Vec<&str> = s.split_whitespace().collect();
    let link = |w: &&str| matches!(*w, "in" | "ins" | "into" | "nach" | "zu" | "als" | "as" | "to" | "→" | "=");
    let (left, to) = match words.iter().rposition(link) {
        Some(i) if i + 1 < words.len() => {
            let t: Vec<&str> = words[i + 1..].iter().copied().filter(|w| !matches!(*w, "das" | "the" | "system")).collect();
            let [t] = t.as_slice() else { return None };
            (&words[..i], Some(Base::named(t, true)?))
        }
        // Beim Tippen von "1001 binär in" fehlt das Ziel noch.
        Some(i) => (&words[..i], None),
        None => (&words[..], None),
    };
    let mut from = None;
    let mut rest = Vec::new();
    for w in left {
        match Base::named(w, false) {
            // Ohne Ziel sind "dec 2026" oder "bin 7" eher etwas anderes.
            Some(b) if from.is_none() && (to.is_some() || w.len() > 3 || *w == "hex") => from = Some(b),
            _ if matches!(*w, "von" | "aus" | "from") => {}
            _ => rest.push(*w),
        }
    }
    if to.is_none() && from.is_none() {
        return None;
    }
    let typed = rest.join(" ");
    let (minus, body) = typed.strip_prefix('-').map_or((false, typed.as_str()), |t| (true, t.trim_start()));
    let mut body = body.to_string();
    for (p, b) in [("0b", Bin), ("0o", Oct), ("0x", Hex)] {
        // "0b1" ist ohne "hex" davor eine Binaerzahl.
        if from.is_none_or(|f| f == b)
            && let Some(t) = body.strip_prefix(p).filter(|t| b.read(t).is_some())
        {
            (from, body) = (Some(b), t.to_string());
            break;
        }
    }
    // Lange Binaerzahlen schreibt man gern in Gruppen: "1001 0110"
    let joined = body.replace([' ', '_'], "");
    if from.is_some_and(|f| f != Dec) || Bin.read(&joined).is_some() {
        body = joined;
    }
    let read = |b: Base| b.read(&body).map(|n| if minus { -n } else { n });
    let hit = |n: i128, from: Base, to: Base| {
        let (text, copy) = to.write(n);
        Hit { from, to, text, copy }
    };
    let Some(to) = to else {
        let from = from?;
        let mut v = Vec::new();
        if let Some(n) = read(from) {
            v.extend([Dec, Bin, Oct, Hex].into_iter().filter(|t| *t != from).map(|t| hit(n, from, t)));
        }
        // "100 binär" kann auch heissen: 100 als Binaerzahl.
        if from != Dec && let Some(n) = read(Dec) {
            v.push(hit(n, Dec, from));
        }
        return (!v.is_empty()).then_some((v, false));
    };
    let order: &[Base] = match (&from, to) {
        (Some(f), _) => std::slice::from_ref(f),
        (None, Dec) => &[Bin, Oct, Hex],
        (None, Bin) => &[Dec, Oct, Hex],
        // Vier Stellen nur aus 0 und 1 sehen nach Binaer aus.
        _ if body.len() > 3 || body.starts_with('0') => &[Bin, Dec, Hex],
        _ => &[Dec, Bin, Hex],
    };
    let mut v: Vec<Hit> = order.iter().filter(|f| **f != to).filter_map(|f| Some(hit(read(*f)?, *f, to))).collect();
    // Wer Dezimalziffern tippt und kein Dezimal will, meint selten Oktal oder Hex.
    if from.is_none() && to != Dec && read(Dec).is_some() {
        v.retain(|h| matches!(h.from, Dec | Bin));
    }
    if v.is_empty() && from.is_none_or(|f| f == Dec) {
        // "2^10 in binär", "255+1 in hex"
        v.push(hit(calc::value(&typed)?.whole()?, Dec, to));
    }
    (!v.is_empty()).then_some((v, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversions() {
        let show = |q: &str| {
            let Some((v, _)) = convert(q) else { return "-".into() };
            v.iter().map(|h| format!("{} {:?}>{:?}", h.text, h.from, h.to)).collect::<Vec<_>>().join("; ")
        };
        for (q, want) in [
            ("100 in Binär", "1100100 Dec>Bin"),
            ("100 in bin", "1100100 Dec>Bin"),
            ("100 to binary", "1100100 Dec>Bin"),
            ("100 ins Binärsystem", "1100100 Dec>Bin"),
            ("1001 in Dezimal", "9 Bin>Dec; 513 Oct>Dec; 4.097 Hex>Dec"),
            ("17 in dezimal", "15 Oct>Dec; 23 Hex>Dec"),
            ("99 in dezimal", "153 Hex>Dec"),
            ("1001 in Oktett", "11 Bin>Oct; 1751 Dec>Oct"),
            ("100 in oktal", "144 Dec>Oct; 4 Bin>Oct"),
            ("64 in okt", "100 Dec>Oct"),
            ("255 in hex", "FF Dec>Hex"),
            ("ff in dezimal", "255 Hex>Dec"),
            ("FF in binär", "11111111 Hex>Bin"),
            ("1001 binär in oktal", "11 Bin>Oct"),
            ("binär 1001 in hex", "9 Bin>Hex"),
            ("von binär 1001 nach dezimal", "9 Bin>Dec"),
            ("17 oktal in dezimal", "15 Oct>Dec"),
            ("17 oktal in binär", "1111 Oct>Bin"),
            ("100 dezimal in oktal", "144 Dec>Oct"),
            ("1001 0110 in dezimal", "150 Bin>Dec; 2.101.320 Oct>Dec; 268.501.264 Hex>Dec"),
            ("0b1001 in oktal", "11 Bin>Oct"),
            ("0o17 in dezimal", "15 Oct>Dec"),
            ("0xff in binär", "11111111 Hex>Bin"),
            ("-5 in binär", "-101 Dec>Bin"),
            ("0 in binär", "0 Dec>Bin"),
            ("2^10 in binär", "10000000000 Dec>Bin"),
            ("255+1 in hex", "100 Dec>Hex"),
            ("1001 binär", "9 Bin>Dec; 11 Bin>Oct; 9 Bin>Hex; 1111101001 Dec>Bin"),
            ("25 binär", "11001 Dec>Bin"),
            ("1001 binär in", "9 Bin>Dec; 11 Bin>Oct; 9 Bin>Hex; 1111101001 Dec>Bin"),
            ("10 dezimal in dezimal", "10 Dec>Dec"),
            // Keine Umrechnung
            ("12 binär in dezimal", "-"),
            ("89 oktal in dezimal", "-"),
            ("2,5 in binär", "-"),
            ("100 in", "-"), ("100 in b", "-"), ("binär", "-"), ("in binär", "-"), ("hex editor", "-"), ("dec 2026", "-"),
            ("10 cm in zoll", "-"), ("word in hex", "-"), ("100", "-"), ("", "-"), ("20% in hex", "-"),
        ] {
            assert_eq!(show(q), want, "Frage: {q}");
        }
        for n in [i128::MAX, i128::MIN + 1] {
            assert_eq!(convert(&format!("{n} dezimal in hex")).unwrap().0.len(), 1);
        }
        assert!(convert(&format!("{} binär in hex", "1".repeat(140))).is_none());
    }
    #[test]
    fn there_and_back() {
        for n in [0i128, 1, 7, 8, 255, 1 << 40, -77] {
            for b in [Bin, Oct, Hex] {
                let (s, _) = b.write(n);
                let name = NAMES.iter().find(|x| x.0 == b).unwrap().1[0];
                assert_eq!(convert(&format!("{s} {name} in dezimal")).unwrap().0[0].copy, n.to_string());
            }
        }
    }
}
