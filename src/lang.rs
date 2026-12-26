//! Sprache der Oberflaeche. Im Code stehen die deutschen Texte, hier die englischen dazu.
//! `tr("Text")` uebersetzt feste Texte, `say!("deutsch {x}", "english {x}")` solche mit Werten.
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    /// Wie Windows: Deutsch auf einem deutschen Windows, sonst Englisch
    Auto,
    De,
    En,
}

/// Auswahl in den Einstellungen und im Suchfenster. Sprachen heissen ueberall so, wie sie sich selbst nennen.
pub const LANGS: [(Lang, &str, &str); 3] = [(Lang::Auto, "auto", "Automatisch"), (Lang::De, "de", "Deutsch"), (Lang::En, "en", "English")];

#[cfg(not(test))]
mod state {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static EN: AtomicBool = AtomicBool::new(false);
    pub fn get() -> bool {
        EN.load(Relaxed)
    }
    pub fn swap(on: bool) -> bool {
        EN.swap(on, Relaxed)
    }
}
/// Tests laufen gleichzeitig, jeder bekommt deshalb seine eigene Sprache.
#[cfg(test)]
mod state {
    use std::cell::Cell;
    thread_local!(static EN: Cell<bool> = const { Cell::new(false) });
    pub fn get() -> bool {
        EN.get()
    }
    pub fn swap(on: bool) -> bool {
        EN.replace(on)
    }
}

pub fn en() -> bool {
    state::get()
}

/// Stellt die Sprache ein. `true`, wenn sich damit etwas geaendert hat.
pub fn set(l: Lang) -> bool {
    let on = match l {
        // Die unteren 10 Bit sind die Sprache ohne Land, 7 ist Deutsch.
        Lang::Auto => unsafe { GetUserDefaultUILanguage() & 0x3FF != 7 },
        l => l == Lang::En,
    };
    state::swap(on) != on
}

