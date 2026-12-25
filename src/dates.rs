//! Rechnen mit Datum und Uhrzeit: "tage bis 24.12.", "heute + 90 tage", "15:30 + 2h 45min",
//! "8:15 bis 16:45", auch auf Englisch.
use crate::{lang::en, say, schedule::{civil, days, now, utc_to_local}};

pub struct Hit {
    pub text: String,
    pub sub: String,
    pub copy: String,
    /// Fuer wenig Platz, zum Beispiel neben den Beispielen in den Einstellungen
    pub short: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Min,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, PartialEq, Debug)]
enum T {
    Num(f64),
    /// "24.12" ohne Punkt am Ende: Datum oder Kommazahl
    Loose(i64, i64, f64),
    Date(i64, i64, Option<i64>),
    /// Minuten seit Mitternacht
    Time(i64),
    Unit(Unit),
    Plus,
    Minus,
    Word(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Point {
    /// Tage seit 1970
    Day(i64),
    Time(i64),
    Now,
}

/// Welches Jahr gemeint ist, wenn keins dasteht
#[derive(Clone, Copy)]
enum Near {
    /// Der naechste solche Tag ab hier
    From(i64),
    /// Der letzte bis hier
    To(i64),
}

#[derive(Default, Clone, Copy)]
struct Span {
    months: i64,
    days: i64,
    mins: i64,
}

const MONTHS: [&[&str]; 12] = [
    &["januar", "january", "jan"],
    &["februar", "february", "feb"],
    &["marz", "march", "mrz", "mar"],
    &["april", "apr"],
    &["mai", "may"],
    &["juni", "june", "jun"],
    &["juli", "july", "jul"],
    &["august", "aug"],
    &["september", "sept", "sep"],
    &["oktober", "october", "okt", "oct"],
    &["november", "nov"],
    &["dezember", "december", "dez", "dec"],
];
const WEEKDAYS: [(&str, &str); 7] = [
    ("Montag", "Monday"),
    ("Dienstag", "Tuesday"),
    ("Mittwoch", "Wednesday"),
    ("Donnerstag", "Thursday"),
    ("Freitag", "Friday"),
    ("Samstag", "Saturday"),
    ("Sonntag", "Sunday"),
];
const MONTH_NAMES: [(&str, &str); 12] = [
    ("Januar", "January"),
    ("Februar", "February"),
    ("März", "March"),
    ("April", "April"),
    ("Mai", "May"),
    ("Juni", "June"),
    ("Juli", "July"),
    ("August", "August"),
    ("September", "September"),
    ("Oktober", "October"),
    ("November", "November"),
    ("Dezember", "December"),
];

fn unit(w: &str) -> Option<Unit> {
    Some(match w {
        "min" | "minute" | "minuten" | "minutes" | "mins" => Unit::Min,
        "h" | "std" | "stunde" | "stunden" | "hour" | "hours" | "hr" | "hrs" => Unit::Hour,
        "tag" | "tage" | "tagen" | "day" | "days" => Unit::Day,
        "woche" | "wochen" | "week" | "weeks" => Unit::Week,
        "monat" | "monate" | "monaten" | "month" | "months" => Unit::Month,
        "jahr" | "jahre" | "jahren" | "year" | "years" => Unit::Year,
        _ => return None,
    })
}

fn month(w: &T) -> Option<i64> {
    let T::Word(w) = w else { return None };
    MONTHS.iter().position(|m| m.contains(&w.as_str())).map(|i| i as i64 + 1)
}

fn month_len(y: i64, m: i64) -> i64 {
    let (y2, m2) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    days(y2, m2, 1) - days(y, m, 1)
}

fn date(y: i64, m: i64, d: i64) -> Option<i64> {
    ((1..=9999).contains(&y) && (1..=12).contains(&m) && (1..=month_len(y, m)).contains(&d)).then(|| days(y, m, d))
}

fn year(s: &str) -> Option<i64> {
    match (s.len(), s.parse().ok()?) {
        (2, y) => Some(2000 + y),
        (4, y) => Some(y),
        _ => None,
    }
}

/// Zahl, Datum oder Uhrzeit am Anfang eines Worts
fn number(s: &str) -> Option<T> {
    let day = |s: &str| s.parse::<i64>().ok().filter(|_| s.len() <= 2);
    if let Some((h, m)) = s.split_once(':') {
        let (h, m) = (day(h)?, day(m).filter(|_| m.len() == 2)?);
        return (h < 24 && m < 60 || (h, m) == (24, 0)).then_some(T::Time(h * 60 + m));
    }
    match s.split('.').collect::<Vec<_>>()[..] {
        [d, m, ""] => return Some(T::Date(day(d)?, day(m)?, None)),
        [d, m, y] => return Some(T::Date(day(d)?, day(m)?, Some(year(y)?))),
        // "24. Dezember"
        [d, ""] => return day(d).map(|d| T::Num(d as f64)),
        [d, m] if day(d).is_some() && day(m).is_some() => return Some(T::Loose(day(d)?, day(m)?, s.parse().ok()?)),
        _ => {}
    }
    s.replace(',', ".").parse().ok().filter(|n| *n <= 1e6).map(T::Num)
}

fn lex(s: &str) -> Option<Vec<T>> {
    let s = s.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u").replace("new year's", "new year").replace(['?', '='], " ").replace(['−', '–'], "-");
    let c: Vec<char> = s.chars().collect();
    let run = |i: usize, f: &dyn Fn(char) -> bool| c[i..].iter().take_while(|c| f(**c)).count();
    let (mut v, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let mut n = 1;
        match c[i] {
            ' ' => {}
            '+' => v.push(T::Plus),
            '-' => v.push(T::Minus),
            d if d.is_ascii_digit() => {
                // 2026-12-24
                let iso: String = c[i..].iter().take_while(|c| c.is_ascii_digit() || **c == '-').collect();
                if let [y, m, d] = iso.split('-').collect::<Vec<_>>()[..]
                    && y.len() == 4
                    && m.len() == 2
                    && d.len() == 2
                {
                    v.push(T::Date(d.parse().ok()?, m.parse().ok()?, y.parse().ok()));
                    n = iso.len();
                } else {
                    n = run(i, &|c| c.is_ascii_digit() || ".,:".contains(c));
                    v.push(number(&c[i..i + n].iter().collect::<String>())?);
                }
            }
            l if l.is_alphabetic() => {
                n = run(i, &|c| c.is_alphabetic());
                let w: String = c[i..i + n].iter().collect();
                v.push(unit(&w).map_or(T::Word(w), T::Unit));
                // "Std." und "Min."
                n += (c.get(i + n) == Some(&'.')) as usize;
            }
            _ => return None,
        }
        i += n;
    }
    Some(v)
}

/// Fasst "24. dezember 2026", "dec 24", "18 uhr" und "3:30 pm" zusammen.
fn join(t: Vec<T>) -> Vec<T> {
    let whole = |t: Option<&T>, max: f64| match t {
        Some(T::Num(n)) if n.fract() == 0.0 && *n >= 0.0 && *n <= max => Some(*n as i64),
        _ => None,
    };
    let is = |t: Option<&T>, s: &str| matches!(t, Some(T::Word(w)) if w == s);
    let (mut v, mut i) = (Vec::new(), 0);
    while i < t.len() {
        let next = t.get(i + 1);
        let named = match (whole(t.get(i), 31.0), next.and_then(month)) {
            (Some(d), Some(m)) => Some((d, m)),
            _ => month(&t[i]).and_then(|m| Some((whole(next, 31.0)?, m))),
        };
        if let Some((d, m)) = named.filter(|n| n.0 > 0) {
            let y = whole(t.get(i + 2), 9999.0).filter(|y| *y > 1000);
            v.push(T::Date(d, m, y));
            i += 2 + y.is_some() as usize;
            continue;
        }
        let clock = match &t[i] {
            T::Time(m) => Some(*m),
            T::Loose(h, m, _) if *h < 24 && *m < 60 && is(next, "uhr") => Some(h * 60 + m),
            _ => whole(t.get(i), 24.0).map(|h| h * 60),
        };
        if let Some(c) = clock {
            let half = if is(next, "am") { Some(0) } else if is(next, "pm") { Some(720) } else { None };
            if let Some(h) = half.filter(|_| (60..780).contains(&c)) {
                v.push(T::Time(c % 720 + h));
                i += 2;
                continue;
            }
            if is(next, "uhr") {
                v.push(T::Time(c));
                i += 2;
                continue;
            }
        }
        v.push(t[i].clone());
        i += 1;
    }
    v
}

/// Ostersonntag nach der Formel von Meeus
fn easter(y: i64) -> (i64, i64) {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    (n / 31, n % 31 + 1)
}

fn weekday(z: i64) -> i64 {
    (z + 3).rem_euclid(7)
}

/// Kalenderwoche nach ISO 8601, wie in Deutschland ueblich: die mit dem ersten Donnerstag ist Woche 1.
fn week(z: i64) -> i64 {
    let thursday = z - weekday(z) + 3;
    (thursday - days(civil(thursday).0, 1, 1)) / 7 + 1
}

fn point(t: &[T], today: i64, near: Near) -> Option<Point> {
    // Naechstes oder letztes Jahr, in dem es den Tag gibt; der 29. Februar kann dauern.
    let find = |f: &dyn Fn(i64) -> Option<i64>| {
        let (from, step) = match near {
            Near::From(z) => (z, 1),
            Near::To(z) => (z, -1),
        };
        let y = civil(from).0;
        (0..9).filter_map(|n| f(y + n * step)).find(|z| (z - from) * step >= 0)
    };
    let fixed = |m, d| find(&|y| date(y, m, d));
    let z = match t {
        [T::Date(d, m, Some(y))] => date(*y, *m, *d),
        [T::Date(d, m, None)] | [T::Loose(d, m, _)] => fixed(*m, *d),
        [T::Time(m)] => return Some(Point::Time(*m)),
        [T::Word(a)] => match a.as_str() {
            "jetzt" | "now" => return Some(Point::Now),
            "heute" | "today" => Some(today),
            "morgen" | "tomorrow" => Some(today + 1),
            "ubermorgen" => Some(today + 2),
            "gestern" | "yesterday" => Some(today - 1),
            "vorgestern" => Some(today - 2),
            "weihnachten" | "heiligabend" | "weihnachtsabend" => fixed(12, 24),
            "christmas" | "xmas" => fixed(12, 25),
            "silvester" => fixed(12, 31),
            "neujahr" => fixed(1, 1),
            "halloween" => fixed(10, 31),
            "nikolaus" => fixed(12, 6),
            "ostern" | "ostersonntag" | "easter" => find(&|y| Some(easter(y)).and_then(|(m, d)| date(y, m, d))),
            w => {
                let n = WEEKDAYS.iter().position(|d| d.0.to_lowercase() == w || d.1.to_lowercase() == w || (w == "sonnabend" && d.0 == "Samstag"))? as i64;
                // Am Montag meint "Montag" den naechsten, nicht heute.
                Some(match near {
                    Near::From(z) => z + 1 + (n - weekday(z + 1)).rem_euclid(7),
                    Near::To(z) => z - 1 - (weekday(z - 1) - n).rem_euclid(7),
                })
            }
        },
        [T::Word(a), T::Word(b)] => match (a.as_str(), b.as_str()) {
            ("christmas", "eve") => fixed(12, 24),
            _ => None,
        },
        // "year" ist auch eine Einheit.
        [T::Word(a), T::Unit(Unit::Year)] if a == "new" => fixed(1, 1),
        [T::Word(a), T::Unit(Unit::Year), T::Word(b)] if a == "new" && b == "eve" => fixed(12, 31),
        _ => None,
    };
    z.map(Point::Day)
}

/// "+ 2h 45min - 10 min". Zweiter Wert: so viele Vorzeichen standen nach dem ersten Teil.
fn span(t: &[T], mut sign: i64) -> Option<(Span, usize)> {
    let (mut s, mut i, mut signs, mut any) = (Span::default(), 0, 0, false);
    while i < t.len() {
        match &t[i] {
            T::Plus | T::Minus => {
                // Zwei Vorzeichen hintereinander oder eins am Ende: noch nicht fertig getippt
                if !matches!(t.get(i + 1), Some(T::Num(_) | T::Loose(..))) {
                    return None;
                }
                sign = if t[i] == T::Plus { 1 } else { -1 };
                signs += any as usize;
                i += 1;
            }
            T::Word(w) if any && (w == "und" || w == "and") => i += 1,
            T::Num(n) | T::Loose(_, _, n) => {
                let Some(T::Unit(u)) = t.get(i + 1) else { return None };
                let whole = || (n.fract() == 0.0).then_some(sign * *n as i64);
                match u {
                    Unit::Min => s.mins += sign * n.round() as i64,
                    Unit::Hour => s.mins += sign * (n * 60.0).round() as i64,
                    Unit::Day => s.days += whole()?,
                    Unit::Week => s.days += 7 * whole()?,
                    Unit::Month => s.months += whole()?,
                    Unit::Year => s.months += 12 * whole()?,
                }
                any = true;
                i += 2;
            }
            _ => return None,
        }
    }
    any.then_some((s, signs))
}

fn add(z: i64, s: Span) -> Option<i64> {
    let (y, m, d) = civil(z);
    let n = y * 12 + m - 1 + s.months;
    let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
    // 31. Januar + 1 Monat ist der letzte Februar.
    let z = date(y, m, d.min(month_len(y, m)))? + s.days;
    (1..=9999).contains(&civil(z).0).then_some(z)
}

fn count(n: i64, u: Unit) -> String {
    let (de, de1, en_, en1) = match u {
        Unit::Min => ("Minuten", "Minute", "minutes", "minute"),
        Unit::Hour => ("Stunden", "Stunde", "hours", "hour"),
        Unit::Day => ("Tage", "Tag", "days", "day"),
        Unit::Week => ("Wochen", "Woche", "weeks", "week"),
        Unit::Month => ("Monate", "Monat", "months", "month"),
        Unit::Year => ("Jahre", "Jahr", "years", "year"),
    };
    let num = crate::calc::Num::int(n as i128).format(12, true);
    format!("{num} {}", match (en(), n.abs() == 1) {
        (false, false) => de,
        (false, true) => de1,
        (true, false) => en_,
        (true, true) => en1,
    })
}

/// "16 Wochen 2 Tage", Teile mit 0 fallen weg.
fn parts(v: &[(i64, Unit)]) -> String {
    let s: Vec<String> = v.iter().filter(|p| p.0 != 0).map(|p| count(p.0, p.1)).collect();
    if s.is_empty() { count(0, v.last().map_or(Unit::Day, |p| p.1)) } else { s.join(" ") }
}

fn long(z: i64) -> String {
    let ((y, m, d), w) = (civil(z), WEEKDAYS[weekday(z) as usize]);
    let n = MONTH_NAMES[m as usize - 1];
    say!("{}, {d}. {} {y}", "{}, {} {d}, {y}", if en() { w.1 } else { w.0 }, if en() { n.1 } else { n.0 })
}

fn plain(z: i64) -> String {
    let (y, m, d) = civil(z);
    if en() { format!("{y:04}-{m:02}-{d:02}") } else { format!("{d:02}.{m:02}.{y:04}") }
}

/// Ein Datum als Ergebnis
fn day_hit(z: i64, today: i64) -> Hit {
    let away = match z - today {
        0 => say!("heute", "today"),
        1 => say!("morgen", "tomorrow"),
        -1 => say!("gestern", "yesterday"),
        n if n > 0 => say!("in {}", "in {}", if en() { count(n, Unit::Day) } else { count(n, Unit::Day).replace("Tage", "Tagen") }),
        n => say!("vor {}", "{} ago", if en() { count(-n, Unit::Day) } else { count(-n, Unit::Day).replace("Tage", "Tagen") }),
    };
    let w: String = if en() { WEEKDAYS[weekday(z) as usize].1.chars().take(3).collect() } else { WEEKDAYS[weekday(z) as usize].0.chars().take(2).collect() };
    Hit { text: long(z), sub: say!("KW {} · {away}", "Week {} · {away}", week(z)), copy: plain(z), short: format!("{w}, {}", plain(z)) }
}

/// Der Abstand zweier Tage in der gewuenschten Einheit
fn between(a: i64, b: i64, u: Option<Unit>, sub: String) -> Hit {
    let (from, to) = (a.min(b), a.max(b));
    let n = to - from;
    let weeks = parts(&[(n / 7, Unit::Week), (n % 7, Unit::Day)]);
    let (text, copy, more) = match u {
        Some(Unit::Week) => (weeks.clone(), weeks, count(n, Unit::Day)),
        Some(Unit::Month | Unit::Year) => {
            let ((y, m, _), (y2, m2, _)) = (civil(from), civil(to));
            let mut k = (y2 - y) * 12 + m2 - m;
            let at = |k| add(from, Span { months: k, ..Default::default() }).unwrap_or(from);
            if at(k) > to {
                k -= 1;
            }
            let rest = (to - at(k), Unit::Day);
            let s = if u == Some(Unit::Year) { parts(&[(k / 12, Unit::Year), (k % 12, Unit::Month), rest]) } else { parts(&[(k, Unit::Month), rest]) };
            (s.clone(), s, count(n, Unit::Day))
        }
        Some(Unit::Hour) => (count(n * 24, Unit::Hour), (n * 24).to_string(), count(n, Unit::Day)),
        Some(Unit::Min) => (count(n * 1440, Unit::Min), (n * 1440).to_string(), count(n, Unit::Day)),
        _ => (count(n, Unit::Day), n.to_string(), if n < 7 { String::new() } else { weeks }),
    };
    let sub = if more.is_empty() || sub.is_empty() { more + &sub } else { format!("{more} · {sub}") };
    Hit { short: text.clone(), text, sub, copy }
}

/// Eine Dauer in Minuten
fn time_hit(n: i64, u: Option<Unit>) -> Hit {
    let (sign, a) = (if n < 0 { "-" } else { "" }, n.abs());
    let (h, m) = (a / 60, a % 60);
    let clock = match (h, m) {
        (0, m) => format!("{sign}{m} min"),
        (h, 0) => format!("{sign}{h} h"),
        _ => format!("{sign}{h} h {m} min"),
    };
    let (mins, hours) = (count(n, Unit::Min), {
        let s = format!("{:.2}", n as f64 / 60.0);
        let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        say!("{} Stunden", "{} hours", if en() { s } else { s.replace('.', ",") })
    });
    let (text, copy, sub) = match u {
        Some(Unit::Min) => (mins, n.to_string(), clock),
        _ => (clock, format!("{sign}{h}:{m:02}"), if h > 0 { format!("{hours} · {mins}") } else { String::new() }),
    };
    Hit { short: text.clone(), text, sub, copy }
}

/// Antwort und ob sie sicher gemeint ist; sonst bleiben Apps und Befehle darueber.
pub fn find(s: &str) -> Option<(Hit, bool)> {
    let t = utc_to_local(now());
    at(s, t.div_euclid(86400), t.rem_euclid(86400) / 60)
}

fn at(s: &str, today: i64, clock: i64) -> Option<(Hit, bool)> {
    if s.chars().count() > 120 {
        return None;
    }
    let all = join(lex(s)?);
    let mut question = false;
    let t: Vec<T> = all
        .into_iter()
        .filter(|t| {
            let T::Word(w) = t else { return true };
            question |= matches!(w.as_str(), "wie" | "wieviel" | "wieviele" | "how");
            !matches!(
                w.as_str(),
                "wie" | "viel" | "viele" | "wieviel" | "wieviele" | "how" | "many" | "much" | "lange" | "long" | "sind" | "ist" | "is" | "are" | "es" | "it" | "there" | "noch" | "der" | "den" | "dem"
                    | "the" | "am" | "um" | "at" | "on" | "nachste" | "nachsten" | "nachster" | "next" | "welcher" | "which" | "what"
            )
        })
        .collect();
    let word = |t: &T, l: &[&str]| matches!(t, T::Word(w) if l.contains(&w.as_str()));
    let (from, to) = (Near::From(today), Near::To(today));
    let (asked, rest) = match t.split_first() {
        Some((T::Unit(u), r)) => (Some(*u), r),
        _ => (None, &t[..]),
    };
    let named = asked.is_some() || question;
    let first = rest.first()?;

    // "tage bis weihnachten", "tage seit 1.1."
    if named && word(first, &["bis", "until", "till", "til", "to"]) {
        return Some((match point(&rest[1..], today, from)? {
            Point::Day(z) => between(today, z, asked, long(z)),
            Point::Time(m) => time_hit((m - clock).rem_euclid(1440), asked),
            Point::Now => return None,
        }, true));
    }
    if named && word(first, &["seit", "since"]) {
        return Some((match point(&rest[1..], today, to)? {
            Point::Day(z) => between(z, today, asked, long(z)),
            Point::Time(m) => time_hit((clock - m).rem_euclid(1440), asked),
            Point::Now => return None,
        }, true));
    }
    // "in 90 tagen", "vor 3 wochen", "3 weeks ago"
    let ago = match (first, rest.last()) {
        (f, _) if word(f, &["in"]) => span(&rest[1..], 1),
        (f, _) if word(f, &["vor"]) => span(&rest[1..], -1),
        (_, Some(l)) if word(l, &["ago"]) => span(&rest[..rest.len() - 1], -1),
        _ => None,
    };
    let shift = |p: Point, s: Span| -> Option<Hit> {
        let clock_hit = |m: i64| {
            let (d, m) = (m.div_euclid(1440), m.rem_euclid(1440));
            let text = format!("{:02}:{:02}", m / 60, m % 60);
            let sub = match d {
                0 => String::new(),
                1 => say!("am nächsten Tag", "the next day"),
                -1 => say!("am Tag davor", "the day before"),
                d if d > 0 => say!("{} später", "{} later", count(d, Unit::Day)),
                d => say!("{} davor", "{} earlier", count(-d, Unit::Day)),
            };
            Hit { copy: text.clone(), short: text.clone(), text: if en() { text } else { format!("{text} Uhr") }, sub }
        };
        match p {
            Point::Day(z) if s.mins == 0 => add(z, s).map(|z| day_hit(z, today)),
            Point::Now if s.mins == 0 => add(today, s).map(|z| day_hit(z, today)),
            Point::Time(m) if s.months == 0 && s.days == 0 => Some(clock_hit(m + s.mins)),
            Point::Now if s.months == 0 && s.days == 0 => Some(clock_hit(clock + s.mins)),
            _ => None,
        }
    };
    if let Some((s, _)) = ago {
        return shift(Point::Now, s).map(|h| (h, true));
    }
    // Von einem Punkt zum anderen; danach darf noch eine Pause abgezogen werden.
    let range = |a: &[T], b: &[T]| -> Option<Hit> {
        let year = |t: &[T]| matches!(t, [T::Date(_, _, Some(_))]);
        let start = days(civil(today).0, 1, 1);
        let end = (0..=b.len()).rev().find_map(|n| {
            let extra = if n == b.len() { Span::default() } else { span(&b[n..], 1)?.0 };
            Some((&b[..n], extra)).filter(|(p, _)| point(p, today, from).is_some())
        })?;
        match (point(a, today, from)?, point(end.0, today, from)?) {
            (Point::Time(x), Point::Time(y)) if end.1.days == 0 && end.1.months == 0 => {
                // Ueber Mitternacht zaehlt der naechste Tag.
                Some(time_hit((y - x).rem_euclid(1440) + end.1.mins, asked))
            }
            (Point::Day(x), Point::Day(y)) if end.0.len() == b.len() => {
                // Ohne Jahr gilt fuer beide dasselbe, und das Ende liegt hinter dem Anfang.
                let loose = |t: &[T]| matches!(t, [T::Date(_, _, None) | T::Loose(..)]);
                let x = match point(a, today, if year(b) { Near::To(y) } else { Near::From(start) })? {
                    Point::Day(z) if loose(a) => z,
                    _ => x,
                };
                let y = match point(end.0, today, Near::From(x))? {
                    Point::Day(z) if loose(b) => z,
                    _ => y,
                };
                let (p, q) = (plain(x.min(y)), plain(x.max(y)));
                Some(between(x, y, asked, say!("{p} bis {q}", "{p} to {q}")))
            }
            _ => None,
        }
    };
    let (open, body) = if word(first, &["von", "vom", "from", "zwischen", "between"]) { (true, &rest[1..]) } else { (false, rest) };
    if let Some(i) = body.iter().position(|w| word(w, &["bis", "zum", "to", "until", "till"]) || (open && word(w, &["und", "and"]))) {
        // "bis zum"
        let skip = 1 + body.get(i + 1).is_some_and(|w| word(w, &["zum"])) as usize;
        return range(&body[..i], body.get(i + skip..)?).map(|h| (h, true));
    }
    if open || (asked.is_some() && !named) {
        return None;
    }
    // "heute + 90 tage", "15:30 - 45 min", "16:45 - 8:15"
    if let Some(i) = body.iter().position(|w| matches!(w, T::Plus | T::Minus))
        && let Some(p) = point(&body[..i], today, from).filter(|_| !matches!(body[..i], [T::Loose(..)]))
    {
        if let Some((s, _)) = span(&body[i..], 1) {
            return shift(p, s).map(|h| (h, true));
        }
        return if body[i] == T::Minus && !matches!(body[i + 1..], [T::Loose(..)]) { range(&body[i + 1..], &body[..i]).map(|h| (h, true)) } else { None };
    }
    // "2h 45min + 1h 30min"
    if let Some((s, n)) = span(body, 1) {
        return match s {
            Span { months: 0, days: 0, mins } if n > 0 => Some((time_hit(mins, None), true)),
            Span { months: 0, days, mins: 0 } if n > 0 => Some((between(0, days, None, String::new()), days >= 0)).filter(|h| h.1),
            _ => None,
        };
    }
    // Nur ein Tag: "24.12.2026", "ostern"
    let sure = matches!(body, [T::Date(..)]);
    if asked.is_some() || matches!(body, [T::Loose(..)]) {
        return None;
    }
    match point(body, today, from)? {
        Point::Day(z) => Some((day_hit(z, today), sure || question)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{self, Lang};
    /// Freitag, 25. Dezember 2026, 14:00 Uhr
    fn show(q: &str) -> String {
        at(q, days(2026, 12, 25), 840).map_or("-".into(), |(h, _)| format!("{} | {} | {}", h.text, h.sub, h.copy))
    }
    #[test]
    fn german() {
        lang::set(Lang::De);
        for (q, want) in [
            ("tage bis 24.12.", "364 Tage | 52 Wochen · Freitag, 24. Dezember 2027 | 364"),
            ("tage bis 24.12", "364 Tage | 52 Wochen · Freitag, 24. Dezember 2027 | 364"),
            ("wie viele tage sind es noch bis silvester?", "6 Tage | Donnerstag, 31. Dezember 2026 | 6"),
            ("wochen bis ostern", "13 Wochen 2 Tage | 93 Tage · Sonntag, 28. März 2027 | 13 Wochen 2 Tage"),
            ("monate bis 1.3.2027", "2 Monate 4 Tage | 66 Tage · Montag, 1. März 2027 | 2 Monate 4 Tage"),
            ("tage seit 1.1.", "358 Tage | 51 Wochen 1 Tag · Donnerstag, 1. Januar 2026 | 358"),
            ("jahre seit 25.12.2000", "26 Jahre | 9.496 Tage · Montag, 25. Dezember 2000 | 26 Jahre"),
            ("tage bis morgen", "1 Tag | Samstag, 26. Dezember 2026 | 1"),
            ("heute + 90 tage", "Donnerstag, 25. März 2027 | KW 12 · in 90 Tagen | 25.03.2027"),
            ("heute+90tage", "Donnerstag, 25. März 2027 | KW 12 · in 90 Tagen | 25.03.2027"),
            ("in 2 wochen", "Freitag, 8. Januar 2027 | KW 1 · in 14 Tagen | 08.01.2027"),
            ("vor 3 tagen", "Dienstag, 22. Dezember 2026 | KW 52 · vor 3 Tagen | 22.12.2026"),
            ("31.1.2027 + 1 monat", "Sonntag, 28. Februar 2027 | KW 8 · in 65 Tagen | 28.02.2027"),
            ("29.2.2028 - 1 jahr", "Sonntag, 28. Februar 2027 | KW 8 · in 65 Tagen | 28.02.2027"),
            ("24. dezember 2026", "Donnerstag, 24. Dezember 2026 | KW 52 · gestern | 24.12.2026"),
            ("15:30 + 2h 45min", "18:15 Uhr |  | 18:15"),
            ("15:30 + 2 std. 45 min.", "18:15 Uhr |  | 18:15"),
            ("23 uhr + 1,5 stunden", "00:30 Uhr | am nächsten Tag | 00:30"),
            ("0:15 - 30 min", "23:45 Uhr | am Tag davor | 23:45"),
            ("jetzt + 90 min", "15:30 Uhr |  | 15:30"),
            ("in 20 minuten", "14:20 Uhr |  | 14:20"),
            ("8:15 bis 16:45", "8 h 30 min | 8,5 Stunden · 510 Minuten | 8:30"),
            ("von 8:15 bis 16:45 - 45 min", "7 h 45 min | 7,75 Stunden · 465 Minuten | 7:45"),
            ("22:00 bis 6:00", "8 h | 8 Stunden · 480 Minuten | 8:00"),
            ("16:45 - 8:15", "8 h 30 min | 8,5 Stunden · 510 Minuten | 8:30"),
            ("minuten bis 18 uhr", "240 Minuten | 4 h | 240"),
            ("2h 45min + 1h 30min", "4 h 15 min | 4,25 Stunden · 255 Minuten | 4:15"),
            ("24.12.2026 - 1.3.2026", "298 Tage | 42 Wochen 4 Tage · 01.03.2026 bis 24.12.2026 | 298"),
            ("vom 1.3. bis zum 15.4.", "45 Tage | 6 Wochen 3 Tage · 01.03.2026 bis 15.04.2026 | 45"),
            ("20.12. bis 6.1.", "17 Tage | 2 Wochen 3 Tage · 20.12.2026 bis 06.01.2027 | 17"),
            ("tage bis freitag", "7 Tage | 1 Woche · Freitag, 1. Januar 2027 | 7"),
        ] {
            assert_eq!(show(q), want, "{q}");
        }
    }
    #[test]
    fn english() {
        lang::set(Lang::En);
        for (q, want) in [
            ("days until christmas", "0 days | Friday, December 25, 2026 | 0"),
            ("how many days until new year's eve?", "6 days | Thursday, December 31, 2026 | 6"),
            ("today + 90 days", "Thursday, March 25, 2027 | Week 12 · in 90 days | 2027-03-25"),
            ("3 weeks ago", "Friday, December 4, 2026 | Week 49 · 21 days ago | 2026-12-04"),
            ("dec 31 2026 - 1 week", "Thursday, December 24, 2026 | Week 52 · yesterday | 2026-12-24"),
            ("3:30 pm + 2h 45min", "18:15 |  | 18:15"),
            ("9 am to 5 pm", "8 h | 8 hours · 480 minutes | 8:00"),
            ("2026-12-24", "Thursday, December 24, 2026 | Week 52 · yesterday | 2026-12-24"),
        ] {
            assert_eq!(show(q), want, "{q}");
        }
        lang::set(Lang::De);
    }
    /// Was schon Rechner, Umrechner oder Suche beantworten, bleibt dort.
    #[test]
    fn leaves_the_rest() {
        for q in [
            "", "24.12", "10.5 - 3.2", "12:4", "5 + 3", "90 min in stunden", "1 jahr in tagen", "2 h", "100 in binär", "3 m + 2 m", "tage", "tage bis", "heute +", "heute + 5", "15:30 +", "25:00 + 1 h", "31.2.2027",
            "word", "bis", "kill discord", "heute + 9999999 jahre", "1.1.2026 + 900000 jahre", "10 cm in", "dec 2026", "50 usd in eur", "mai", "kalender", "2 h 30 min",
        ] {
            assert!(at(q, days(2026, 12, 25), 840).is_none(), "{q}: {}", show(q));
        }
        // Nur vielleicht gemeint
        assert!(at("morgen", days(2026, 12, 25), 840).is_some_and(|h| !h.1));
    }
}
