<div align="center">

<img src="docs/logo.png" width="96" alt="">

# Husch

**Lightweight, native launcher for Windows 11**

Apps, files and commands in just a few keystrokes. Written in Rust, with no WebView, account or telemetry.

[**Download**](https://github.com/speedy1804/husch/releases/latest) · [Features](#features) · [Installation](#installation) · [Security](#security)

<img src="docs/start.png" width="820" alt="The Husch search window with pinned apps and commands">

</div>

## Why Husch

- **Lightweight:** usually around 20 MB of memory in our own measurements, a single file of about 1.4 MB
- **Native:** drawn with Direct2D, DirectWrite and DirectComposition, at home on Windows 11 in light and dark
- **Private:** no networking code of its own, no telemetry, runs without admin rights
- **Fully usable from the keyboard:** Alt+Space opens Husch, Ctrl+K shows what you can do with the selection

## A closer look

<table>
<tr>
<td width="50%" align="center"><b>Actions with Ctrl+K</b><br><br><img src="docs/aktionen.png" alt="List of actions for Excel"></td>
<td width="50%" align="center"><b>Clipboard history</b><br><br><img src="docs/zwischenablage.png" alt="Clipboard history with sample texts"></td>
</tr>
<tr>
<td width="50%" align="center"><b>Light mode</b><br><br><img src="docs/hell.png" alt="The search window in light mode"></td>
<td width="50%" align="center"><b>Settings</b><br><br><img src="docs/einstellungen.png" alt="Settings page with the app actions"></td>
</tr>
</table>

<sub>The screenshots show sample data and the window without transparency.</sub>

## Features

- **Search and launch:** apps, files, folders and Windows settings pages, with your own aliases such as "DC" for Discord
- **App actions:** new Word document, private browser window, ShareX text recognition (OCR), open a folder in VS Code
- **Arrange windows:** center or almost maximize
- **Clipboard history and snippets:** find what you copied, type your own texts with a hotkey
- **Calculator and unit converter** right in the search box
- **Auto Dark Mode:** switches by time of day or position of the sun, wallpaper included
- **Games** from Steam, Epic, GOG, Xbox and more in one place
- **English and German**, picked automatically or in the settings

<details>
<summary><b>All features in detail</b></summary>

<br>

- Search window via hotkey (Alt+Space by default, configurable)
- Search and launch apps from the Start menu and the Store, with frequently used ones at the top
- Commands: center, almost maximize, toggle dark/light mode, settings
- Automatic theme switching by time of day or position of the sun, each with its own wallpaper
- Ctrl+Shift+Enter launches the selected app as administrator (with the usual Windows prompt, Husch itself
  keeps running without admin rights)
- Ctrl+K or a right-click on an entry shows all its actions along with their keys
- "Auto Dark Mode" submenu: switch by position of the sun or at fixed times, wallpaper included.
  "Use current location" (also in the settings) asks the Windows location service once
- Pin up to 5 apps or commands (Ctrl+P) and reorder them (Ctrl+↑/↓)
- Compact mode: starts as just the search box, optionally with pinned entries as icons
- Search window transparency from 0 to 100 %, as the command "Transparency" (with a live preview as you move through the
  steps) or as a slider in the settings
- Corner radius of the search window from square to fully round (0 to 30 px), as the command "Corner radius" or as a slider
  in the settings. Windows only offers square and 8 px, so Husch draws blur, border and shadow itself for all other values
- Accent color just for Husch: eight colors or any hex value like `#3B82F6`, as the command "Accent color" with a live
  preview or in the settings. The default is the accent color of Windows. Colors that would be hard to see are
  lightened or darkened a little
- Kill running apps: type "kill" and a space, then the name (such as "kill discord"), or use the "Kill app" command.
  Enter ends the whole process at once, like "End task" in the Task Manager, so unsaved work is lost. Windows Explorer
  restarts afterwards. The word "kill" can be changed in the settings under "Window management"
- Resizable search window: drag its left, right or bottom edge, use the "Window size" command or type a size in the settings.
  Double-click the edge or run "Reset window size" to get the default back
- Interface in English or German: follows the language of Windows, or pick one in the settings under "General" or with the
  "Language" command. The search understands both languages either way, and numbers follow the chosen one (1,234.5 or 1.234,5)
- Open Windows settings pages directly, such as "Bluetooth", "Display" or "Default apps"
- System commands: lock, sleep, hibernate, restart, shut down, sign out, empty recycle bin, volume.
  Anything that cannot be undone asks for confirmation first
- "Games" page: everything from Steam, Epic, GOG, Ubisoft, EA, Riot, Rockstar, Battle.net, Xbox and Google Play
  Games in one place, optionally with its own hotkey. Ctrl+G treats any app or file as a game or removes it again.
  Husch only reads what the launchers store on the PC
- App actions: new Word document, new Excel spreadsheet or presentation, new or private browser
  window, almost every ShareX function (captures, OCR, QR codes, image and video tools), new email, open a folder in VS Code or in the terminal. Available through the search,
  with Ctrl+K on the app (or on a folder you found) and on the "App actions" page.
  Husch simply starts the app with the right command-line arguments
- Aliases for apps and commands: "DC" then finds Discord. The settings list all apps with a field next to each one,
  in the search window it works with Ctrl+N or on the "Aliases" page
- Snippets (create, edit and delete them in the search window or in the settings): your own texts, such as your email
  address, typed via a hotkey of your choice or through the search. They are stored unencrypted in the settings and in
  the export, so don't use them for passwords. The page shows a preview, how often and when you last used each one
- Clipboard history: find and paste copied texts, links, colors, images and files, optionally with its own hotkey.
  The list is on the left, a preview with details on the right. Ctrl+T filters by type, Ctrl+Up/Down or the mouse wheel
  scrolls long texts.
  At most 200 entries, including 50 images totaling 100 MB, kept for 0 to 90 days, can be turned off.
  For files, Husch only remembers the path, not the contents
- Calculator in the search box: `+ - * /`, `//`, `%` or `mod`, `^`, `sqrt()`, parentheses, percentages.
  Also answers `20% of 100`, `20 of 80 in %`, `20 is 25% of` and `from 80 to 100` (the change in percent).
  The settings page "Calculator" shows clickable examples and a field to try them out
- Dates and times: `days until 24.12.`, `weeks until Easter`, `today + 90 days`, `3 weeks ago`, `15:30 + 2h 45min`,
  `8:15 to 16:45 - 45 min` or `24.12.2026 - 1.3.2026`. Dates are day first (`24.12.`), `2026-12-24` or `Dec 24`
- Number systems: `100 in binary`, `1001 in decimal`, `17 octal in hex` and every other direction
- Unit converter, such as `10 cm to inches` or `20 °C in F`
- Currencies, crypto and stocks: `50 USD in EUR`, `0.5 BTC` or `stock apple` open the current rate on Google in your browser,
  only when you press Enter. Husch itself never fetches rates. Can be turned off on the settings page "Calculator"
- Web search as a fallback: if nothing matches, Enter searches for the text in your default browser, using the search engine
  set there. Can be turned off in the settings under "General". The entry below it searches your files for the same text
- File search with `'` and Space (shortcut configurable): finds files and folders on all fixed drives in milliseconds
  and can stay open for up to 2 minutes after closing. The index refreshes itself daily, or
  immediately with "Rebuild file index"
- Settings window with its own search (just start typing, or Ctrl+F) that jumps straight to the setting you need
- Export and import settings, for example for a second device (without location and wallpapers)
- Tray icon with its own menu (open Husch, switch dark/light mode, GitHub page, version, settings), and autostart (can be turned off)

</details>

## Installation

Download `Husch-Setup.exe` from the [Releases](https://github.com/speedy1804/husch/releases/latest) page and run it. Husch is installed
only for your own user account (`%LOCALAPPDATA%\Programs\Husch`). To update, just run the
new setup file. In the settings, "View latest version" opens the download page in your
browser, Husch itself does not check anything. If the window helper (see below) is missing, the setup installs it as well and
asks for admin rights once. To uninstall, use "Installed apps" in Windows.

The file is not signed with a purchased certificate, so Windows shows a warning the first time you
run it. Setup and app are the same exe: if it is named `Husch-Setup`, it installs itself.

## Building

Requires Rust (MSVC) and the Visual Studio Build Tools with the Windows SDK.

    pwsh tools/build.ps1

Result: `target/release/husch.exe`, a single file with no extra packages. If the
project path is very long, set a short target folder via `CARGO_TARGET_DIR`.

`tools/install.ps1 -Exe <path>` copies it to `%LOCALAPPDATA%\Programs\Husch`.
The first time it starts from there, Husch turns on autostart.

### Window helper

Husch is not allowed to move windows of apps running with admin rights, such as Task Manager.
That is what `husch-fenster.exe` with the Windows "UIAccess" permission is for. It can only center and
almost maximize windows, and exits afterwards. The setup uses `tools/helfer.ps1` and one-time admin rights to place it in the
Program Files folder and signs it with a certificate that is valid only on this PC and whose
private key is deleted immediately. `-Entfernen` (remove) undoes both.

## Security

- Runs without admin rights, even with the window helper. Only the setup needs them once, briefly, to
  install or remove the helper
- Contains no networking code of its own, no telemetry, no updates
- Husch only gets your location from the Windows location service when you press the button (the service may itself
  contact Microsoft) and stores it only on this PC, rounded to about 10 km
- No keyboard hook, hotkeys only via `RegisterHotKey`
- Husch sends snippets to the active window as keyboard input, nothing is read in the process
- The clipboard history is stored encrypted with DPAPI in `%APPDATA%\Husch` (`clips.dat`, images in the `clips` folder), readable only by your own
  Windows account, and is not included in the export. Husch does not remember anything that apps mark as secret (such as
  password managers). It cannot recognize apps that do not set this mark
- Direct dependencies only from Microsoft: `windows` (access to Windows) and
  `windows-numerics` (point and matrix types, already brought in by `windows`)
- App list, icons and launches run in a short-lived helper process
  (`husch.exe --worker`), so that no third-party shell extensions end up in the main process
- Autostart is a task in the Windows Task Scheduler that applies only to your own account and runs without admin rights, so that
  Husch does not have to wait for other startup apps. If the task cannot be created, Husch uses
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` instead. Turning autostart off or uninstalling deletes both
- Settings, usage counters, the file index and a small cache of app and file type icons (`icons-*.dat`) are stored only in
  `%APPDATA%\Husch`. The index contains names, folders and modification dates, no contents
