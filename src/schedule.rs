//! Wann ist es hell, wann dunkel? Alles wird lokal berechnet, ohne Internet.
//!
//! Statt zu fragen "ist es jetzt Zeit?", wird der letzte faellige Wechsel gesucht.
//! Wurde er noch nicht ausgefuehrt, wird er nachgeholt, egal ob der PC
//! ausgeschaltet war oder schlief.
use crate::{lang::tr, say};
use crate::config::{Auto, Config};
use windows::Win32::{
    Foundation::SYSTEMTIME,
    Globalization::{GEO_LATITUDE, GEO_LONGITUDE, GEOCLASS_NATION, GetGeoInfoW, GetUserGeoID},
    System::Time::{SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime},
};

const DAY: i64 = 86400;

/// Ein Wechsel: Zeitpunkt (Unix-Sekunden) und ob es danach dunkel ist.
pub type Change = (i64, bool);

pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

fn to_system(t: i64) -> SYSTEMTIME {
    let (y, m, d) = civil(t.div_euclid(DAY));
    let s = t.rem_euclid(DAY);
    SYSTEMTIME {
        wYear: y as u16,
        wMonth: m as u16,
        wDay: d as u16,
        wHour: (s / 3600) as u16,
        wMinute: (s / 60 % 60) as u16,
        wSecond: (s % 60) as u16,
        ..Default::default()
    }
}

fn from_system(s: &SYSTEMTIME) -> i64 {
    days(s.wYear as i64, s.wMonth as i64, s.wDay as i64) * DAY
        + s.wHour as i64 * 3600
        + s.wMinute as i64 * 60
        + s.wSecond as i64
}

/// Ortszeit <-> UTC macht Windows, damit die Sommerzeit stimmt.
pub fn utc_to_local(t: i64) -> i64 {
    let mut l = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTime(None, &to_system(t), &mut l) } {
        Ok(()) => from_system(&l),
        Err(_) => t,
    }
}
fn local_to_utc(t: i64) -> i64 {
    let mut u = SYSTEMTIME::default();
    match unsafe { TzSpecificLocalTimeToSystemTime(None, &to_system(t), &mut u) } {
        Ok(()) => from_system(&u),
        Err(_) => t,
    }
}

/// Sonnenauf- und -untergang (UTC) nach den Formeln der NOAA, auf etwa eine Minute genau.
/// `Err(true)` = Polarnacht, `Err(false)` = Mitternachtssonne.
fn sun(day: i64, lat: f64, lon: f64) -> Result<(i64, i64), bool> {
    let event = |rise: bool| {
        let mut t = 0.5 - lon / 360.0;
        for _ in 0..3 {
            let c = (day as f64 + t - 10957.5) / 36525.0;
            let l = (280.46646 + c * (36000.76983 + c * 0.0003032)).rem_euclid(360.0).to_radians();
            let m = (357.52911 + c * (35999.05029 - 0.0001537 * c)).to_radians();
            let e = 0.016708634 - c * 0.000042037;
            let center = m.sin() * (1.914602 - c * 0.004817) + (2.0 * m).sin() * 0.019993 + (3.0 * m).sin() * 0.000289;
            let om = (125.04 - 1934.136 * c).to_radians();
            let long = l + (center - 0.00569 - 0.00478 * om.sin()).to_radians();
            let eps = (23.439291 - 0.0130042 * c + 0.00256 * om.cos()).to_radians();
            let dec = (eps.sin() * long.sin()).asin();
            let y = (eps / 2.0).tan().powi(2);
            let eq = 4.0
                * (y * (2.0 * l).sin() - 2.0 * e * m.sin() + 4.0 * e * y * m.sin() * (2.0 * l).cos()
                    - 0.5 * y * y * (4.0 * l).sin()
                    - 1.25 * e * e * (2.0 * m).sin())
                .to_degrees();
            let la = lat.to_radians();
            let cos = (90.833f64.to_radians().cos() - la.sin() * dec.sin()) / (la.cos() * dec.cos());
            if cos > 1.0 {
                return Err(true);
            }
            if cos < -1.0 {
                return Err(false);
            }
            let ha = cos.acos().to_degrees();
            t = (720.0 - 4.0 * (lon + if rise { ha } else { -ha }) - eq) / 1440.0;
        }
        Ok(day * DAY + (t * DAY as f64).round() as i64)
    };
    Ok((event(true)?, event(false)?))
}

