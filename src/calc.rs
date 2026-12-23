//! Taschenrechner im Suchfeld. Ganze Zahlen werden exakt gerechnet, alles andere als f64.

use crate::lang::tr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Num {
    pub f: f64,
    /// Exakter Wert, solange es eine ganze Zahl ist
    int: Option<i128>,
}

#[derive(Debug, PartialEq)]
pub enum Error {
    /// Keine Rechnung, also ein normaler Suchtext
    Syntax,
    /// Eine Rechnung ohne Ergebnis
    Math(&'static str),
}
type Res<T> = Result<T, Error>;

const LIMIT: usize = 200;

impl Num {
    fn int(i: i128) -> Self {
        Self { f: i as f64, int: Some(i) }
    }
    pub fn real(f: f64) -> Self {
        let whole = f.fract() == 0.0 && f.abs() < 9e15;
        Self { f, int: whole.then_some(f as i128) }
    }
    /// Exakt, wenn beide Seiten ganz sind und nichts ueberlaeuft, sonst mit Kommazahlen.
    fn with(self, o: Num, i: impl Fn(i128, i128) -> Option<i128>, f: impl Fn(f64, f64) -> f64) -> Num {
        let exact = self.int.zip(o.int).and_then(|(a, b)| i(a, b));
        exact.map_or_else(|| Num::real(f(self.f, o.f)), Num::int)
    }

