# Husch

Schlanker, nativer Launcher für Windows 11, geschrieben in Rust. Die Oberfläche
nutzt Direct2D, DirectWrite und DirectComposition, ohne WebView oder Framework.

## Funktionen

- Suchfenster per Hotkey (Standard Alt+Leertaste, änderbar)
- Apps aus Startmenü und Store suchen und starten, häufig genutzte oben
- Befehle: Zentrieren, Fast maximieren, Dark/Light Mode umschalten, Einstellungen
- automatischer Theme-Wechsel nach Uhrzeit oder Sonnenstand, je mit Hintergrundbild
- Strg+Umschalt+Enter startet das ausgewählte Programm als Administrator (mit der üblichen
  Windows-Abfrage, Husch selbst läuft weiter ohne Adminrechte)
- Strg+K zeigt alle Aktionen zum ausgewählten Eintrag mit ihren Tasten
- Untermenü „Auto Dark Mode“: nach Sonnenstand oder festen Uhrzeiten wechseln, samt Hintergrundbild.
  „Aktuellen Standort verwenden“ (auch in den Einstellungen) fragt einmalig den Standortdienst von Windows
- Bis zu 5 Apps oder Befehle anpinnen (Strg+P) und sortieren (Strg+↑/↓)
- Kompakt-Modus: startet nur als Suchfeld, auf Wunsch mit Angepinntem als Symbolen
- Transparenz des Suchfensters von 0 bis 100 %, als Befehl „Transparenz“ (mit Vorschau beim Durchgehen) oder als Regler in den Einstellungen
- Befehle auch mit englischen Namen suchen, etwa „Center“ oder „Almost Maximize“
- Seiten der Windows-Einstellungen direkt öffnen, etwa „Bluetooth“, „Bildschirm“ oder „Standardbrowser“
- Systembefehle: Sperren, Energie sparen, Ruhezustand, Neu starten, Herunterfahren, Abmelden, Papierkorb leeren,
  Lautstärke. Was sich nicht zurücknehmen lässt, fragt vorher nach
- Seite „Spiele“: alles aus Steam, Epic, GOG, Ubisoft, EA, Riot, Rockstar, Battle.net, Xbox und Google Play Games an einem
  Ort, auf Wunsch mit eigenem Hotkey. Strg+G behandelt jede App oder Datei als Spiel oder nimmt sie wieder heraus.
  Husch liest dafür nur, was die Launcher auf dem PC ablegen
- Aktionen für Programme: „Neues Word-Dokument“, neue Excel-Tabelle oder Präsentation, neues oder privates
  Browserfenster, Aufnahmen mit ShareX, neue E-Mail, Ordner in VS Code oder im Terminal öffnen. Zu finden über die
  Suche, mit Strg+K auf dem Programm (oder einem gefundenen Ordner) und auf der Seite „Aktionen für Programme“.
  Husch startet dafür nur das Programm mit passenden Startangaben
- Kürzel für Programme und Befehle: „DC“ findet dann Discord. In den Einstellungen stehen alle Programme mit einem Feld
  dahinter, im Suchfenster geht es mit Strg+N oder auf der Seite „Kürzel“
- Textbausteine (anlegen, ändern und löschen im Suchfenster oder in den Einstellungen): eigene Texte wie die E-Mail-Adresse, je mit frei wählbarem Hotkey oder über die Suche eintippen.
  Sie stehen unverschlüsselt in den Einstellungen und im Export, sind also nichts für Passwörter
- Zwischenablage-Verlauf: kopierte Texte, Bilder (mit Vorschau) und Dateien wiederfinden und einfügen, auf Wunsch
  mit eigenem Hotkey. Höchstens 200 Einträge, davon 50 Bilder mit zusammen 100 MB, Aufbewahrung 0 bis 90 Tage,
  abschaltbar. Von Dateien merkt sich Husch nur den Pfad, nicht den Inhalt
- Taschenrechner im Suchfeld: `+ - * /`, `//`, `%` oder `mod`, `^`, `wurzel()`, Klammern, Prozent
- Umrechner, etwa `10 cm in Zoll` oder `20 °C in F` (keine Währungen, dafür wäre Internet nötig)
- Dateisuche mit `'` und Leertaste (Kürzel änderbar): findet Dateien und Ordner aller festen Laufwerke in Millisekunden
  und bleibt nach dem Schließen auf Wunsch bis zu 2 Minuten offen. Der Index erneuert sich täglich von allein oder
  sofort mit „Datei-Index neu aufbauen“