/// Eigene Koordinaten, sonst die Mitte des Landes, das in Windows als Region steht.
/// Die Liste der Laender liegt in Windows selbst, dafuer braucht es kein Internet.
fn place(c: &Config) -> Option<(f64, f64)> {
    c.lat.zip(c.lon).or_else(region)
}

fn region() -> Option<(f64, f64)> {
    let get = |kind| unsafe {
        let mut b = [0u16; 32];
        let n = GetGeoInfoW(GetUserGeoID(GEOCLASS_NATION), kind, Some(&mut b), 0);
        let s = String::from_utf16_lossy(b.get(..(n as usize).checked_sub(1)?)?);
        s.replace(',', ".").parse::<f64>().ok()
    };
    let (lat, lon) = (get(GEO_LATITUDE)?, get(GEO_LONGITUDE)?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0 && (lat, lon) != (0.0, 0.0)).then_some((lat, lon))
}

/// Heutiger Sonnenauf- und -untergang in Ortszeit, zum Anzeigen.
pub fn sun_today(c: &Config) -> Option<(String, String)> {
    let (lat, lon) = place(c)?;
    let (rise, set) = sun(utc_to_local(now()).div_euclid(DAY), lat, lon).ok()?;
    Some((clock(rise), clock(set)))
}

fn changes(c: &Config, now: i64) -> Vec<Change> {
    let mut v = Vec::new();
    match c.auto {
        Auto::Off => {}
        Auto::Times if c.light_at == c.dark_at => {}
        Auto::Times => {
            let today = utc_to_local(now).div_euclid(DAY);
            for d in today - 2..=today + 2 {
                v.push((local_to_utc(d * DAY + c.light_at as i64 * 60), false));
                v.push((local_to_utc(d * DAY + c.dark_at as i64 * 60), true));
            }
        }
        Auto::Sun => {
            if let Some((lat, lon)) = place(c) {
                let today = now.div_euclid(DAY);
                for d in today - 2..=today + 2 {
                    match sun(d, lat, lon) {
                        Ok((rise, set)) => v.extend([(rise, false), (set, true)]),
                        Err(night) => v.push((d * DAY, night)),
                    }
                }
            }
        }
    }
    v.sort();
    v
}

/// Letzter faelliger und naechster Wechsel.
pub fn around(c: &Config, now: i64) -> (Option<Change>, Option<Change>) {
    let v = changes(c, now);
    (v.iter().rev().find(|x| x.0 <= now).copied(), v.iter().find(|x| x.0 > now).copied())
}

/// Uhrzeit in Ortszeit, zum Anzeigen.
pub fn clock(t: i64) -> String {
    crate::config::format_time((utc_to_local(t).rem_euclid(DAY) / 60) as u32)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Abschnitt fuer etwas von frueher: heute, gestern, diese Woche ...
pub fn section(at: i64, now: i64) -> &'static str {
    span(utc_to_local(at), utc_to_local(now))
}

/// Beides in Ortszeit
fn span(at: i64, now: i64) -> &'static str {
    let (day, today) = (at.div_euclid(DAY), now.div_euclid(DAY));
    // Der 1.1.1970 war ein Donnerstag, die Woche beginnt am Montag.
    let week = |d: i64| (d + 3).div_euclid(7);
    let month = |d: i64| (civil(d).0, civil(d).1);
    match today - day {
        ..=0 => tr("Heute"),
        1 => tr("Gestern"),
        _ if week(day) == week(today) => tr("Diese Woche"),
        _ if month(day) == month(today) => tr("Diesen Monat"),
        _ => tr("Älter"),
    }
}

/// Zeitpunkt zum Lesen: "Heute um 11:45:31" oder "24.12.2026 um 11:45"
pub fn when(at: i64, now: i64) -> String {
    let l = utc_to_local(at);
    let (day, s) = (l.div_euclid(DAY), l.rem_euclid(DAY));
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    match utc_to_local(now).div_euclid(DAY) - day {
        0 => say!("Heute um {h:02}:{m:02}:{s:02}", "Today at {h:02}:{m:02}:{s:02}"),
        1 => say!("Gestern um {h:02}:{m:02}", "Yesterday at {h:02}:{m:02}"),
        _ => {
            let (y, mo, d) = civil(day);
            say!("{d:02}.{mo:02}.{y} um {h:02}:{m:02}", "{y}-{mo:02}-{d:02} at {h:02}:{m:02}")
        }
    }
}