    /// `digits`: gueltige Stellen, `group`: Tausendertrennung. Deutsch 1.234,5 und englisch 1,234.5
    pub fn format(&self, digits: usize, group: bool) -> String {
        let en = crate::lang::en();
        let (s, exp) = match self.int {
            Some(i) => (i.to_string(), None),
            None if self.f != 0.0 && !(1e-6..1e15).contains(&self.f.abs()) => {
                let s = format!("{:.*e}", digits - 1, self.f);
                let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
                (m.to_string(), Some(e.to_string()))
            }
            None => {
                let before = self.f.abs().log10().floor() as i32 + 1;
                (format!("{:.*}", (digits as i32 - before).max(0) as usize, self.f), None)
            }
        };
        let (whole, frac) = s.split_once('.').unwrap_or((&s, ""));
        let frac = frac.trim_end_matches('0');
        let (sign, whole) = whole.strip_prefix('-').map_or(("", whole), |w| ("-", w));
        let mut out = String::from(if whole == "0" && frac.is_empty() { "" } else { sign });
        for (i, c) in whole.chars().enumerate() {
            if group && i > 0 && (whole.len() - i) % 3 == 0 {
                out.push(if en { ',' } else { '.' });
            }
            out.push(c);
        }
        if !frac.is_empty() {
            out.push(if en { '.' } else { ',' });
            out += frac;
        }
        if let Some(e) = exp {
            out.push('e');
            out += &e;
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tok {
    Num(Num),
    /// + - * / ^ ( ) % sowie d = ganzzahlig teilen, m = Modulo, r = Wurzel
    Op(char),
}

/// "1.234,5", "1,234.5", "3,14" und "3.14". Ein einzelner Punkt ist ein Dezimalpunkt,
/// ein einzelnes Komma auch, ausser auf Englisch vor drei Ziffern wie in "1,234".
fn number(s: &str) -> Option<Num> {
    let seps: Vec<char> = s.chars().filter(|c| matches!(c, '.' | ',')).collect();
    let mixed = seps.contains(&'.') && seps.contains(&',');
    let decimal = match seps.as_slice() {
        [] => None,
        [','] if crate::lang::en() && s.split_once(',').is_some_and(|(a, b)| b.len() == 3 && !a.is_empty() && !a.starts_with('0')) => None,
        [c] => Some(*c),
        [.., c] if mixed => Some(*c),
        _ => None,
    };
    let (whole, frac) = decimal.and_then(|d| s.rsplit_once(d)).unwrap_or((s, ""));
    let mut parts = whole.split(['.', ',']);
    let first = parts.next()?;
    let mut digits = first.to_string();
    for p in parts {
        if p.len() != 3 || first.is_empty() || first.len() > 3 {
            return None;
        }
        digits += p;
    }
    if digits.is_empty() && frac.is_empty() {
        return None;
    }
    if decimal.is_none()
        && let Ok(i) = digits.parse()
    {
        return Some(Num::int(i));
    }
    format!("0{digits}.{frac}0").parse().ok().map(Num::real)
}

fn lex(s: &str) -> Res<Vec<Tok>> {
    let c: Vec<char> = s.to_lowercase().chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let (mut v, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let at = i;
        i += 1;
        let op = match c[at] {
            x if x.is_whitespace() => continue,
            '0' if matches!(c.get(i), Some('x' | 'b')) && c.get(i + 1).is_some_and(char::is_ascii_hexdigit) => {
                let radix = if c[i] == 'x' { 16 } else { 2 };
                i += 1;
                let from = i;
                while c.get(i).is_some_and(char::is_ascii_alphanumeric) {
                    i += 1;
                }
                let t: String = c[from..i].iter().collect();
                v.push(Tok::Num(Num::int(i128::from_str_radix(&t, radix).map_err(|_| Error::Syntax)?)));
                continue;
            }
            x if x.is_ascii_digit() || (matches!(x, '.' | ',') && digit(i)) => {
                while digit(i) || (matches!(c.get(i), Some('.' | ',')) && digit(i + 1)) {
                    i += 1;
                }
                let mut n = number(&c[at..i].iter().collect::<String>()).ok_or(Error::Syntax)?;
                let sign = matches!(c.get(i + 1), Some('+' | '-')) as usize;
                if c.get(i) == Some(&'e') && digit(i + 1 + sign) {
                    let from = i + 1;
                    i = from + sign;
                    while digit(i) {
                        i += 1;
                    }
                    let e: i32 = c[from..i].iter().collect::<String>().parse().map_err(|_| Error::Syntax)?;
                    n = Num::real(n.f * 10f64.powi(e));
                }
                v.push(Tok::Num(n));
                continue;
            }
            '*' if c.get(i) == Some(&'*') => {
                i += 1;
                '^'
            }
            '/' if c.get(i) == Some(&'/') => {
                i += 1;
                'd'
            }
            x @ ('+' | '-' | '*' | '/' | '^' | '(' | ')' | '%') => x,
            '−' | '–' => '-',
            '×' | '·' | '•' => '*',
            '÷' | ':' => '/',
            '√' => 'r',
            '²' | '³' => {
                v.push(Tok::Op('^'));
                v.push(Tok::Num(Num::int(if c[at] == '²' { 2 } else { 3 })));
                continue;
            }
            'π' => {
                v.push(Tok::Num(Num::real(std::f64::consts::PI)));
                continue;
            }
            x if x.is_alphabetic() => {
                while c.get(i).is_some_and(|x| x.is_alphabetic()) {
                    i += 1;
                }
                match c[at..i].iter().collect::<String>().as_str() {
                    "plus" => '+',
                    "minus" => '-',
                    "x" | "mal" | "von" | "of" | "times" => '*',
                    "durch" | "geteilt" | "divided" | "by" => '/',
                    "hoch" => '^',
                    "mod" | "modulo" => 'm',
                    "div" => 'd',
                    "wurzel" | "sqrt" | "root" => 'r',
                    "pi" => {
                        v.push(Tok::Num(Num::real(std::f64::consts::PI)));
                        continue;
                    }
                    _ => return Err(Error::Syntax),
                }
            }
            _ => return Err(Error::Syntax),
        };
        // "geteilt durch" und "Wurzel von" sind je nur ein Rechenzeichen.
        match (v.last(), op) {
            (Some(Tok::Op('/')), '/') if matches!(c[at], 'd' | 'b') => {}
            (Some(Tok::Op('r')), '*') if c[at] == 'v' || c[at] == 'o' => {}
            _ => v.push(Tok::Op(op)),
        }
    }
    Ok(v)
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
}

impl Parser {
    fn op(&self) -> Option<char> {
        match self.t.get(self.i) {
            Some(Tok::Op(c)) => Some(*c),
            _ => None,
        }
    }

    fn sum(&mut self) -> Res<Num> {
        let mut a = self.product()?.0;
        while let Some(c @ ('+' | '-')) = self.op() {
            self.i += 1;
            let (mut b, percent) = self.product()?;
            if percent {
                // "80 + 19%" meint 19 Prozent von 80.
                b = Num::real(a.f * b.f);
            }
            a = if c == '+' {
                a.with(b, i128::checked_add, |a, b| a + b)
            } else {
                a.with(b, i128::checked_sub, |a, b| a - b)
            };
        }
        Ok(a)
    }

    /// Das zweite Ergebnis sagt, ob es eine einzelne Prozentangabe war.
    fn product(&mut self) -> Res<(Num, bool)> {
        let (mut a, mut percent) = self.sign()?;
        while let Some(c @ ('*' | '/' | 'd' | 'm' | '%')) = self.op() {
            self.i += 1;
            percent = false;
            let b = self.sign()?.0;
            if c != '*' && b.f == 0.0 {
                return Err(Error::Math(tr("Durch 0 kann man nicht teilen")));
            }
            // Wie in Python: abgerundet, der Rest hat das Vorzeichen des Teilers.
            let floor = |a: i128, b: i128| Some(a.checked_div(b)? - (a % b != 0 && (a < 0) != (b < 0)) as i128);
            a = match c {
                '*' => a.with(b, i128::checked_mul, |a, b| a * b),
                '/' => a.with(b, |a, b| (a.checked_rem(b)? == 0).then(|| a / b), |a, b| a / b),
                'd' => a.with(b, floor, |a, b| (a / b).floor()),
                _ => a.with(b, |a, b| a.checked_rem(b)?.checked_add(b)?.checked_rem(b), |a, b| a - b * (a / b).floor()),
            };
        }
        Ok((a, percent))
    }

    fn sign(&mut self) -> Res<(Num, bool)> {
        match self.op() {
            Some('-') => {
                self.i += 1;
                let (n, p) = self.sign()?;
                Ok((Num::int(0).with(n, i128::checked_sub, |_, b| -b), p))
            }
            Some('+') => {
                self.i += 1;
                self.sign()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Res<(Num, bool)> {
        let mut a = self.atom()?;
        if self.op() == Some('^') {
            self.i += 1;
            // Von rechts nach links: 2^3^2 = 2^9
            let b = self.sign()?.0;
            if a.f == 0.0 && b.f < 0.0 {
                return Err(Error::Math(tr("Durch 0 kann man nicht teilen")));
            }
            a = a.with(b, |a, b| a.checked_pow(b.try_into().ok()?), f64::powf);
        }
        // "20%" ist ein Anteil, "20 % 3" der Rest beim Teilen.
        let next = self.t.get(self.i + 1);
        let operand = matches!(next, Some(Tok::Num(_) | Tok::Op('(' | 'r')));
        if self.op() == Some('%') && !operand {
            self.i += 1;
            return Ok((Num::real(a.f / 100.0), true));
        }
        Ok((a, false))
    }

    fn atom(&mut self) -> Res<Num> {
        let t = self.t.get(self.i).copied().ok_or(Error::Syntax)?;
        self.i += 1;
        match t {
            Tok::Num(n) => Ok(n),
            Tok::Op('(') => {
                let n = self.sum()?;
                match self.op() {
                    Some(')') => self.i += 1,
                    // Die letzte Klammer darf beim Tippen noch fehlen.
                    None if self.i == self.t.len() => {}
                    _ => return Err(Error::Syntax),
                }
                Ok(n)
            }
            Tok::Op('r') => {
                let n = self.atom()?;
                if n.f < 0.0 {
                    return Err(Error::Math(tr("Keine Wurzel aus negativen Zahlen")));
                }
                Ok(Num::real(n.f.sqrt()))
            }
            _ => Err(Error::Syntax),
        }
    }
}

fn run(t: Vec<Tok>) -> Res<Num> {
    let mut p = Parser { t, i: 0 };
    let n = p.sum()?;
    if p.i != p.t.len() {
        return Err(Error::Syntax);
    }
    if n.f.is_finite() { Ok(n) } else { Err(Error::Math(tr("Das Ergebnis ist zu groß"))) }
}

/// Zahl oder Rechnung, etwa vor einer Einheit.
pub fn value(s: &str) -> Option<Num> {
    if s.chars().count() > LIMIT { None } else { run(lex(s).ok()?).ok() }
}

/// Ergebnis fuer das Suchfeld. Eine blosse Zahl ist noch keine Rechnung.
pub fn eval(s: &str) -> Res<Num> {
    if s.chars().count() > LIMIT {
        return Err(Error::Syntax);
    }
    let mut t = lex(s)?;
    // Beim Tippen von "12+3*" bleibt das Ergebnis von "12+3" stehen.
    while matches!(t.last(), Some(Tok::Op(c)) if !matches!(c, ')' | '%')) {
        t.pop();
    }
    let hex = s.trim().to_lowercase().starts_with("0x") || s.trim().to_lowercase().starts_with("0b");
    let calc = t.iter().skip(1).any(|t| matches!(t, Tok::Op(c) if !matches!(c, '(' | ')')));
    if !calc && !hex && t.first() != Some(&Tok::Op('r')) {
        return Err(Error::Syntax);
    }
    run(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn show(s: &str) -> String {
        match eval(s) {
            Ok(n) => n.format(12, true),
            Err(Error::Syntax) => "-".into(),
            Err(Error::Math(m)) => m.into(),
        }
    }
    #[test]
    fn results() {
        for (q, want) in [
            ("1+2*3", "7"),
            ("(1+2)*3", "9"),
            ("(1+2", "3"),
            ("12+3*", "15"),
            ("0,1+0,2", "0,3"),
            ("0.1+0.2", "0,3"),
            ("10/4", "2,5"),
            ("10/3", "3,33333333333"),
            ("1/3*3", "1"),
            ("7//2", "3"),
            ("-7//2", "-4"),
            ("7 div 2", "3"),
            ("7,5//2", "3"),
            ("17 % 5", "2"),
            ("17 mod 5", "2"),
            ("-7 % 3", "2"),
            ("7 mod -3", "-2"),
            ("5,5 % 2", "1,5"),
            ("20%", "0,2"),
            ("20% von 150", "30"),
            ("80 + 19%", "95,2"),
            ("100 - 10%", "90"),
            ("200 * 10%", "20"),
            ("2^10", "1.024"),
            ("2**3**2", "512"),
            ("-2^2", "-4"),
            ("2^-1", "0,5"),
            ("2^64", "18.446.744.073.709.551.616"),
            ("3^40+1", "12.157.665.459.056.928.802"),
            ("wurzel(16)", "4"),
            ("Wurzel von 2", "1,41421356237"),
            ("sqrt 9 + 1", "4"),
            ("√2^2", "2"),
            ("3 x 4", "12"),
            ("3 mal 4 plus 1", "13"),
            ("10 geteilt durch 4", "2,5"),
            ("1.234,5*2", "2.469"),
            ("1.000.000/4", "250.000"),
            ("2*pi", "6,28318530718"),
            ("5²", "25"),
            ("0xff", "255"),
            ("0b101+1", "6"),
            ("1e3*2", "2.000"),
            ("3-3", "0"),
            ("0*-1,5", "0"),
            ("1/0", "Durch 0 kann man nicht teilen"),
            ("5 % 0", "Durch 0 kann man nicht teilen"),
            ("wurzel(-1)", "Keine Wurzel aus negativen Zahlen"),
            ("9^9^9", "Das Ergebnis ist zu groß"),
        ] {
            assert_eq!(show(q), want, "Rechnung: {q}");
        }
    }
    #[test]
    fn normal_searches_stay_searches() {
        for q in ["", "7", "2026", "-5", "7-zip", "3d", "c++", "edge", "x", "mod", "von", "22.12.2026", "+", "()", "1 2", ")(", "%"] {
            assert_eq!(eval(q), Err(Error::Syntax), "Suche: {q}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), Err(Error::Syntax));
        let deep = format!("{}1+1", "(".repeat(190));
        assert_eq!(show(&deep), "2");
        // i128-Grenzen duerfen nicht abstuerzen
        for q in ["(-2^126*2)//-1", "(-2^126*2) % -1", "(-2^126*2)/-1", "-(-2^126*2)", "2^127", "2^126*4"] {
            assert_ne!(show(q), "-", "{q}");
        }
    }
    #[test]
    fn english_numbers() {
        crate::lang::set(crate::lang::Lang::En);
        let show = |s: &str| eval(s).map(|n| n.format(12, true));
        for (q, want) in [("1,234*2", "2,468"), ("1,234.5+1", "1,235.5"), ("0,125*2", "0.25"), ("1,5+1", "2.5"), ("10/4", "2.5"), ("1000*1000", "1,000,000"), ("10 divided by 4", "2.5"), ("root of 9 + 1", "4")] {
            assert_eq!(show(q), Ok(want.to_string()), "Rechnung: {q}");
        }
        assert_eq!(eval("1/0"), Err(Error::Math("Cannot divide by 0")));
    }
}
