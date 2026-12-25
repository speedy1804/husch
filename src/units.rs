//! Umrechner fuer feste Einheiten. Waehrungen fehlen mit Absicht: Kurse gibt es nur im Internet.
use crate::{calc, search::normalize};

struct Unit {
    /// Anzeige, zum Beispiel "cm"
    label: &'static str,
    /// Alle Schreibweisen, klein und ohne Umlaute
    names: &'static [&'static str],
    factor: f64,
    /// Nur fuer Temperaturen: Basis = Wert * factor + shift
    shift: f64,
}

const fn u(label: &'static str, factor: f64, names: &'static [&'static str]) -> Unit {
    Unit { label, names, factor, shift: 0.0 }
}

struct Group {
    units: &'static [Unit],
    /// Vorschlaege, solange noch kein Ziel dasteht
    usual: &'static [&'static str],
}

const GROUPS: &[Group] = &[
    Group {
        usual: &["m", "cm", "km", "Zoll", "Fuß"],
        units: &[
            u("nm", 1e-9, &["nm", "nanometer"]),
            u("µm", 1e-6, &["µm", "um", "mikrometer", "micrometer"]),
            u("mm", 1e-3, &["mm", "millimeter", "millimeters"]),
            u("cm", 1e-2, &["cm", "zentimeter", "centimeter", "centimeters"]),
            u("dm", 1e-1, &["dm", "dezimeter", "decimeter", "decimeters"]),
            u("m", 1.0, &["m", "meter", "metern", "meters"]),
            u("km", 1e3, &["km", "kilometer", "kilometern", "kilometers"]),
            u("Zoll", 0.0254, &["zoll", "in", "inch", "inches", "\""]),
            u("Fuß", 0.3048, &["fuss", "ft", "foot", "feet"]),
            u("Yard", 0.9144, &["yard", "yards", "yd"]),
            u("Meilen", 1609.344, &["meilen", "meile", "mi", "mile", "miles"]),
            u("Seemeilen", 1852.0, &["seemeilen", "seemeile", "sm", "nmi", "nautical miles", "nautical mile"]),
        ],
    },
    Group {
        usual: &["g", "kg", "Pfund (lb)", "Unzen"],
        units: &[
            u("mg", 1e-6, &["mg", "milligramm", "milligram", "milligrams"]),
            u("g", 1e-3, &["g", "gramm", "gram", "grams"]),
            u("kg", 1.0, &["kg", "kilo", "kilos", "kilogramm", "kilogram", "kilograms"]),
            u("t", 1e3, &["t", "tonne", "tonnen", "tons", "tonnes"]),
            u("Pfund (lb)", 0.45359237, &["pfund", "lb", "lbs", "pound", "pounds"]),
            u("Unzen", 0.028349523125, &["unzen", "unze", "oz", "ounce", "ounces"]),
        ],
    },
    Group {
        usual: &["°C", "°F", "K"],
        units: &[
            Unit { label: "°C", names: &["°c", "c", "celsius", "grad celsius", "grad"], factor: 1.0, shift: 273.15 },
            Unit {
                label: "°F",
                names: &["°f", "f", "fahrenheit", "grad fahrenheit"],
                factor: 5.0 / 9.0,
                shift: 273.15 - 160.0 / 9.0,
            },
            Unit { label: "K", names: &["k", "kelvin"], factor: 1.0, shift: 0.0 },
        ],
    },
    Group {
        usual: &["ml", "l", "m³", "Gallonen (US)"],
        units: &[
            u("ml", 1e-3, &["ml", "milliliter", "milliliters"]),
            u("cl", 1e-2, &["cl", "zentiliter", "centiliters"]),
            u("dl", 1e-1, &["dl", "deziliter", "deciliters"]),
            u("l", 1.0, &["l", "liter", "litern", "liters", "litre"]),
            u("cm³", 1e-3, &["cm³", "cm3", "kubikzentimeter", "ccm", "cubic centimeters"]),
            u("m³", 1e3, &["m³", "m3", "kubikmeter", "cbm", "cubic meters"]),
            u("Gallonen (US)", 3.785411784, &["gallonen", "gallone", "gal", "gallon", "gallons"]),
            u("Pints (US)", 0.473176473, &["pint", "pints", "pt"]),
            u("Cups (US)", 0.2365882365, &["cups", "cup"]),
        ],
    },
    Group {
        usual: &["m²", "km²", "ha", "Quadratfuß"],
        units: &[
            u("mm²", 1e-6, &["mm²", "mm2", "quadratmillimeter"]),
            u("cm²", 1e-4, &["cm²", "cm2", "qcm", "quadratzentimeter", "square centimeters"]),
            u("m²", 1.0, &["m²", "m2", "qm", "quadratmeter", "square meters"]),
            u("km²", 1e6, &["km²", "km2", "qkm", "quadratkilometer", "square kilometers"]),
            u("ha", 1e4, &["ha", "hektar", "hectares"]),
            u("Acres", 4046.8564224, &["acres", "acre"]),
            u("Quadratfuß", 0.09290304, &["quadratfuss", "square feet", "sqft", "ft²", "ft2"]),
        ],
    },
    Group {
        usual: &["Sekunden", "Minuten", "Stunden", "Tage", "Wochen"],
        units: &[
            u("ms", 1e-3, &["ms", "millisekunden", "millisekunde", "milliseconds"]),
            u("Sekunden", 1.0, &["sekunden", "sekunde", "s", "sek", "sec", "seconds", "second"]),
            u("Minuten", 60.0, &["minuten", "minute", "min", "minutes"]),
            u("Stunden", 3600.0, &["stunden", "stunde", "h", "std", "hours", "hour"]),
            u("Tage", 86400.0, &["tage", "tag", "tagen", "d", "days", "day"]),
            u("Wochen", 604800.0, &["wochen", "woche", "weeks", "week"]),
            u("Jahre (365 Tage)", 31536000.0, &["jahre", "jahr", "jahren", "years", "year"]),
        ],
    },
    Group {
        usual: &["km/h", "m/s", "mph", "Knoten"],
        units: &[
            u("km/h", 1.0 / 3.6, &["km/h", "kmh", "kph"]),
            u("m/s", 1.0, &["m/s"]),
            u("mph", 0.44704, &["mph"]),
            u("Knoten", 1852.0 / 3600.0, &["knoten", "kn", "knots"]),
        ],
    },
    Group {
        usual: &["MB", "GB", "MiB", "GiB"],
        units: &[
            u("Bit", 0.125, &["bit", "bits"]),
            u("Byte", 1.0, &["byte", "bytes", "b"]),
            u("kB", 1e3, &["kb", "kilobyte"]),
            u("MB", 1e6, &["mb", "megabyte"]),
            u("GB", 1e9, &["gb", "gigabyte"]),
            u("TB", 1e12, &["tb", "terabyte"]),
            u("KiB", 1024.0, &["kib"]),
            u("MiB", 1048576.0, &["mib"]),
            u("GiB", 1073741824.0, &["gib"]),
            u("TiB", 1099511627776.0, &["tib"]),
            u("kbit", 125.0, &["kbit"]),
            u("Mbit", 125e3, &["mbit"]),
            u("Gbit", 125e6, &["gbit"]),
        ],
    },
    Group {
        usual: &["kJ", "kcal", "kWh"],
        units: &[
            u("J", 1.0, &["j", "joule"]),
            u("kJ", 1e3, &["kj", "kilojoule"]),
            u("cal", 4.184, &["cal"]),
            u("kcal", 4184.0, &["kcal", "kalorien", "kilokalorien", "calories"]),
            u("Wh", 3600.0, &["wh", "wattstunden"]),
            u("kWh", 3.6e6, &["kwh", "kilowattstunden"]),
        ],
    },
    Group {
        usual: &["W", "kW", "PS"],
        units: &[
            u("W", 1.0, &["w", "watt"]),
            u("kW", 1e3, &["kw", "kilowatt"]),
            u("PS", 735.49875, &["ps", "pferdestarken"]),
            u("hp", 745.6998715822702, &["hp", "horsepower"]),
        ],
    },
    Group {
        usual: &["bar", "hPa", "psi"],
        units: &[
            u("Pa", 1.0, &["pa", "pascal"]),
            u("hPa", 100.0, &["hpa", "mbar"]),
            u("bar", 1e5, &["bar"]),
            u("psi", 6894.757293168, &["psi"]),
        ],
    },
];

