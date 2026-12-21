# Husch

Schlanker, nativer Launcher für Windows 11, geschrieben in Rust. Die Oberfläche
nutzt Direct2D, DirectWrite und DirectComposition, ohne WebView oder Framework.

**Stand: in Entwicklung.**

## Bauen

Benötigt Rust (MSVC) und die Visual Studio Build Tools mit Windows SDK.

    cargo build --release

Ergebnis: `target/release/husch.exe`, eine einzelne Datei ohne Zusatzpakete.

## Sicherheit

- läuft ohne Adminrechte
- enthält keinen eigenen Netzwerkcode, keine Telemetrie, keine Updates
- kein Keyboard-Hook, Hotkeys nur über `RegisterHotKey`
- einzige direkte Abhängigkeit: die `windows`-Crate von Microsoft
- Einstellungen und Nutzungszähler liegen nur in `%APPDATA%\Husch`

## Geplant

- eigene Hotkeys für einzelne Befehle