pub fn tr(de: &'static str) -> &'static str {
    if en() { english(de) } else { de }
}

/// Englischer Text, auch fuer die Suche. Ohne Eintrag bleibt es beim deutschen.
pub fn english(de: &'static str) -> &'static str {
    TABLE.iter().find(|x| x.0 == de).map_or(de, |x| x.1)
}

#[macro_export]
macro_rules! say {
    ($de:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::lang::en() { format!($en $(, $a)*) } else { format!($de $(, $a)*) }
    };
}

#[rustfmt::skip]
const TABLE: &[(&str, &str)] = &[
    // Tasten
    ("Strg", "Ctrl"),
    ("Umschalt", "Shift"),
    ("Leertaste", "Space"),
    ("Strg+K", "Ctrl+K"),
    ("Strg+D", "Ctrl+D"),
    ("Strg+E", "Ctrl+E"),
    ("Strg+G", "Ctrl+G"),
    ("Strg+N", "Ctrl+N"),
    ("Strg+P", "Ctrl+P"),
    ("Strg+↵", "Ctrl+↵"),
    ("Strg+↑", "Ctrl+↑"),
    ("Strg+↓", "Ctrl+↓"),
    ("Strg+Umschalt+↵", "Ctrl+Shift+↵"),
    ("Strg+Umschalt+C", "Ctrl+Shift+C"),
    ("Entf", "Del"),
    // Suchfenster
    ("Spiel", "Game"),
    ("Keine Treffer", "No results"),
    ("Kopieren", "Copy"),
    ("Einfügen", "Paste"),
    ("Auswählen", "Select"),
    ("Speichern", "Save"),
    ("Entfernen", "Remove"),
    ("Kürzel eingeben", "Enter alias"),
    ("Ausführen", "Run"),
    ("Spielen", "Play"),
    ("Datei auswählen", "Choose file"),
    ("Übernehmen", "Apply"),
    ("Bild auswählen", "Choose image"),
    ("Standort ermitteln", "Get location"),
    ("Weiter", "Next"),
    ("Öffnen", "Open"),
    ("Kürzel entfernen", "Remove alias"),
    ("Im Explorer zeigen", "Show in File Explorer"),
    ("Ordner öffnen …", "Open folder …"),
    ("Als Administrator ausführen", "Run as administrator"),
    ("Nicht mehr als Spiel behandeln", "Stop treating as a game"),
    ("Als Spiel behandeln", "Treat as a game"),
    ("Kürzel festlegen", "Set alias"),
    ("Pfad kopieren", "Copy path"),
    ("Nicht mehr anpinnen", "Unpin"),
    ("Anpinnen", "Pin"),
    ("Bild entfernen", "Remove image"),
    ("Standort löschen", "Clear location"),
    ("Nur kopieren", "Copy only"),
    ("Löschen", "Delete"),
    ("Bearbeiten", "Edit"),
    ("Nach oben schieben", "Move up"),
    ("Nach unten schieben", "Move down"),
    ("Einen Schritt zurück", "Back one step"),
    ("Abbrechen", "Cancel"),
    ("Eingabe löschen", "Clear input"),
    ("Zurück zur Startseite", "Back to start"),
    ("Husch schließen", "Close Husch"),
    ("Snippets suchen …", "Search snippets …"),
    ("Zwischenablage durchsuchen …", "Search clipboard …"),
    ("Spiele durchsuchen …", "Search games …"),
    ("Programme durchsuchen …", "Search apps …"),
    ("Aktionen durchsuchen …", "Search actions …"),
    ("Dateien und Ordner suchen …", "Search files and folders …"),
    ("Stufe wählen oder Zahl von 0 bis 100 …", "Pick a level or type 0 to 100 …"),
    ("Sprache wählen …", "Choose a language …"),
    ("Apps und Befehle suchen …", "Search apps and commands …"),
    ("Aktionen", "Actions"),
    ("Rechner", "Calculator"),
    ("Ergebnis", "Result"),
    ("Umrechner", "Converter"),
    ("Umrechnung", "Conversion"),
    ("Einstellung", "Setting"),
    ("Befehl", "Command"),
    ("Läuft gerade", "Running"),
    ("Aus", "Off"),
    ("Uhrzeiten", "Times"),
    ("Sonnenauf- und -untergang", "Sunrise and sunset"),
    ("Aktion", "Action"),
    ("Verwalten", "Manage"),
    ("Aktionen nicht mehr zeigen", "Stop showing these actions"),
    ("In den Einstellungen verwalten", "Manage in settings"),
    ("Treffer", "Results"),
    ("Mit Kürzel", "With alias"),
    ("Befehle", "Commands"),
    ("Programme", "Apps"),
    ("Das geht nur bei Programmen und Befehlen", "Only works for apps and commands"),
    ("Mehr als 300 Kürzel gehen nicht", "You can have up to 300 aliases"),
    ("Kürzel, zum Beispiel DC", "Alias, for example DC"),
    ("Kürzel entfernt", "Alias removed"),
    ("Gespeichert", "Saved"),
    ("Bitte erst ein Kürzel eingeben", "Enter an alias first"),
    ("Heute", "Today"),
    ("Gestern", "Yesterday"),
    ("Diese Woche", "This week"),
    ("Diesen Monat", "This month"),
    ("Älter", "Older"),
    ("Farbe", "Color"),
    ("Alle Typen", "All types"),
    ("Nur Text", "Text only"),
    ("Alle Snippets", "All snippets"),
    ("Mit Tasten", "With shortcut"),
    ("Ohne Tasten", "Without shortcut"),
    ("Liste filtern", "Filter list"),
    ("Strg+T", "Ctrl+T"),
    ("Informationen", "Information"),
    ("Datei nicht gefunden", "File not found"),
    ("Zeichen", "Characters"),
    ("Wörter", "Words"),
    ("Eingefügt", "Pasted"),
    ("1-mal", "once"),
    ("Noch nie", "Never"),
    ("Zuletzt eingefügt", "Last pasted"),
    ("Noch nicht benutzt", "Not used yet"),
    ("Typ", "Type"),
    ("Abmessungen", "Dimensions"),
    ("Größe", "Size"),
    ("Ort", "Where"),
    ("Anzahl", "Count"),
    ("Kopiert", "Copied"),
    ("Win+V zurückgeben", "Give Win+V back"),
    ("Win+V übernehmen", "Take over Win+V"),
    ("Der Explorer startet dabei einmal neu", "This restarts Explorer once"),
    ("Ja, Win+V übernehmen", "Yes, take over Win+V"),
    ("Ja, zurückgeben", "Yes, give it back"),
    ("Explorer jetzt neu starten? Offene Ordner schließen sich.", "Restart Explorer now? Open folders will close."),
    ("Win+V öffnet jetzt den Verlauf von Husch.", "Win+V now opens Husch's history."),
    ("Win+V gehört wieder Windows.", "Win+V belongs to Windows again."),
    ("Win+V gilt erst, wenn du dich einmal bei Windows ab- und wieder anmeldest.", "Win+V takes effect once you sign out of Windows and back in."),
    ("Der Explorer startet neu …", "Explorer is restarting …"),
    ("Win+V für diesen Verlauf", "Win+V for this history"),
    ("Statt des Verlaufs von Windows. Der Explorer startet dabei einmal neu", "Instead of the Windows history. This restarts Explorer once"),
    ("Explorer jetzt neu starten?", "Restart Explorer now?"),
    ("Zurückgeben", "Give back"),
    ("Verlauf ausschalten", "Turn off history"),
    ("Danach wird nichts Neues mehr gemerkt", "Nothing new will be remembered"),
    ("Verlauf einschalten", "Turn on history"),
    ("Zurzeit wird nichts Neues gemerkt", "Nothing new is being remembered"),
    ("Ganzen Verlauf löschen", "Clear entire history"),
    ("Tasten und Dauer", "Keys and duration"),
    ("Markiert", "Marked"),
    ("Spiel hinzufügen", "Add game"),
    ("Programm oder Verknüpfung aussuchen", "Choose an app or shortcut"),
    ("Häufig gespielt", "Frequently played"),
    ("Alle Spiele", "All games"),
    ("Das geht nur bei Programmen und Dateien", "Only works for apps and files"),
    ("Ist jetzt bei den Spielen", "Added to games"),
    ("Gilt nicht mehr als Spiel", "No longer a game"),
    ("Es ist kein Fenster offen, in das das kann", "There is no open window to paste into"),
    ("Die Zwischenablage ist gerade belegt, bitte noch einmal", "The clipboard is busy, please try again"),
    ("Ganzen Verlauf löschen?", "Clear entire history?"),
    ("Ja, alles löschen", "Yes, clear all"),
    ("Mehr als 50 Snippets gehen nicht", "You can have up to 50 snippets"),
    ("Schritt 1 von 3: Text", "Step 1 of 3: Text"),
    ("Schritt 2 von 3: Name", "Step 2 of 3: Name"),
    ("Schritt 3 von 3: Tasten", "Step 3 of 3: Keys"),
    ("Text eingeben, zum Beispiel deine E-Mail-Adresse", "Enter text, for example your email address"),
    ("Umschalt+Enter macht eine neue Zeile", "Shift+Enter starts a new line"),
    ("Name zum Wiederfinden, darf leer bleiben", "Name to find it by, can stay empty"),
    ("Tasten behalten", "Keep keys"),
    ("Ohne Tasten speichern", "Save without keys"),
    ("Einfügen geht dann über die Suche", "You can then paste it from the search"),
    ("Jetzt Tasten drücken, zum Beispiel Alt+E", "Press keys now, for example Alt+E"),
    ("Bitte erst einen Text eingeben", "Enter some text first"),
    ("Damit öffnest du Husch. Bitte andere Tasten.", "That opens Husch. Please use other keys."),
    ("Diese Tasten hat schon ein anderes Programm. Bitte andere.", "Another app already uses these keys. Please use others."),
    ("Gelöscht", "Deleted"),
    ("Angepinnt", "Pinned"),
    ("Häufig genutzt", "Frequently used"),
    ("Zeitplan", "Schedule"),
    ("✓  Aktiv", "✓  Active"),
    ("Standort fehlt oder heute kein Wechsel", "No location or no switch today"),
    ("keins, das Bild bleibt wie es ist", "none, the wallpaper stays as it is"),
    ("Hintergrundbilder", "Wallpapers"),
    ("Bild", "Image"),
    ("gespeichert", "saved"),
    ("noch geschätzt nach deiner Region", "still estimated from your region"),
    ("Feste Uhrzeiten", "Fixed times"),
    ("Aktuellen Standort verwenden", "Use current location"),
    ("Uhrzeiten und Standort ändern", "Change times and location"),
    ("Einstellungen", "Settings"),
    ("Hell", "Light"),
    ("Dunkel", "Dark"),
    ("Transparenz des Suchfensters", "Search window transparency"),
    ("Eigener Wert", "Custom value"),
    ("Ecken des Suchfensters", "Search window corners"),
    ("Von eckig bis ganz rund", "From square to fully round"),
    ("Stufe wählen oder Zahl von 0 bis 30 …", "Choose a level or enter 0 to 30 …"),
    ("Eckig", "Square"),
    ("Wie andere Fenster", "Like other windows"),
    ("Sehr rund", "Very round"),
    ("Undurchsichtig", "Opaque"),
    ("Wenig", "Low"),
    ("Standard", "Default"),
    ("Viel", "High"),
    ("Maximal", "Maximum"),
    ("In den Einstellungen einstellen", "Adjust in settings"),
    ("Transparenzeffekte sind in Windows ausgeschaltet", "Transparency effects are turned off in Windows"),
    ("Standort wird ermittelt …", "Getting location …"),
    ("Nicht mehr angepinnt", "Unpinned"),
    ("Höchstens 5 Einträge, bitte erst einen lösen", "5 entries at most, please unpin one first"),
    ("Windows-Einstellungen", "Windows settings"),
    ("Standort gespeichert, Wechsel nach der Sonne ist an", "Location saved, switching with the sun is on"),
    ("Standort ist in den Windows-Einstellungen aus", "Location is turned off in Windows settings"),
    ("Windows konnte den Standort nicht ermitteln", "Windows could not determine the location"),
    ("Einstellungen exportiert.", "Settings exported."),
    ("Die Datei ließ sich nicht schreiben.", "The file could not be written."),
    ("Einstellungen importiert.", "Settings imported."),
    ("Das ist keine Datei mit Husch-Einstellungen.", "This is not a Husch settings file."),
    ("Datei-Index ist fertig aufgebaut.", "The file index is ready."),
    ("Der Datei-Index ließ sich nicht aufbauen.", "The file index could not be built."),
    ("Gibt es nicht mehr: verschoben oder gelöscht", "No longer there: moved or deleted"),
    ("Fenster nicht verschoben", "Window not moved"),
    ("Der Fenster-Helfer wurde von Windows abgelehnt.", "Windows refused the window helper."),
    ("Text nicht eingefügt", "Text not inserted"),
    ("Das Fenster war nicht bereit. Bitte ins Textfeld klicken und noch einmal versuchen.", "The window was not ready. Please click into the text field and try again."),
    ("Windows hat den Befehl abgelehnt oder er ist auf diesem PC ausgeschaltet.", "Windows refused the command or it is turned off on this PC."),
    ("Umschalten fehlgeschlagen", "Switching failed"),
    ("Theme oder Wallpaper ließ sich nicht setzen.", "The theme or wallpaper could not be set."),
    ("Tippe einen Namen, auch mehrere Wörter oder *.pdf", "Type a name, several words or *.pdf"),
    ("Der Datei-Index wird gerade erstellt, das dauert nur einen Moment …", "The file index is being created, this only takes a moment …"),
    ("Sicher?", "Are you sure?"),
    ("Dateien", "Files"),
    ("Ordner", "Folder"),
    ("Datei", "File"),
    ("Pfad kopiert", "Path copied"),
    ("Als Admin nur bei Programmen", "Admin only works for apps"),
    ("Snippet löschen?", "Delete snippet?"),
    ("Ja, löschen", "Yes, delete"),
    ("Der Datei-Index wird neu aufgebaut …", "Rebuilding the file index …"),
    ("Es ist kein Fenster offen, in das der Text kann", "There is no open window to type into"),
    ("Wallpaper nicht gefunden", "Wallpaper not found"),
    ("Bitte in den Einstellungen neu auswählen.", "Please choose it again in the settings."),
    ("Husch  ·  kein Hotkey frei", "Husch  ·  no free hotkey"),
    ("Belegt. Öffnen geht über das Tray-Symbol", "In use. Open Husch from the tray icon"),
    ("Einstellungen lassen sich nicht öffnen", "Settings could not be opened"),
    // Verschiebehinweise
    ("Es ist kein passendes Fenster offen.", "There is no suitable window open."),
    ("Dieses Programm läuft mit Adminrechten. Dafür braucht Husch den Fenster-Helfer.", "This app runs with admin rights. Husch needs the window helper for that."),
    ("Das Fenster gibt es nicht mehr.", "The window no longer exists."),
    ("Das Programm reagiert gerade nicht.", "The app is not responding."),
    ("Das Fenster lässt sich nicht lesen.", "The window could not be read."),
    ("Der Monitor lässt sich nicht lesen.", "The monitor could not be read."),
    ("Windows hat das Verschieben abgelehnt.", "Windows refused to move the window."),
    // Menue
    ("Husch öffnen", "Open Husch"),
    ("Beenden", "Quit"),
    // Einstellungsfenster
    ("Husch – Einstellungen", "Husch – Settings"),
    ("Allgemein", "General"),
    ("Ansicht", "View"),
    ("Dateisuche", "File search"),
    ("Zwischenablage", "Clipboard"),
    ("Spiele", "Games"),
    ("Kürzel", "Aliases"),
    ("Sonne", "Sun"),
    ("Das brauchen andere Programme, etwa zum Kopieren. Nimm Umschalt dazu.", "Other apps need that, for example to copy. Add Shift."),
    ("Alt+F4 schließt in Windows das Fenster. Bitte andere Tasten.", "Alt+F4 closes the window in Windows. Please use other keys."),
    ("Damit schreibt deine Tastatur ein Zeichen wie € oder @. Bitte andere Tasten.", "Your keyboard types a character like € or @ with that. Please use other keys."),
    ("Mehr als 50 Snippets gehen nicht.", "You can have up to 50 snippets."),
    ("Gelöscht. Strg+Z holt das Kürzel zurück.", "Deleted. Ctrl+Z brings the alias back."),
    ("Gelöscht. Strg+Z holt das Snippet zurück.", "Deleted. Ctrl+Z brings the snippet back."),
    ("Im Suchfenster zeigen Strg+K oder ein Rechtsklick auf ein Programm alle seine Aktionen.", "In the search window, Ctrl+K or a right-click on an app shows all its actions."),
    ("Das Kürzel im Suchfenster tippen, dann steht das Programm oben. Dort geht es auch mit Strg+N.", "Type the alias in the search window to put the app on top. You can also set it there with Ctrl+N."),
    ("Gesucht wird in den Namen von Dateien und Ordnern auf allen festen Laufwerken.", "Searches the names of files and folders on all fixed drives."),
    ("Tasten drücken. Entf entfernt die Kombination, Esc bricht ab.", "Press keys. Del removes the shortcut, Esc cancels."),
    ("Rot: Diese Tasten hat schon ein anderes Programm, bitte andere nehmen.", "Red: Another app already uses these keys, please use others."),
    ("Im Suchfenster macht Strg+G aus jeder App oder Datei ein Spiel, oder wieder keins.", "In the search window, Ctrl+G turns any app or file into a game, or back."),
    ("Verschlüsselt auf diesem PC, von Dateien nur der Pfad. Als geheim Markiertes wird nicht gemerkt.", "Encrypted on this PC, only the path for files. Content marked as secret is not remembered."),
    ("Umschalt+Enter macht eine neue Zeile. Bitte keine Passwörter speichern.", "Shift+Enter starts a new line. Please do not store passwords."),
    ("Bitte Breiten- und Längengrad eintragen, z. B. 52,5 und 13,4. Bleibt nur auf diesem PC.", "Please enter latitude and longitude, e.g. 52.5 and 13.4. Stays on this PC only."),
    (" Geschätzt, genauer mit „Standort holen“.", " Estimated, “Get location” is more precise."),
    ("Kein automatischer Wechsel. Die Bilder gelten auch beim Umschalten per Befehl.", "No automatic switching. The wallpapers also apply when you switch by command."),
    ("Noch nichts selbst markiert", "Nothing marked by you yet"),
    ("Wird aufgebaut …", "Building …"),
    ("Neu aufbauen", "Rebuild"),
    ("Noch keiner vorhanden", "None yet"),
    ("Suche …", "Searching …"),
    ("Standort holen", "Get location"),
    ("Tastenkombination, gilt überall in Windows", "Keyboard shortcut, works anywhere in Windows"),
    ("Mit Windows starten", "Start with Windows"),
    ("Wartet dann unsichtbar neben der Uhr", "Then waits out of sight next to the clock"),
    ("Größe bei „Fast maximieren“", "Size for “Almost maximize”"),
    ("In Prozent des Bildschirms, 50 bis 100", "In percent of the screen, 50 to 100"),
    ("Einstellungen übertragen", "Transfer settings"),
    ("Als Datei, zum Beispiel für ein zweites Gerät", "As a file, for example for a second device"),
    ("Automatisch nimmt die Sprache von Windows", "Automatic uses the language of Windows"),
    ("Automatisch", "Automatic"),
    ("Fenstermanagement", "Window management"),
    ("Rechner-Beispiele", "Calculator examples"),
    ("Husch auf GitHub", "Husch on GitHub"),
    ("Rechner ausprobieren", "Try the calculator"),
    ("Rechnung eintippen …", "Type a calculation …"),
    ("Oder unten ein Beispiel anklicken", "Or click an example below"),
    ("Ergebnis kopiert.", "Result copied."),
    ("Das alles geht direkt im Suchfenster, dort kopiert Enter das Ergebnis. Kurse öffnet erst Enter, im Browser bei Google.", "All of this works right in the search window, where Enter copies the result. Rates open in the browser on Google."),
    ("Grundrechnen", "Basics"),
    ("Prozent", "Percent"),
    ("Zahlensysteme", "Number systems"),
    ("Binär", "Binary"),
    ("Oktal", "Octal"),
    ("Dezimal", "Decimal"),
    ("Hexadezimal", "Hexadecimal"),
    ("Einheiten", "Units"),
    ("Kein Treffer in Husch", "No match in Husch"),
    ("Im Web suchen", "Search the web"),
    ("Im Web suchen, wenn nichts passt", "Search the web when nothing matches"),
    ("Mit deinem Standardbrowser und dessen Suchmaschine", "Uses your default browser and its search engine"),
    ("Kurse im Browser", "Rates in the browser"),
    ("Kurse", "Rates"),
    ("Im Browser öffnen", "Open in browser"),
    ("Aktueller Kurs im Browser", "Current rate in the browser"),
    ("Enter öffnet den Kurs im Browser", "Enter opens the rate in the browser"),
    ("Programm beenden", "Kill app"),
    ("Welches Programm beenden?", "Which app do you want to quit?"),
    ("Offene Programme", "Open apps"),
    ("Im Hintergrund", "In the background"),
    ("Wird beendet …", "Quitting …"),
    ("Ist beendet", "The app has quit"),
    ("Explorer neu gestartet", "Explorer restarted"),
    ("Startet danach neu, mit der Taskleiste", "Restarts afterwards, along with the taskbar"),
    ("Das Programm lässt sich nicht beenden", "The app cannot be ended"),
    ("Windows lässt es nicht zu, das Programm hat mehr Rechte als Husch", "Windows does not allow it, the app has more rights than Husch"),
    ("Laufende Programme werden gesucht …", "Looking for running apps …"),
    ("Programm nicht beendet", "App not quit"),
    ("Kürzel zum Beenden von Programmen", "Shortcut for quitting apps"),
    ("Im Suchfeld eintippen, dann Leertaste und den Namen", "Type it in the search box, then a space and the name"),
    ("Fenstergröße", "Window size"),
    ("Fenstergröße zurücksetzen", "Reset window size"),
    ("Größe des Suchfensters", "Search window size"),
    ("Breite × Höhe, oder einfach am Rand ziehen", "Width × height, or just drag the edge"),
    ("Größe wählen oder eingeben, z. B. 900 x 600 …", "Choose a size or type one, such as 900 x 600 …"),
    ("Klein", "Small"),
    ("Groß", "Large"),
    ("Sehr groß", "Extra large"),
    ("Einstellung suchen …", "Search settings …"),
    ("Suchergebnisse", "Search results"),
    ("Enter öffnet die Einstellung, Esc leert die Suche.", "Enter opens the setting, Esc clears the search."),
    ("Kürzel für Programme", "Aliases for apps"),
    ("Fenstermodus", "Window mode"),
    ("Ansicht beim Öffnen von Husch", "View when opening Husch"),
    ("Favoriten im Kompakt-Modus", "Favorites in compact mode"),
    ("Angepinntes als Symbole im Suchfeld", "Pinned entries as icons in the search box"),
    ("Wie weit der Hintergrund durchscheint", "How much the background shows through"),
    ("In Windows sind Transparenzeffekte ausgeschaltet", "Transparency effects are turned off in Windows"),
    ("Nach dem Schließen im Untermenü bleiben", "Stay in the submenu after closing"),
    ("Sekunden, höchstens 120. Bei 0 immer zur Startseite", "Seconds, 120 at most. 0 always returns to the start"),
    ("Kürzel für die Dateisuche", "Prefix for file search"),
    ("Im Suchfeld eintippen, 1 bis 5 Zeichen", "Type it in the search box, 1 to 5 characters"),
    ("Dateisuche sofort öffnen", "Open file search immediately"),
    ("Datei-Index", "File index"),
    ("Kopiertes merken", "Remember what you copy"),
    ("Öffnen: „Zwischenablage“ ins Suchfeld tippen", "To open, type “Clipboard” in the search box"),
    ("Verlauf direkt öffnen", "Open history directly"),
    ("Eigene Tastenkombination, zum Beispiel Alt+V", "Its own keyboard shortcut, for example Alt+V"),
    ("Aufbewahren", "Keep for"),
    ("In Tagen, höchstens 90. Bei 0 nur, bis Husch beendet wird", "In days, 90 at most. 0 keeps it only until Husch quits"),
    ("Verlauf löschen", "Clear history"),
    ("Entfernt sofort alles, was Husch sich gemerkt hat", "Immediately removes everything Husch has remembered"),
    ("Spiele automatisch erkennen", "Detect games automatically"),
    ("Spieleliste öffnen", "Open the list of games"),
    ("Eigene Tastenkombination für die ganze Liste, zum Beispiel Alt+G", "Its own shortcut for the whole list, for example Alt+G"),
    ("Für alles, was Husch nicht von allein findet", "For anything Husch does not find by itself"),
    ("Eigene Markierungen", "Your own marks"),
    ("Auf diesem PC nicht gefunden", "Not found on this PC"),
    ("Noch keine Snippets", "No snippets yet"),
    ("Zum Beispiel deine E-Mail-Adresse, die ein Hotkey überall eintippt", "For example your email address, typed anywhere by a hotkey"),
    ("Tasten", "Keys"),
    ("Programme werden geladen …", "Loading apps …"),
    ("Automatischer Wechsel", "Automatic switching"),
    ("Zwischen Dark und Light Mode", "Between dark and light mode"),
    ("Breite", "Latitude"),
    ("Länge", "Longitude"),
    ("Hell ab", "Light from"),
    ("Dunkel ab", "Dark from"),
    ("Hintergrundbild hell", "Light wallpaper"),
    ("Hintergrundbild dunkel", "Dark wallpaper"),
    ("Tasten drücken …", "Press keys …"),
    ("Tasten festlegen", "Set keys"),
    ("Kompakt", "Compact"),
    ("Erweitert", "Expanded"),
    ("Zurücksetzen", "Reset"),
    ("Wirklich alles löschen?", "Really clear all?"),
    ("Wirklich zurücksetzen?", "Really reset?"),
    ("Datei auswählen …", "Choose file …"),
    ("Exportieren", "Export"),
    ("Importieren", "Import"),
    ("Neueste Version ansehen", "View latest version"),
    ("Bild auswählen …", "Choose image …"),
    ("Der Standort ist in Windows aus, siehe Windows-Einstellungen unter Datenschutz und Sicherheit.", "Location is turned off in Windows, see Windows settings under Privacy & security."),
    ("Windows konnte den Standort nicht ermitteln.", "Windows could not determine the location."),
    ("Es gilt wieder nur, was Husch von allein erkennt.", "Only what Husch detects by itself counts again."),
    ("Verlauf gelöscht.", "History cleared."),
    // Rechner, Verlauf, Zeit
    ("Durch 0 kann man nicht teilen", "Cannot divide by 0"),
    ("Keine Wurzel aus negativen Zahlen", "No square root of negative numbers"),
    ("Das Ergebnis ist zu groß", "The result is too large"),
    ("gerade eben", "just now"),
    ("vor 1 Tag", "1 day ago"),
    // Rueckfragen
    ("Wirklich abmelden?", "Really sign out?"),
    ("Ja, abmelden", "Yes, sign out"),
    ("Wirklich neu starten?", "Really restart?"),
    ("Ja, neu starten", "Yes, restart"),
    ("Wirklich herunterfahren?", "Really shut down?"),
    ("Ja, herunterfahren", "Yes, shut down"),
    ("Papierkorb endgültig leeren?", "Permanently empty the recycle bin?"),
    ("Ja, endgültig leeren", "Yes, empty it"),
    // Dialoge
    ("Husch-Einstellungen.ini", "Husch settings.ini"),
    ("Ordner auswählen", "Choose folder"),
    ("Spiel auswählen", "Choose game"),
    ("Programme und Verknüpfungen", "Apps and shortcuts"),
    ("Hintergrundbild auswählen", "Choose wallpaper"),
    ("Bilder", "Images"),
    ("Das lässt sich nicht als Administrator starten.", "This cannot be run as administrator."),
    // Setup
    ("Für Fenster mit Adminrechten wie den Task-Manager kommt ein kleiner Helfer dazu. Dafür fragt Windows gleich einmal nach deiner Erlaubnis.", "A small helper is added for windows with admin rights such as Task Manager. Windows will ask for your permission once."),
    ("Husch aktualisieren?", "Update Husch?"),
    ("Aktualisieren", "Update"),
    ("Husch installieren?", "Install Husch?"),
    ("Installieren", "Install"),
    ("Husch mit Windows starten", "Start Husch with Windows"),
    ("Der Helfer für Fenster mit Adminrechten fehlt noch. Alles andere geht. Zum Nachholen das Setup noch einmal starten.", "The helper for windows with admin rights is still missing. Everything else works. Run the setup again to add it."),
    ("Husch ist aktualisiert", "Husch has been updated"),
    ("Husch ist installiert", "Husch has been installed"),
    ("Das hat nicht geklappt", "That did not work"),
    (" Für den Fenster-Helfer fragt Windows dabei einmal nach deiner Erlaubnis.", " Windows will ask for your permission once because of the window helper."),
    ("Auch meine Einstellungen löschen", "Also delete my settings"),
    ("Husch entfernen?", "Remove Husch?"),
    ("Danke fürs Ausprobieren.", "Thanks for trying it out."),
    ("Der Fenster-Helfer ist noch da. Zum Entfernen Husch noch einmal installieren, wieder entfernen und dabei die Windows-Abfrage bestätigen.", "The window helper is still there. To remove it, install Husch again, remove it once more and confirm the Windows prompt."),
    ("Husch ist entfernt", "Husch has been removed"),
    ("Husch läuft noch. Bitte beende es und versuche es noch einmal.", "Husch is still running. Please quit it and try again."),
    ("Schlanker Launcher", "Lightweight launcher"),
    ("Was macht der Helfer?", "What does the helper do?"),
    ("Weniger anzeigen", "Show less"),
    // Befehle
    ("Zentrieren", "Center window"),
    ("Fast maximieren", "Almost maximize"),
    ("Dark/Light Mode umschalten", "Toggle dark/light mode"),
    ("Transparenz", "Transparency"),
    ("Eckenradius", "Corner radius"),
    ("Akzentfarbe", "Accent color"),
    ("Von Windows", "From Windows"),
    ("Farbe wählen oder eingeben, z. B. #3B82F6 …", "Choose a color or enter one, e.g. #3B82F6 …"),
    ("Eigene Farbe", "Custom color"),
    ("Blau", "Blue"),
    ("Violett", "Purple"),
    ("Rot", "Red"),
    ("Gelb", "Yellow"),
    ("Grün", "Green"),
    ("Grau", "Gray"),
    ("Sprache", "Language"),
    ("Aktionen für Programme", "App actions"),
    ("Dateien suchen", "Search files"),
    ("Datei-Index neu aufbauen", "Rebuild file index"),
    ("Zwischenablage-Verlauf", "Clipboard history"),
    ("Neues Snippet", "New snippet"),
    ("Husch-Einstellungen", "Husch settings"),
    ("Husch-Einstellungen exportieren", "Export Husch settings"),
    ("Husch-Einstellungen importieren", "Import Husch settings"),
    ("Husch beenden", "Quit Husch"),
    ("Sperren", "Lock"),
    ("Energie sparen", "Sleep"),
    ("Ruhezustand", "Hibernate"),
    ("Neu starten", "Restart"),
    ("Herunterfahren", "Shut down"),
    ("Abmelden", "Sign out"),
    ("Papierkorb leeren", "Empty recycle bin"),
    ("Ton an/aus", "Mute/unmute"),
    ("Lauter", "Volume up"),
    ("Leiser", "Volume down"),
    // Aktionen der Programme
    ("Word, Excel und PowerPoint", "Word, Excel and PowerPoint"),
    ("Neues Dokument, neue Tabelle, neue Präsentation", "New document, new spreadsheet, new presentation"),
    ("Neues Fenster und neues privates Fenster", "New window and new private window"),
    ("Neues Fenster, Ordner und Dateien öffnen", "New window, open folders and files"),
    ("Bildschirm, Video und GIF aufnehmen, Farbe aufnehmen", "Capture the screen, record video and GIF, pick a color"),
    ("Neue E-Mail, neuer Termin", "New email, new appointment"),
    ("Neues Fenster, Ordner im Terminal öffnen", "New window, open a folder in the terminal"),
    ("Neues Word-Dokument", "New Word document"),
    ("Neues Dokument", "New document"),
    ("Neue Excel-Tabelle", "New Excel spreadsheet"),
    ("Neue Tabelle", "New spreadsheet"),
    ("Neue PowerPoint-Präsentation", "New PowerPoint presentation"),
    ("Neue Präsentation", "New presentation"),
    ("{}: Neues Fenster", "{}: New window"),
    ("Neues Fenster", "New window"),
    ("{}: Neues privates Fenster", "{}: New private window"),
    ("Neues privates Fenster", "New private window"),
    ("VS Code: Neues Fenster", "VS Code: New window"),
    ("VS Code: Ordner öffnen", "VS Code: Open folder"),
    ("In VS Code öffnen", "Open in VS Code"),
    ("ShareX: Bereich aufnehmen", "ShareX: Capture region"),
    ("Bereich aufnehmen", "Capture region"),
    ("ShareX: Aktives Fenster aufnehmen", "ShareX: Capture active window"),
    ("Aktives Fenster aufnehmen", "Capture active window"),
    ("ShareX: Ganzen Bildschirm aufnehmen", "ShareX: Capture entire screen"),
    ("Ganzen Bildschirm aufnehmen", "Capture entire screen"),
    ("ShareX: Video aufnehmen", "ShareX: Record video"),
    ("Video aufnehmen", "Record video"),
    ("ShareX: GIF aufnehmen", "ShareX: Record GIF"),
    ("GIF aufnehmen", "Record GIF"),
    ("ShareX: Farbe vom Bildschirm aufnehmen", "ShareX: Pick color from screen"),
    ("Farbe vom Bildschirm aufnehmen", "Pick color from screen"),
    ("{}: Neue E-Mail", "{}: New email"),
    ("Neue E-Mail", "New email"),
    ("{}: Neuer Termin", "{}: New appointment"),
    ("Neuer Termin", "New appointment"),
    ("{}: Ordner öffnen", "{}: Open folder"),
    ("Im Terminal öffnen", "Open in terminal"),
    // Einheiten
    ("Zoll", "inches"),
    ("Fuß", "feet"),
    ("Yard", "yards"),
    ("Meilen", "miles"),
    ("Seemeilen", "nautical miles"),
    ("Pfund (lb)", "pounds (lb)"),
    ("Unzen", "ounces"),
    ("Gallonen (US)", "gallons (US)"),
    ("Quadratfuß", "square feet"),
    ("Sekunden", "seconds"),
    ("Minuten", "minutes"),
    ("Stunden", "hours"),
    ("Tage", "days"),
    ("Wochen", "weeks"),
    ("Jahre (365 Tage)", "years (365 days)"),
    ("Knoten", "knots"),
    ("PS", "PS (metric hp)"),
    // Seiten der Windows-Einstellungen
    ("Anzeige", "Display"),
    ("Bildwiederholrate", "Refresh rate"),
    ("Nachtmodus", "Night light"),
    ("Grafik", "Graphics"),
    ("Lautstärkemixer", "Volume mixer"),
    ("Benachrichtigungen", "Notifications"),
    ("Netzbetrieb und Energie", "Power"),
    ("Akku", "Battery"),
    ("Speicher", "Storage"),
    ("Datenträger und Volumes", "Disks & volumes"),
    ("Projizieren auf diesen PC", "Projecting to this PC"),
    ("Remotedesktop", "Remote Desktop"),
    ("PC-Info", "About this PC"),
    ("Aktivierung", "Activation"),
    ("Problembehandlung", "Troubleshoot"),
    ("Wiederherstellung", "Recovery"),
    ("Für Entwickler", "For developers"),
    ("Bluetooth und Geräte", "Bluetooth & devices"),
    ("Geräte", "Devices"),
    ("Drucker und Scanner", "Printers & scanners"),
    ("Maus", "Mouse"),
    ("Stift und Windows Ink", "Pen & Windows Ink"),
    ("Kameras", "Cameras"),
    ("Automatische Wiedergabe", "AutoPlay"),
    ("Netzwerk und Internet", "Network & internet"),
    ("WLAN", "Wi-Fi"),
    ("Mobiler Hotspot", "Mobile hotspot"),
    ("Flugzeugmodus", "Airplane mode"),
    ("Erweiterte Netzwerkeinstellungen", "Advanced network settings"),
    ("Datennutzung", "Data usage"),
    ("Personalisierung", "Personalization"),
    ("Hintergrund", "Background"),
    ("Farben", "Colors"),
    ("Designs", "Themes"),
    ("Sperrbildschirm", "Lock screen"),
    ("Startmenü", "Start menu"),
    ("Taskleiste", "Taskbar"),
    ("Schriftarten", "Fonts"),
    ("Installierte Apps", "Installed apps"),
    ("Standard-Apps", "Default apps"),
    ("Optionale Features", "Optional features"),
    ("Autostart", "Startup apps"),
    ("Ihre Infos", "Your info"),
    ("E-Mail und Konten", "Email & accounts"),
    ("Anmeldeoptionen", "Sign-in options"),
    ("Andere Benutzer", "Other users"),
    ("Windows-Sicherung", "Windows Backup"),
    ("Datum und Uhrzeit", "Date & time"),
    ("Sprache und Region", "Language & region"),
    ("Eingabe", "Typing"),
    ("Spielemodus", "Game Mode"),
    ("Spielaufnahmen", "Captures"),
    ("Barrierefreiheit", "Accessibility"),
    ("Textgröße", "Text size"),
    ("Visuelle Effekte", "Visual effects"),
    ("Mauszeiger", "Mouse pointer"),
    ("Bildschirmtastatur und Einrastfunktion", "On-screen keyboard & Sticky Keys"),
    ("Datenschutz und Sicherheit", "Privacy & security"),
    ("Standort", "Location"),
    ("Kamerazugriff", "Camera access"),
    ("Mikrofonzugriff", "Microphone access"),
    ("Windows-Sicherheit", "Windows Security"),
    ("Mein Gerät suchen", "Find my device"),
    ("Updateverlauf", "Update history"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{actions, commands, menu, settings, units};

    /// Texte, die in beiden Sprachen gleich sind
    const SAME: &[&str] = &[
        "Pink", "Orange", "Auto Dark Mode", "Browser", "VS Code", "ShareX", "Outlook", "Terminal", "Text", "Link", "System", "Apps", "App", "Name", "Esc", "Snippets",
        "Version", "Links", "GitHub", "HDR", "Sound", "Multitasking", "Touchpad", "USB", "Ethernet", "VPN", "Proxy", "Game Bar", "Windows Update", "Dark Mode", "Dark/Light Mode",
        "nm", "µm", "mm", "cm", "dm", "m", "km", "mg", "g", "kg", "t", "°C", "°F", "K", "ml", "cl", "dl", "l", "cm³", "m³", "Pints (US)", "Cups (US)",
        "mm²", "cm²", "m²", "km²", "ha", "Acres", "ms", "km/h", "m/s", "mph", "Bit", "Byte", "kB", "MB", "GB", "TB", "KiB", "MiB", "GiB", "TiB",
        "kbit", "Mbit", "Gbit", "J", "kJ", "cal", "kcal", "Wh", "kWh", "W", "kW", "hp", "Pa", "hPa", "bar", "psi", "Deutsch", "English",
    ];

    fn known(s: &str) -> bool {
        SAME.contains(&s) || TABLE.iter().any(|x| x.0 == s)
    }

    /// Jeder Text im Code hat eine Uebersetzung.
    #[test]
    fn everything_is_translated() {
        let mut missing = Vec::new();
        let mut used: Vec<String> = Vec::new();
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten() {
            if f.path().extension().is_none_or(|e| e != "rs") || f.file_name() == "lang.rs" {
                continue;
            }
            let code = std::fs::read_to_string(f.path()).unwrap();
            for part in code.split("tr(\"").skip(1) {
                let end = part.match_indices('"').find(|(i, _)| !part[..*i].ends_with('\\')).unwrap().0;
                used.push(part[..end].into());
            }
        }
        let cmds = commands::all().map(|c| c.de);
        let acts = actions::all_texts();
        let langs = LANGS.iter().map(|l| l.2);
        used.extend(cmds.chain(acts).chain(langs).chain(settings::all_texts()).chain(menu::all_texts()).chain(units::all_texts()).map(String::from));
        used.push(crate::launcher::GAME.into());
        used.extend(crate::theme::COLORS.map(|c| c.0.to_string()));
        used.extend(crate::clips::FILTERS.map(String::from));
        used.extend(crate::snippets::FILTERS.map(String::from));
        used.extend(crate::window::TEXTS.map(String::from));
        for s in &used {
            if !known(s) && !missing.contains(s) {
                missing.push(s.clone());
            }
        }
        assert!(missing.is_empty(), "ohne Uebersetzung: {missing:#?}");
        // Umgekehrt soll sich nichts ansammeln, was niemand mehr braucht.
        let old: Vec<_> = TABLE.iter().filter(|x| !used.iter().any(|u| u == x.0) && x.0.len() < 200).collect();
        assert!(old.is_empty(), "unbenutzt: {old:#?}");
    }

    #[test]
    fn table_is_clean() {
        for (i, (de, en)) in TABLE.iter().enumerate() {
            assert!(!TABLE[..i].iter().any(|x| x.0 == *de), "doppelt: {de}");
            assert!(!en.is_empty() && de != en && !en.contains(['ä', 'ö', 'ü', 'Ä', 'Ö', 'Ü', 'ß', '„']), "{en}");
            for s in ["Strg", "Umschalt", "Leertaste", "Entf"] {
                assert!(!en.contains(s), "{en}");
            }
        }
    }

    #[test]
    fn switches() {
        assert_eq!(tr("Kopieren"), "Kopieren");
        assert!(set(Lang::En) && !set(Lang::En));
        let n = 3;
        assert_eq!((tr("Kopieren"), say!("{n} Zeilen", "{n} lines")), ("Copy", "3 lines".into()));
        assert!(set(Lang::De));
        assert_eq!(tr("Kopieren"), "Kopieren");
    }
}
