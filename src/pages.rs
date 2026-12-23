//! Seiten der Windows-Einstellungen. Die Adressen (`ms-settings:`) gehoeren zu Windows 11.
use crate::commands::{Cmd, Command};

const fn page(uri: &'static str, de: &'static str, names: &'static [&'static str], words: &'static str, glyph: char) -> Command {
    Command { cmd: Cmd::Page(uri), id: uri, de, names, words, glyph }
}

pub const ALL: &[Command] = &[
    page("ms-settings:display", "Anzeige", &["Display", "Bildschirm"], "monitor auflösung skalierung helligkeit resolution brightness", '\u{E7F4}'),
    page("ms-settings:display-advanced", "Bildwiederholrate", &["Advanced Display"], "hertz hz erweiterte anzeige monitor refresh rate", '\u{E7F4}'),
    page("ms-settings:display-hdr", "HDR", &[], "anzeige bildschirm farben", '\u{E7F4}'),
    page("ms-settings:nightlight", "Nachtmodus", &["Night Light"], "blaulicht blaulichtfilter bildschirm", '\u{F08C}'),
    page("ms-settings:display-advancedgraphics", "Grafik", &["Graphics"], "gpu grafikkarte leistung", '\u{E7F4}'),
    page("ms-settings:sound", "Sound", &["Ton"], "audio lautsprecher mikrofon kopfhörer ausgabe eingabe speaker", '\u{E767}'),
    page("ms-settings:apps-volume", "Lautstärkemixer", &["Volume Mixer"], "sound ton apps audio", '\u{E767}'),
    page("ms-settings:notifications", "Benachrichtigungen", &["Notifications"], "nicht stören mitteilungen do not disturb", '\u{EA8F}'),
    page("ms-settings:powersleep", "Netzbetrieb und Energie", &["Power"], "energie bildschirm ausschalten standby akku sleep battery", '\u{E7E8}'),
    page("ms-settings:batterysaver", "Akku", &["Battery"], "batterie energiesparmodus energiesparen saver", '\u{E83F}'),
    page("ms-settings:storagesense", "Speicher", &["Storage"], "festplatte speicherplatz ssd aufräumen speicheroptimierung disk", '\u{EDA2}'),
    page("ms-settings:disksandvolumes", "Datenträger und Volumes", &["Disks and Volumes"], "festplatte partition laufwerk ssd", '\u{EDA2}'),
    page("ms-settings:multitasking", "Multitasking", &[], "fenster andocken snap desktops alt tab", '\u{E7C4}'),
    page("ms-settings:project", "Projizieren auf diesen PC", &["Projecting"], "bildschirm übertragen miracast", '\u{EBC6}'),
    page("ms-settings:remotedesktop", "Remotedesktop", &["Remote Desktop"], "fernzugriff rdp", '\u{E8AF}'),
    page("ms-settings:clipboard", "Zwischenablage", &["Clipboard"], "verlauf kopieren einfügen", '\u{F0E3}'),
    page("ms-settings:about", "PC-Info", &["About"], "system info windows version name umbenennen arbeitsspeicher ram", '\u{E946}'),
    page("ms-settings:activation", "Aktivierung", &["Activation"], "windows lizenz product key", '\u{E73E}'),
    page("ms-settings:troubleshoot", "Problembehandlung", &["Troubleshoot"], "fehler hilfe reparieren", '\u{E90F}'),
    page("ms-settings:recovery", "Wiederherstellung", &["Recovery"], "zurücksetzen reset pc bios uefi erweiterter start", '\u{E777}'),
    page("ms-settings:developers", "Für Entwickler", &["For Developers"], "entwicklermodus terminal developer", '\u{EC7A}'),
    page("ms-settings:bluetooth", "Bluetooth und Geräte", &["Bluetooth"], "koppeln kopfhörer verbinden devices", '\u{E702}'),
    page("ms-settings:connecteddevices", "Geräte", &["Devices"], "verbunden hinzufügen maus tastatur", '\u{E772}'),
    page("ms-settings:printers", "Drucker und Scanner", &["Printers"], "drucken scannen", '\u{E749}'),
    page("ms-settings:mousetouchpad", "Maus", &["Mouse"], "mauszeiger geschwindigkeit scrollen taste", '\u{E962}'),
    page("ms-settings:devices-touchpad", "Touchpad", &[], "gesten scrollen trackpad", '\u{EFA5}'),
    page("ms-settings:pen", "Stift und Windows Ink", &["Pen"], "eingabestift tablet", '\u{EDC6}'),
    page("ms-settings:camera", "Kameras", &["Camera"], "webcam", '\u{E722}'),
    page("ms-settings:usb", "USB", &[], "anschluss geräte", '\u{E88E}'),
    page("ms-settings:autoplay", "Automatische Wiedergabe", &["AutoPlay"], "usb stick speicherkarte", '\u{E768}'),
    page("ms-settings:network-status", "Netzwerk und Internet", &["Network"], "verbindung status", '\u{E774}'),
    page("ms-settings:network-wifi", "WLAN", &["Wifi"], "wi-fi wlan funk internet netzwerk", '\u{E701}'),
    page("ms-settings:network-ethernet", "Ethernet", &["LAN"], "kabel netzwerk internet ip adresse dns", '\u{E839}'),
    page("ms-settings:network-vpn", "VPN", &[], "netzwerk verbindung", '\u{E705}'),
    page("ms-settings:network-mobilehotspot", "Mobiler Hotspot", &["Mobile Hotspot"], "tethering internet teilen", '\u{E88A}'),
    page("ms-settings:network-airplanemode", "Flugzeugmodus", &["Airplane Mode"], "flugmodus", '\u{E709}'),
    page("ms-settings:network-proxy", "Proxy", &[], "netzwerk internet", '\u{E774}'),
    page("ms-settings:network-advancedsettings", "Erweiterte Netzwerkeinstellungen", &["Advanced Network"], "netzwerkadapter adapter reset", '\u{E774}'),
    page("ms-settings:datausage", "Datennutzung", &["Data Usage"], "datenverbrauch internet", '\u{E774}'),
    page("ms-settings:personalization", "Personalisierung", &["Personalization"], "design aussehen", '\u{E771}'),
    page("ms-settings:personalization-background", "Hintergrund", &["Background"], "hintergrundbild wallpaper desktop bild", '\u{E771}'),
    page("ms-settings:personalization-colors", "Farben", &["Colors"], "akzentfarbe dunkel hell transparenz dark light mode", '\u{E790}'),
    page("ms-settings:themes", "Designs", &["Themes"], "desktopsymbole theme", '\u{E771}'),
    page("ms-settings:lockscreen", "Sperrbildschirm", &["Lock Screen Settings"], "bildschirmschoner bild screensaver", '\u{EE3F}'),
    page("ms-settings:personalization-start", "Startmenü", &["Start Menu"], "start anordnung", '\u{E8FC}'),
    page("ms-settings:taskbar", "Taskleiste", &["Taskbar"], "symbole ausrichtung ausblenden", '\u{E90E}'),
    page("ms-settings:fonts", "Schriftarten", &["Fonts"], "schrift installieren", '\u{E8D2}'),
    page("ms-settings:installed-apps", "Installierte Apps", &["Installed Apps"], "programme deinstallieren uninstall entfernen", '\u{E71D}'),
    page("ms-settings:defaultapps", "Standard-Apps", &["Default Apps"], "standardbrowser standardprogramme browser dateityp", '\u{E71D}'),
    page("ms-settings:optionalfeatures", "Optionale Features", &["Optional Features"], "windows funktionen", '\u{E71D}'),
    page("ms-settings:startupapps", "Autostart", &["Startup Apps"], "beim start apps hochfahren", '\u{E7B5}'),
    page("ms-settings:yourinfo", "Ihre Infos", &["Your Info"], "konto profilbild microsoft account", '\u{E77B}'),
    page("ms-settings:emailandaccounts", "E-Mail und Konten", &["Email and Accounts"], "konto mail account", '\u{E715}'),
    page("ms-settings:signinoptions", "Anmeldeoptionen", &["Sign-in Options"], "pin passwort fingerabdruck windows hello gesicht password", '\u{E8D7}'),
    page("ms-settings:otherusers", "Andere Benutzer", &["Other Users"], "konto familie hinzufügen", '\u{E716}'),
    page("ms-settings:backup", "Windows-Sicherung", &["Backup"], "sichern onedrive", '\u{E777}'),
    page("ms-settings:dateandtime", "Datum und Uhrzeit", &["Date and Time"], "zeitzone uhr clock", '\u{EC92}'),
    page("ms-settings:regionlanguage", "Sprache und Region", &["Language"], "tastaturlayout anzeigesprache land region", '\u{F2B7}'),
    page("ms-settings:typing", "Eingabe", &["Typing"], "tastatur autokorrektur vorschläge rechtschreibung keyboard", '\u{E765}'),
    page("ms-settings:gaming-gamebar", "Game Bar", &["Xbox Game Bar"], "spiele controller", '\u{E7FC}'),
    page("ms-settings:gaming-gamemode", "Spielemodus", &["Game Mode"], "spiele gaming leistung", '\u{E7FC}'),
    page("ms-settings:gaming-gamedvr", "Spielaufnahmen", &["Captures"], "aufnahme clip aufzeichnen gaming", '\u{E7FC}'),
    page("ms-settings:easeofaccess", "Barrierefreiheit", &["Accessibility"], "bedienungshilfen", '\u{E776}'),
    page("ms-settings:easeofaccess-display", "Textgröße", &["Text Size"], "schriftgröße grösser schrift", '\u{E8D2}'),
    page("ms-settings:easeofaccess-visualeffects", "Visuelle Effekte", &["Visual Effects"], "animationen transparenz scrollleisten", '\u{E7F4}'),
    page("ms-settings:easeofaccess-mousepointer", "Mauszeiger", &["Mouse Pointer"], "cursor grösse farbe zeiger", '\u{E962}'),
    page("ms-settings:easeofaccess-keyboard", "Bildschirmtastatur und Einrastfunktion", &["Sticky Keys"], "tastatur anschlagverzögerung", '\u{E765}'),
    page("ms-settings:privacy", "Datenschutz und Sicherheit", &["Privacy"], "berechtigungen security", '\u{E72E}'),
    page("ms-settings:privacy-location", "Standort", &["Location"], "datenschutz gps ortung berechtigung", '\u{E707}'),
    page("ms-settings:privacy-webcam", "Kamerazugriff", &["Camera Privacy"], "webcam datenschutz berechtigung", '\u{E722}'),
    page("ms-settings:privacy-microphone", "Mikrofonzugriff", &["Microphone Privacy"], "datenschutz berechtigung mikro", '\u{E720}'),
    page("ms-settings:windowsdefender", "Windows-Sicherheit", &["Windows Security"], "defender virenschutz firewall antivirus", '\u{E83D}'),
    page("ms-settings:findmydevice", "Mein Gerät suchen", &["Find My Device"], "verloren orten", '\u{E707}'),
    page("ms-settings:windowsupdate", "Windows Update", &["Updates"], "aktualisieren nach updates suchen", '\u{E895}'),
    page("ms-settings:windowsupdate-history", "Updateverlauf", &["Update History"], "windows installierte updates", '\u{E81C}'),
];