#[cfg(test)]
pub fn all_texts() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().flat_map(|g| g.units).map(|u| u.label)
}

pub struct Hit {
    pub value: calc::Num,
    pub unit: &'static str,
}

fn find(name: &str) -> Option<(&'static Group, &'static Unit)> {
    let n: String = normalize(name).into_iter().map(|c| if c == 'μ' { 'µ' } else { c }).collect();
    GROUPS.iter().find_map(|g| g.units.iter().find(|u| u.names.contains(&n.as_str())).map(|u| (g, u)))
}

/// "10 cm" oder "2*3 cm": der laengste Rest, der eine Einheit ist, davor eine Zahl oder Rechnung.
fn amount(s: &str) -> Option<(f64, &'static Group, &'static Unit)> {
    s.char_indices().skip(1).find_map(|(i, _)| {
        let (g, u) = find(s[i..].trim())?;
        Some((calc::value(&s[..i])?.f, g, u))
    })
}

/// Liefert die Treffer und ob ein Ziel genannt wurde ("10 cm in m").
pub fn convert(s: &str) -> Option<(Vec<Hit>, bool)> {
    let s = s.trim();
    if s.chars().count() > 80 || !s.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let s = s.replace("->", " → ").replace('=', " = ");
    let words: Vec<&str> = s.split_whitespace().collect();
    let link = |w: &&str| matches!(w.to_lowercase().as_str(), "in" | "into" | "nach" | "zu" | "als" | "to" | "→" | "=");
    let hit = |v: f64, from: &Unit, to: &'static Unit| {
        let base = v * from.factor + from.shift;
        // Rundungsreste wie 0,30000000000000004 fallen beim Anzeigen weg.
        Hit { value: calc::Num::real((base - to.shift) / to.factor), unit: crate::lang::tr(to.label) }
    };
    // Das letzte Bindewort zaehlt, denn "in" ist auch die Abkuerzung fuer Zoll.
    if let Some(p) = words.iter().rposition(link)
        && let target = words[p + 1..].join(" ")
        && !target.is_empty()
        && let Some((v, g, from)) = amount(&words[..p].join(" "))
    {
        let exact = find(&target).map(|t| t.1).filter(|t| g.units.iter().any(|u| std::ptr::eq(u, *t)));
        let n: String = normalize(&target).into_iter().collect();
        let to = exact.or_else(|| g.units.iter().find(|u| n.len() > 1 && u.names.iter().any(|x| x.starts_with(&n))))?;
        return Some((vec![hit(v, from, to)], true));
    }
    let bare = amount(&s).or_else(|| amount(&words.split_last().filter(|l| link(l.0))?.1.join(" ")));
    let (v, g, from) = bare?;
    let to = g.usual.iter().filter(|l| **l != from.label).filter_map(|l| g.units.iter().find(|u| u.label == *l));
    Some((to.take(4).map(|t| hit(v, from, t)).collect(), false))
}

