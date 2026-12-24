//! Fragen nach Kursen: Waehrungen, Krypto und Aktien. Husch kennt keine Kurse und fragt auch keine ab,
//! es erkennt nur die Frage und oeffnet sie auf Wunsch im Browser.
use crate::{calc, lang};

/// Kuerzel, Schreibweisen (klein) und ob schon das blosse Wort eine Frage nach dem Kurs ist
type Money = (&'static str, &'static [&'static str], bool);

const MONEY: &[Money] = &[
    ("EUR", &["eur", "euro", "euros", "€"], false),
    ("USD", &["usd", "dollar", "dollars", "us-dollar", "$", "us$"], false),
    ("GBP", &["gbp", "£", "britische pfund", "britisches pfund", "british pounds", "pfund sterling", "pounds sterling"], false),
    ("CHF", &["chf", "franken", "schweizer franken", "swiss francs", "francs"], false),
    ("JPY", &["jpy", "yen", "¥"], false),
    ("CNY", &["cny", "yuan", "renminbi", "rmb"], false),
    ("CAD", &["cad", "kanadische dollar", "canadian dollars"], false),
    ("AUD", &["aud", "australische dollar", "australian dollars"], false),
    ("NZD", &["nzd"], false),
    ("SEK", &["sek", "schwedische kronen", "swedish kronor"], false),
    ("NOK", &["nok", "norwegische kronen", "norwegian kroner"], false),
    ("DKK", &["dkk", "dänische kronen", "danish kroner"], false),
    ("PLN", &["pln", "zloty", "złoty"], false),
    ("CZK", &["czk", "tschechische kronen", "czech koruna"], false),
    ("HUF", &["huf", "forint"], false),
    ("RON", &["ron", "lei"], false),
    ("TRY", &["try", "lira", "türkische lira", "turkish lira"], false),
    ("UAH", &["uah", "hrywnja", "hryvnia"], false),
    ("AED", &["aed", "dirham"], false),
    ("INR", &["inr", "rupien", "rupees", "₹"], false),
    ("THB", &["thb", "baht"], false),
    ("KRW", &["krw", "won"], false),
    ("SGD", &["sgd"], false),
    ("HKD", &["hkd"], false),
    ("ZAR", &["zar"], false),
    ("BRL", &["brl", "real", "reais"], false),
    ("MXN", &["mxn"], false),
    ("BTC", &["btc", "bitcoin", "bitcoins", "₿"], true),
    ("ETH", &["eth", "ethereum", "ether"], true),
    ("SOL", &["sol", "solana"], true),
    ("XRP", &["xrp", "ripple"], true),
    ("DOGE", &["doge", "dogecoin"], true),
    ("ADA", &["ada", "cardano"], true),
    ("LTC", &["ltc", "litecoin"], true),
    ("BNB", &["bnb"], true),
    ("DOT", &["dot", "polkadot"], true),
    ("LINK", &["chainlink"], true),
];

#[derive(Debug, PartialEq)]
pub struct Quote {
    /// So steht es in der Liste und so geht es an die Suchmaschine.
    pub text: String,
    /// Eindeutig ein Kurs gemeint. Sonst bleiben Apps gleichen Namens oben.
    pub sure: bool,
}

fn money(s: &str) -> Option<&'static Money> {
    MONEY.iter().find(|m| m.1.contains(&s.trim()))
}

/// "50 usd", "50usd", "$50", "2*50 euro" oder nur "usd"
fn amount(s: &str) -> Option<(Option<calc::Num>, &'static Money)> {
    let s = s.trim();
    if let Some(m) = money(s) {
        return Some((None, m));
    }
    let cut = |(i, _): (usize, char)| {
        let (a, b) = s.split_at(i);
        money(b).zip(calc::value(a)).or_else(|| money(a).zip(calc::value(b)).filter(|_| !a.contains(char::is_alphanumeric)))
    };
    s.char_indices().skip(1).find_map(cut).map(|(m, n)| (Some(n), m))
}

pub fn find(s: &str) -> Option<Quote> {
    if s.chars().count() > 80 {
        return None;
    }
    // Aktien: das Wort davor oder dahinter, der Rest ist der Name und bleibt wie getippt.
    let typed: Vec<&str> = s.split_whitespace().collect();
    const SHARE: [&str; 6] = ["aktie", "aktien", "aktienkurs", "stock", "stocks", "share"];
    let share = |w: Option<&&str>| w.is_some_and(|w| SHARE.contains(&w.to_lowercase().as_str()));
    let first = share(typed.first());
    if typed.len() > 1 && (first || share(typed.last())) {
        let name = if first { &typed[1..] } else { &typed[..typed.len() - 1] };
        let big = |w: &&str| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>();
        let name = name.iter().map(big).collect::<Vec<_>>().join(" ");
        let kind = if lang::en() { "stock" } else { "Aktie" };
        // Von links nach rechts getippt ist "aktie ..." klar, "... stock" kann auch eine App sein.
        return Some(Quote { text: format!("{name} {kind}"), sure: first });
    }
    let s = s.to_lowercase().replace("->", " → ").replace('=', " = ").replace('?', " ");
    let mut words: Vec<&str> = s.split_whitespace().collect();
    // "kurs bitcoin", "bitcoin kurs", "preis eth"
    let asks = |w: &str| matches!(w, "kurs" | "preis" | "price" | "rate" | "wechselkurs");
    let asked = words.iter().any(|w| asks(w));
    words.retain(|w| !asks(w));
    let link = |w: &&str| matches!(*w, "in" | "to" | "nach" | "zu" | "→" | "=" | "/");
    let pair = words.iter().position(link).map(|i| (words[..i].join(" "), words[i + 1..].join(" ")));
    let (from, to) = match &pair {
        // Beim Tippen von "50 usd in" steht das Ziel noch nicht da.
        Some((a, b)) if b.is_empty() => (a.clone(), None),
        Some((a, b)) => (a.clone(), Some(money(b)?)),
        // "eur usd"
        None if words.len() == 2 && money(words[0]).is_some() && money(words[1]).is_some() => (words[0].into(), money(words[1])),
        None => (words.join(" "), None),
    };
    let (n, m) = amount(&from)?;
    if n.is_none() && to.is_none() && !asked && !m.2 {
        return None;
    }
    let home = if lang::en() { "USD" } else { "EUR" };
    let to = to.map_or(if m.0 == home { if home == "EUR" { "USD" } else { "EUR" } } else { home }, |t| t.0);
    if to == m.0 {
        return None;
    }
    // Ohne Tausendertrennung, damit niemand den Punkt falsch versteht.
    let n = n.map_or("1".into(), |n| n.format(12, false));
    Some(Quote { text: format!("{n} {} in {to}", m.0), sure: words.len() > 1 || asked || from.contains(|c: char| c.is_ascii_digit()) })
}

/// Adresse der Suche. Google zeigt fuer Waehrungen, Krypto und Aktien gleich oben den Kurs.
pub fn url(lang: &str, text: &str) -> String {
    let mut u = format!("https://www.google.com/search?hl={}&q=", if lang == "en" { "en" } else { "de" });
    for b in text.bytes() {
        match b {
            b' ' => u.push('+'),
            b if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) => u.push(b as char),
            b => u += &format!("%{b:02X}"),
        }
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn questions() {
        let show = |q: &str| find(q).map_or("-".into(), |f| format!("{}{}", if f.sure { "" } else { "? " }, f.text));
        for (q, want) in [
            ("50 USD in EUR", "50 USD in EUR"),
            ("50usd", "50 USD in EUR"),
            ("50 dollar in", "50 USD in EUR"),
            ("$50", "50 USD in EUR"),
            ("50€", "50 EUR in USD"),
            ("50€ in $", "50 EUR in USD"),
            ("12,50 euro nach yen", "12,5 EUR in JPY"),
            ("2*50 chf", "100 CHF in EUR"),
            ("100000 yen", "100000 JPY in EUR"),
            ("100 schweizer franken in euro", "100 CHF in EUR"),
            ("eur usd", "1 EUR in USD"),
            ("usd in eur", "1 USD in EUR"),
            ("0,5 BTC", "0,5 BTC in EUR"),
            ("1 btc = usd", "1 BTC in USD"),
            ("bitcoin", "? 1 BTC in EUR"),
            ("bitcoin kurs", "1 BTC in EUR"),
            ("kurs eth", "1 ETH in EUR"),
            ("aktie apple", "Apple Aktie"),
            ("aktie deutsche bank", "Deutsche Bank Aktie"),
            ("Aktie SAP", "SAP Aktie"),
            ("tesla aktie", "? Tesla Aktie"),
            ("stock nvidia", "Nvidia Aktie"),
            // Alles andere bleibt eine normale Suche.
            ("dollar", "-"), ("euro", "-"), ("try", "-"), ("aktie", "-"), ("50", "-"), ("50 cm", "-"), ("50 eur in cm", "-"), ("50 eur in eur", "-"),
            ("word", "-"), ("kurs", "-"), ("in", "-"), ("", "-"), ("rechner", "-"), ("euro truck simulator", "-"), ("dollar in", "-"),
        ] {
            assert_eq!(show(q), want, "Frage: {q}");
        }
    }
    #[test]
    fn units_come_first() {
        for q in ["50 pfund", "10 m in cm", "5 kn"] {
            assert!(crate::units::answer(q).is_some() && find(q).is_none(), "{q}");
        }
    }
    #[test]
    fn addresses() {
        assert_eq!(url("de", "12,5 EUR in JPY"), "https://www.google.com/search?hl=de&q=12%2C5+EUR+in+JPY");
        assert_eq!(url("&x=", "S&P 500 \"ä\" #"), "https://www.google.com/search?hl=de&q=S%26P+500+%22%C3%A4%22+%23");
    }
}