- Einstellungen exportieren und importieren, etwa für ein zweites Gerät (ohne Standort und Hintergrundbilder)
- Tray-Symbol mit eigenem Menü und Autostart (abschaltbar)

## Installieren

`Husch-Setup.exe` von der Seite „Releases“ laden und starten. Husch landet nur im eigenen
Benutzerkonto (`%LOCALAPPDATA%\Programs\Husch`). Zum Aktualisieren einfach die
neue Setup-Datei starten. In den Einstellungen öffnet „Neueste Version ansehen“ die Download-Seite im
Browser, Husch selbst prüft nichts. Fehlt der Fenster-Helfer (siehe unten), richtet das Setup ihn mit ein und
fragt dafür einmal nach Adminrechten. Entfernen geht in Windows unter „Installierte Apps“.

Die Datei ist nicht mit einem gekauften Zertifikat unterschrieben, deshalb warnt Windows beim
ersten Start. Setup und Programm sind dieselbe Exe: heißt sie `Husch-Setup`, richtet sie sich ein.

## Bauen

Benötigt Rust (MSVC) und die Visual Studio Build Tools mit Windows SDK.

    pwsh tools/build.ps1

Ergebnis: `target/release/husch.exe`, eine einzelne Datei ohne Zusatzpakete. Ist der
Projektpfad sehr lang, hilft ein kurzer Zielordner über `CARGO_TARGET_DIR`.

`tools/install.ps1 -Exe <Pfad>` kopiert sie nach `%LOCALAPPDATA%\Programs\Husch`.
Beim ersten Start von dort schaltet Husch den Autostart ein.

### Fenster-Helfer

Fenster von Programmen mit Adminrechten, etwa den Task-Manager, darf Husch nicht verschieben.
Dafür gibt es `husch-fenster.exe` mit der Windows-Erlaubnis „UIAccess“. Er kann nur zentrieren und
fast maximieren und endet danach. Das Setup legt ihn über `tools/helfer.ps1` mit einmaligen Adminrechten in den
Programmordner und unterschreibt ihn mit einem Zertifikat, das nur auf diesem PC gilt und dessen
geheimer Schlüssel sofort gelöscht wird. `-Entfernen` macht beides rückgängig.

## Sicherheit

- läuft ohne Adminrechte, auch mit dem Fenster-Helfer. Nur das Setup braucht sie einmal kurz, um den
  Helfer einzurichten oder zu entfernen
- enthält keinen eigenen Netzwerkcode, keine Telemetrie, keine Updates
- den Standort holt Husch nur auf Knopfdruck vom Standortdienst von Windows (der dafür selbst
  Microsoft fragen kann) und speichert ihn nur auf diesem PC, auf rund 10 km gerundet
- kein Keyboard-Hook, Hotkeys nur über `RegisterHotKey`
- Textbausteine schickt Husch als Tastatureingabe an das aktive Fenster, mitgelesen wird dabei nichts
- der Zwischenablage-Verlauf liegt mit DPAPI verschlüsselt in `%APPDATA%\Husch` (`clips.dat`, Bilder im Ordner `clips`), lesbar nur für das eigene
  Windows-Konto, und kommt nicht in den Export. Was Programme als geheim markieren (etwa Passwort-Manager), merkt
  sich Husch nicht. Programme ohne diese Markierung kann es nicht erkennen
- direkte Abhängigkeiten nur von Microsoft: `windows` (Zugriff auf Windows) und
  `windows-numerics` (Punkt- und Matrixtypen, von `windows` ohnehin mitgebracht)
- App-Liste, Symbole und Starts laufen in einem kurzlebigen Hilfsprozess
  (`husch.exe --worker`), damit keine fremden Shell-Erweiterungen im Hauptprogramm landen
- Autostart steht in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
- Einstellungen, Nutzungszähler und Datei-Index liegen nur in `%APPDATA%\Husch`. Der Index
  enthält Namen, Ordner und Änderungsdatum, keine Inhalte

## Geplant

- eigene Hotkeys für einzelne Befehle