/// Antwort wie im Suchfenster, dort die oberste: Anzeige und Zahl zum Kopieren, oder warum es nicht geht.
pub fn answer(s: &str) -> Option<Result<(String, String), &'static str>> {
    if let Some((h, _)) = crate::dates::find(s) {
        return Some(Ok((h.short, h.copy)));
    }
    calc::answer(s).or_else(|| crate::bases::convert(s)?.0.into_iter().next().map(|h| Ok((h.text, h.copy)))).or_else(|| {
        let h = convert(s)?.0.into_iter().next()?;
        Some(Ok((format!("{} {}", h.value.format(10, true), h.unit), h.value.format(10, false))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn show(s: &str) -> String {
        let Some((v, _)) = convert(s) else { return "-".into() };
        v.iter().map(|h| format!("{} {}", h.value.format(10, true), h.unit)).collect::<Vec<_>>().join("; ")
    }
    #[test]
    fn conversions() {
        for (q, want) in [
            ("10 cm in m", "0,1 m"),
            ("10cm in m", "0,1 m"),
            ("1,5 m nach cm", "150 cm"),
            ("5 km to miles", "3,106855961 Meilen"),
            ("5 in in cm", "12,7 cm"),
            ("6 fuß in m", "1,8288 m"),
            ("10 cm in zo", "3,937007874 Zoll"),
            ("2*3 cm -> mm", "60 mm"),
            ("100 km/h in m/s", "27,77777778 m/s"),
            ("20 °C in F", "68 °F"),
            ("-40 f in c", "-40 °C"),
            ("0 grad celsius in kelvin", "273,15 K"),
            ("1 TB in GiB", "931,3225746 GiB"),
            ("100 mbit in mb", "12,5 MB"),
            ("90 min in stunden", "1,5 Stunden"),
            ("1 Jahr in Tagen", "365 Tage"),
            ("150 ps in kw", "110,3248125 kW"),
            ("2 kg in g", "2.000 g"),
            ("50 m² in cm2", "500.000 cm²"),
            ("3 µm in nm", "3.000 nm"),
            ("30 c", "86 °F; 303,15 K"),
            ("5 in", "0,127 m; 12,7 cm; 0,000127 km; 0,4166666667 Fuß"),
            ("2 l in", "2.000 ml; 0,002 m³; 0,5283441047 Gallonen (US)"),
        ] {
            assert_eq!(show(q), want, "Umrechnung: {q}");
        }
        for q in ["10 cm in kg", "10 euro in dollar", "cm in m", "7-zip", "2026", "in", "10", "photoshop 2026", "ä1ö in m"] {
            assert_eq!(show(q), "-", "Suche: {q}");
        }
    }
    #[test]
    fn table_is_consistent() {
        let mut seen = std::collections::HashSet::new();
        for g in GROUPS {
            assert!(g.usual.iter().all(|l| g.units.iter().any(|u| u.label == *l)));
            for n in g.units.iter().flat_map(|u| u.names) {
                assert!(seen.insert(n), "doppelt: {n}");
                assert_eq!(normalize(n).into_iter().collect::<String>(), *n, "nicht normalisiert");
            }
        }
    }
    #[test]
    fn english() {
        crate::lang::set(crate::lang::Lang::En);
        for (q, want) in [("10 cm to inches", "3.937007874 inches"), ("6 feet in cm", "182.88 cm"), ("5 nautical miles in km", "9.26 km"), ("2 kilograms to pounds", "4.409245244 pounds (lb)"), ("1,500 m into km", "1.5 km"), ("90 minutes in hours", "1.5 hours")] {
            assert_eq!(show(q), want, "Umrechnung: {q}");
        }
    }
}