/// Wie lange etwas her ist, in Sekunden
pub fn ago(s: i64) -> String {
    const DAY: i64 = 86400;
    match s {
        ..60 => tr("gerade eben").into(),
        60..3600 => say!("vor {} Min.", "{} min ago", s / 60),
        3600..DAY => say!("vor {} Std.", "{} h ago", s / 3600),
        _ if s < 2 * DAY => tr("vor 1 Tag").into(),
        _ => say!("vor {} Tagen", "{} days ago", s / DAY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sections() {
        // Samstag, 26.12.2026, 10 Uhr
        let now = days(2026, 12, 26) * DAY + 36000;
        let at = |m, d| span(days(2026, m, d) * DAY + 80000, now);
        assert_eq!((at(12, 26), at(12, 25), at(12, 21)), ("Heute", "Gestern", "Diese Woche"));
        assert_eq!((at(12, 20), at(12, 1), at(11, 30)), ("Diesen Monat", "Diesen Monat", "Älter"));
    }
    #[test]
    fn country_replaces_missing_coordinates() {
        let mut c = Config { auto: Auto::Sun, ..Config::default() };
        // Auf Rechnern ohne eingestellte Region gibt es keinen Ersatz.
        if region().is_some() {
            assert!(around(&c, now()).1.is_some());
        }
        (c.lat, c.lon) = (Some(52.5), Some(13.4));
        assert_eq!(place(&c), Some((52.5, 13.4)));
    }
    fn at(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
        days(y, m, d) * DAY + h * 3600 + min * 60
    }
    #[test]
    fn dates() {
        assert_eq!(days(1970, 1, 1), 0);
        for d in [0, 59, 11016, 19782, 20808, -1] {
            let (y, m, t) = civil(d);
            assert_eq!(days(y, m, t), d);
        }
        assert_eq!(civil(days(2024, 2, 29)), (2024, 2, 29));
    }
    #[test]
    fn sun_matches_almanac() {
        // Oeffentliche Almanachwerte grosser Staedte (UTC), Toleranz 3 Minuten
        for (day, lat, lon, rise, set) in [
            (days(2024, 6, 21), 52.52, 13.405, at(2024, 6, 21, 2, 43), at(2024, 6, 21, 19, 33)),
            (days(2024, 12, 21), 52.52, 13.405, at(2024, 12, 21, 7, 15), at(2024, 12, 21, 14, 54)),
            (days(2024, 3, 20), 0.0, 0.0, at(2024, 3, 20, 6, 4), at(2024, 3, 20, 18, 11)),
        ] {
            let (r, s) = sun(day, lat, lon).unwrap();
            assert!((r - rise).abs() < 180, "Aufgang {} s daneben", r - rise);
            assert!((s - set).abs() < 180, "Untergang {} s daneben", s - set);
        }
        assert_eq!(sun(days(2024, 12, 21), 78.0, 15.0), Err(true));
        assert_eq!(sun(days(2024, 6, 21), 78.0, 15.0), Err(false));
    }
    #[test]
    fn catches_up() {
        let c = Config { auto: Auto::Times, light_at: 7 * 60, dark_at: 19 * 60, ..Default::default() };
        let base = local_to_utc(days(2026, 1, 15) * DAY);
        let (last, next) = around(&c, base + 12 * 3600);
        assert_eq!(last, Some((base + 7 * 3600, false)));
        assert_eq!(next, Some((base + 19 * 3600, true)));
        // kurz nach Mitternacht gilt noch der Wechsel vom Vorabend
        assert_eq!(around(&c, base + 60).0, Some((base - 5 * 3600, true)));
        // Sommerzeit: der Wechsel bleibt in Ortszeit bei 7 Uhr
        let summer = local_to_utc(days(2026, 7, 15) * DAY + 12 * 3600);
        assert_eq!(utc_to_local(around(&c, summer).0.unwrap().0).rem_euclid(DAY), 7 * 3600);
        assert_eq!(around(&Config::default(), base), (None, None));
        for lat in [-90.0, 90.0] {
            let c = Config { auto: Auto::Sun, lat: Some(lat), lon: Some(180.0), ..Default::default() };
            assert!(around(&c, base).0.is_some());
        }
    }
}