/// Punkte fuer eine Seite. "bluetooth einstellungen" meint dasselbe wie "bluetooth".
pub fn score(c: &Command, q: &str) -> Option<f32> {
    let extra = |w: &str| w.len() > 5 && ["einstellungen", "settings"].iter().any(|x| x.starts_with(&w.to_lowercase()));
    let short: Vec<&str> = q.split_whitespace().filter(|w| !extra(w)).collect();
    let s = if short.is_empty() { c.score(q) } else { c.score(&short.join(" ")) }?;
    // Bei so vielen Seiten passen lose Aehnlichkeiten fast immer irgendwo, die zaehlen nicht.
    Some(s - 4.0).filter(|s| *s >= 25.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_pages() {
        for (q, want) in [
            ("bluetooth", "bluetooth"),
            ("blutooth", "bluetooth"),
            ("bluetooth einstellungen", "bluetooth"),
            ("wlan", "network-wifi"),
            ("maus", "mousetouchpad"),
            ("bildschirm", "display"),
            ("display", "display"),
            ("hertz", "display-advanced"),
            ("standardbrowser", "defaultapps"),
            ("deinstallieren", "installed-apps"),
            ("windows update", "windowsupdate"),
            ("drucker", "printers"),
            ("autostart", "startupapps"),
            ("lautstärkemixer", "apps-volume"),
            ("wallpaper", "personalization-background"),
            ("zeitzone", "dateandtime"),
            ("printers", "printers"),
            ("refresh rate", "display-advanced"),
            ("uninstall", "installed-apps"),
            ("volume mixer", "apps-volume"),
            ("wi-fi", "network-wifi"),
        ] {
            let best = ALL.iter().filter_map(|c| score(c, q).map(|s| (s, c.id))).max_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(best.map(|b| b.1), Some(format!("ms-settings:{want}").as_str()), "Suche: {q}");
        }
        assert!(ALL.iter().all(|c| score(c, "spotify").is_none()));
    }
}
