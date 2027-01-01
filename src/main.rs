//! Husch: schlanker Launcher fuer Windows 11.
#![windows_subsystem = "windows"]

mod actions;
mod anim;
mod apps;
mod autostart;
mod bar;
mod bases;
mod calc;
mod clips;
mod commands;
mod config;
mod dates;
mod edit;
mod gfx;
mod files;
mod games;
mod index;
mod lang;
mod launcher;
mod menu;
mod names;
mod pages;
mod pictures;
mod pins;
mod quotes;
mod running;
mod schedule;
mod search;
mod settings;
mod setup;
mod shape;
mod snippets;
mod stock;
mod store;
mod system;
mod theme;
mod units;
mod web;
mod tray;
mod window;

use clips::{Clips, Kind};
use commands::Cmd;
use config::{Auto, Config};
use games::{Marks, OWN};
use lang::{Lang, tr};
use launcher::{Action, Acts, Detail, Extra, Fact, GAME, Games, Item, Launcher, Log, Names, Next, Plan, Texts, Yes};
use menu::{Entry, Menu, Pick};
use pins::{Change, Pins};
use files::Files;
use search::Usage;
use settings::{Reply, Settings, Tab, hotkey_name};
use std::{
    cell::RefCell,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};
use theme::Theme;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::DwmFlush,
        System::{Com::*, DataExchange::*, LibraryLoader::*, Threading::CreateMutexW},
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

const CLASS: PCWSTR = w!("HuschLauncher");
const M_TRAY: u32 = WM_APP + 1;
const M_HIDE: u32 = WM_APP + 2;
const M_THEME: u32 = WM_APP + 3;
const M_OPEN: u32 = WM_APP + 4;
const M_WORK: u32 = WM_APP + 5;
const M_TICK: u32 = WM_APP + 6;
const M_SETTINGS: u32 = WM_APP + 7;
const M_MENU: u32 = WM_APP + 8;
const M_MENU_CLOSE: u32 = WM_APP + 9;
const T_SCHEDULE: usize = 10;
const T_INDEX: usize = 11;
/// Laeuft nur, solange Husch nach dem Anmelden noch auf die Taskleiste wartet.
const T_EARLY: usize = 14;
/// Kopiertes holen und speichern, beides kurz verzoegert
const T_CLIP: usize = 12;
const T_CLIP_SAVE: usize = 13;
const HK_OPEN: i32 = 1;
/// Zwischenablage-Verlauf, Spiele, danach die Textbausteine in ihrer Reihenfolge
const HK_CLIPS: i32 = 100;
const HK_GAMES: i32 = HK_CLIPS + 1;
const HK_TEXT: i32 = HK_CLIPS + 2;

struct App {
    ui: Launcher,
    taskbar_created: u32,
    apps: Vec<apps::App>,
    /// Aktionen der gefundenen Programme, auch ausgeschaltete
    acts: Vec<actions::Act>,
    /// Was der Hilfsprozess zuletzt gefunden hat, daraus entsteht `apps`
    raw: Vec<apps::Raw>,
    /// Selbst als Spiel markiert oder ausgeblendet
    marks: Marks,
    usage: Usage,
    pins: Pins,
    out: apps::Out,
    events: Receiver<apps::Event>,
    scanned: Option<Instant>,
    loading_icons: bool,
    /// Fenster, das vor dem Oeffnen aktiv war.
    prev: Option<HWND>,
    cfg: Config,
    /// Gerade registrierter Hotkey; weicht ab, wenn der gewuenschte belegt ist.
    active: Option<(u32, u32)>,
    /// Angemeldete Hotkeys ab `HK_CLIPS`, `None` = gerade freigegeben
    bound: Option<Vec<(u32, u32)>>,
    /// Davon die, die ein anderes Programm schon hat
    busy: Vec<(u32, u32)>,
    /// Textbaustein, der gerade im Suchfenster entsteht
    draft: Option<snippets::Draft>,
    naming: Option<Naming>,
    clips: Clips,
    /// Windows meldet uns gerade, wenn etwas kopiert wird.
    listening: bool,
    settings: Option<Settings>,
    menu: Option<Menu>,
    files: Files,
    /// Seit wann das Fenster mit offener Dateisuche zu ist
    closed: Option<Instant>,
    /// Nach der Bildauswahl zurueck ins Untermenue, egal wie lange sie dauerte
    back: bool,
    /// Die Frage nach dem Standort laeuft noch.
    locating: bool,
    /// Die naechsten Treffer behalten die Auswahl
    hold: bool,
    /// Taste kam, bevor die Treffer zum Text da waren
    later: Option<Next>,
    /// Laufende Programme mit passendem Eintrag aus `apps`, `None` = noch nicht bekannt
    running: Option<Vec<Running>>,
}

struct Running {
    of: running::Running,
    /// Kennung und Name aus der Programmliste, falls es dort steht
    app: Option<(std::rc::Rc<str>, String)>,
}

thread_local! {
    // Alles laeuft in einem Thread. Trifft eine Nachricht ein, waehrend schon
    // eine bearbeitet wird, ist die App "geborgt" und Windows' Standard greift.
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Dieser Eintrag bekommt gerade ein Kuerzel.
struct Naming {
    id: String,
    title: String,
    /// Hinterher auf die Seite "Kürzel", sonst zurueck zur Suche
    page: bool,
    /// Suchtext von vorher
    text: String,
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn size_text((w, h): (u32, u32)) -> String {
    format!("{w} × {h}")
}

/// Zeile ohne Besonderheiten
fn simple(section: &'static str, title: &str, sub: &str, glyph: char, action: Action) -> Item {
    Item { section, title: title.into(), sub: sub.into(), kind: "", glyph, action, pinned: false, detail: None }
}

/// Inhalt und Angaben fuer die rechte Seite des Verlaufs
fn clip_detail(c: &clips::Clip, now: i64) -> Detail {
    let mut facts = Vec::new();
    let mut view = None;
    let mut text = c.text.clone();
    let kind = (tr("Typ"), Fact::Is(c.label().into()));
    match c.kind {
        Kind::Text => {
            facts.push(kind);
            if let Some(rgb) = c.color() {
                facts.push(("Hex", Fact::Is(config::hex(rgb))));
                facts.push(("RGB", Fact::Is(format!("{}, {}, {}", rgb >> 16, rgb >> 8 & 255, rgb & 255))));
            } else {
                facts.extend([(tr("Zeichen"), Fact::Chars), (tr("Wörter"), Fact::Words)]);
            }
        }
        Kind::Image => {
            facts.push(kind);
            view = c.image().map(Into::into);
            if let Some((w, h, n)) = c.size() {
                facts.push((tr("Abmessungen"), Fact::Is(format!("{w} × {h}"))));
                facts.push((tr("Größe"), Fact::Is(launcher::size_text(n))));
            }
        }
        Kind::Files => {
            facts.extend([(tr("Name"), Fact::Is(c.title())), (tr("Ort"), Fact::Is(c.place()))]);
            if let Some((path, dir)) = c.file() {
                let here = clips::local(path);
                let ext = path.rsplit('\\').next().and_then(|n| n.rsplit_once('.')).map(|e| e.1.to_uppercase());
                facts.push((tr("Typ"), Fact::Is(match ext.filter(|_| !dir) {
                    Some(e) => say!("{e}-Datei", "{e} file"),
                    None => c.label().into(),
                })));
                if here && !dir {
                    facts.push((tr("Größe"), Fact::Size(path.into())));
                }
                if here && !dir && pictures::is_picture(path) {
                    view = Some(path.into());
                }
                // Statt des Pfads, der schon unten steht, zeigt die Ansicht ein Symbol.
                text = "".into();
            } else {
                facts.push((tr("Anzahl"), Fact::Is(c.text.lines().count().to_string())));
            }
        }
    }
    facts.push((tr("Kopiert"), Fact::Is(schedule::when(c.at, now))));
    Detail { text, view, color: c.color(), facts }
}

/// Gibt es das Programm (oder das zu einer Aktion) oder den Befehl noch?
fn exists(apps: &[apps::App], id: &str) -> bool {
    apps.iter().any(|a| *a.id == *actions::owner(id)) || commands::by_id(id).is_some()
}

/// Schluessel fuer das Symbol einer Datei. Gleiche Arten teilen sich eins.
fn file_key(path: &str, dir: bool) -> String {
    let name = path.rsplit('\\').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map_or(String::new(), |e| index::lower(e.1));
    match ext.as_str() {
        _ if dir => "F|:".into(),
        // Diese Dateien bringen ihr eigenes Symbol mit.
        "exe" | "lnk" | "ico" | "url" | "cur" | "ani" | "scr" | "cpl" | "msc" | "library-ms" | "appref-ms" | "website" => format!("F|{path}"),
        e => format!("F|{e}"),
    }
}

/// Stellt Ergebnisse von Rechner und Umrechner zu den Suchtreffern.
fn answers(q: &str, mut found: Vec<Item>, quotes: bool) -> Vec<Item> {
    let item = |section, kind, glyph, title: String, copy: String| Item {
        section,
        title: title.into(),
        sub: "".into(),
        kind,
        glyph,
        action: Action::Copy(copy.into()),
        pinned: false,
        detail: None,
    };
    let sum = |title, copy| item(tr("Rechner"), tr("Ergebnis"), '\u{E8EF}', title, copy);
    // Vor dem Rechner, denn der haelt "24.12.2026 - 1.3.2026" fuer eine kaputte Rechnung.
    if let Some((h, sure)) = dates::find(q) {
        let at = if sure { 0 } else { found.len() };
        found.insert(at, Item { sub: h.sub.into(), ..item(tr("Datum und Uhrzeit"), tr("Ergebnis"), '\u{E787}', h.text, h.copy) });
        return found;
    }
    match calc::answer(q) {
        Some(Ok((text, copy))) => found.insert(0, sum(format!("= {text}"), copy)),
        Some(Err(m)) => found.insert(0, sum(m.into(), String::new())),
        None => {
            if let Some((hits, asked)) = bases::convert(q) {
                let row = |h: bases::Hit| {
                    let sub = format!("{} → {}", h.from.label(), h.to.label());
                    Item { sub: sub.into(), ..item(tr("Zahlensysteme"), tr("Umrechnung"), '\u{E8EF}', h.text, h.copy) }
                };
                let at = if asked { 0 } else { found.len() };
                found.splice(at..at, hits.into_iter().map(row));
                return found;
            }
            let Some((hits, asked)) = units::convert(q) else {
                if let Some(f) = quotes::find(q).filter(|_| quotes) {
                    let at = if f.sure { 0 } else { found.len() };
                    found.insert(at, simple(tr("Kurse"), &f.text, tr("Aktueller Kurs im Browser"), '\u{E774}', Action::Quote(f.text.as_str().into())));
                }
                return found;
            };
            let row = |h: &units::Hit| {
                let title = format!("{} {}", h.value.format(10, true), h.unit);
                item(tr("Umrechner"), tr("Umrechnung"), '\u{E8AB}', title, h.value.format(10, false))
            };
            // Ohne genanntes Ziel koennte auch eine App gemeint sein, die bleibt dann oben.
            let at = if asked { 0 } else { found.len() };
            found.splice(at..at, hits.iter().map(row));
        }
    }
    found
}

impl App {
    fn search(&mut self, keep: bool) -> Result<()> {
        let q = self.ui.edit.string();
        if self.ui.files {
            self.later = None;
            self.hold = keep;
            if q.trim().is_empty() {
                // Wer aus Gewohnheit noch die Leertaste drueckt, soll sie nicht im Feld haben.
                self.ui.edit.set("");
                // Laufende Anfragen verwerfen
                self.files.find("");
                return self.ui.set_items(Vec::new(), false);
            }
            self.files.find(&q);
            return self.ui.typed();
        }
        if self.ui.ask.is_some() {
            if q.is_empty() {
                return Ok(());
            }
            // Wer weitertippt, will etwas anderes suchen.
            self.leave_sub();
        }
        if self.draft.is_some() || self.naming.is_some() {
            // Der Text im Feld ist hier die Eingabe, keine Suche.
            return self.ui.typed();
        }
        if self.ui.texts {
            let mut items = self.text_page();
            if !q.trim().is_empty() {
                items.retain(|i| search::score(&q, &search::normalize(&format!("{} {}", i.title, i.sub))).is_some());
            }
            return self.ui.set_items(items, keep);
        }
        if self.ui.clips {
            let items = self.clip_page(&q);
            self.ui.set_items(items, keep)?;
            self.load_icons();
            return Ok(());
        }
        if self.ui.names {
            let items = self.name_page(q.trim());
            self.ui.set_items(items, keep)?;
            self.load_icons();
            return Ok(());
        }
        if self.ui.acts {
            let items = self.act_page(q.trim());
            self.ui.set_items(items, keep)?;
            self.load_icons();
            return Ok(());
        }
        if self.ui.games {
            let items = self.game_page(q.trim());
            self.ui.set_items(items, keep)?;
            self.load_icons();
            return Ok(());
        }
        if self.ui.auto {
            let mut items = self.plan();
            if !q.trim().is_empty() {
                items.retain(|i| search::score(&q, &search::normalize(&format!("{} {}", i.title, i.section))).is_some());
            }
            return self.ui.set_items(items, keep);
        }
        if self.ui.langs {
            let items = self.lang_page(q.trim());
            return self.ui.set_items(items, keep);
        }
        if self.ui.kills {
            let items = self.kill_page(q.trim());
            self.ui.set_items(items, keep)?;
            self.load_icons();
            return Ok(());
        }
        if self.ui.sizes {
            let items = self.size_page(q.trim());
            return self.ui.set_items(items, keep);
        }
        if self.ui.sheer {
            let items = self.glass_page(q.trim());
            self.ui.set_items(items, keep)?;
            // Ohne Eingabe steht die Auswahl auf der geltenden Stufe, sonst zeigte die Vorschau eine andere.
            return if keep || !q.trim().is_empty() { Ok(()) } else { self.ui.choose(&Action::Glass(Some(self.cfg.glass))) };
        }
        if self.ui.tints {
            let items = self.accent_page(q.trim());
            self.ui.set_items(items, keep)?;
            return if keep || !q.trim().is_empty() { Ok(()) } else { self.ui.choose(&Action::Accent(Some(self.cfg.accent))) };
        }
        if self.ui.rounds {
            let items = self.round_page(q.trim());
            self.ui.set_items(items, keep)?;
            return if keep || !q.trim().is_empty() { Ok(()) } else { self.ui.choose(&Action::Round(Some(self.cfg.round))) };
        }
        if let Some(rest) = self.cfg.file_search(&q) {
            return self.enter_files(rest);
        }
        if let Some(rest) = self.cfg.kill_search(&q) {
            return self.enter_kill(rest);
        }
        let mut items = if q.trim().is_empty() { self.home() } else { answers(&q, self.find(&q), self.cfg.quotes) };
        // Solange die Programme noch laden, heisst "nichts gefunden" noch nichts.
        if items.is_empty() && !q.trim().is_empty() && !self.apps.is_empty() {
            let row = |kind, glyph, a| simple(tr("Kein Treffer in Husch"), q.trim(), kind, glyph, a);
            if self.cfg.web {
                items.push(row(tr("Im Web suchen"), '\u{E721}', Action::Web(q.trim().into())));
            }
            items.push(row(tr("Dateien suchen"), '\u{E8B7}', Action::Find(q.trim().into())));
        }
        self.ui.set_items(items, keep)?;
        self.load_icons();
        Ok(())
    }

    fn app_item(&self, a: &apps::App, section: &'static str) -> Item {
        let (title, action, pinned) = (a.name.clone(), Action::App(a.id.clone()), self.pins.has(&a.id));
        let kind = if a.game { tr(GAME) } else { "App" };
        let sub = self.own_name(&a.id, &a.name).map_or("", |n| &n.own).into();
        Item { section, title, sub, kind, glyph: '\u{ECAA}', action, pinned, detail: None }
    }

    fn cmd_item(&self, c: &commands::Command, section: &'static str) -> Item {
        let (title, action, pinned) = (c.title().into(), Action::Cmd(c.cmd), self.pins.has(c.id));
        let kind = match c.cmd {
            Cmd::Sys(_) => "System",
            Cmd::Page(_) => tr("Einstellung"),
            _ => tr("Befehl"),
        };
        // Das Kuerzel steht gleich dabei, so muss man es sich nicht merken.
        let sub = match c.cmd {
            commands::Cmd::Files => self.file_keys(),
            Cmd::Reindex => match self.files.stamp {
                _ if self.files.building() => tr("Läuft gerade").into(),
                Some(t) => say!("Zuletzt {}", "Last built {}", schedule::ago(schedule::now() - t)),
                None => String::new(),
            },
            commands::Cmd::AutoDark => match self.cfg.auto {
                Auto::Off => tr("Aus"),
                Auto::Times => tr("Uhrzeiten"),
                Auto::Sun => tr("Sonnenauf- und -untergang"),
            }
            .into(),
            Cmd::Glass => format!("{} %", self.cfg.glass),
            Cmd::Accent => self.accent_name(),
            Cmd::Round => format!("{} px", self.cfg.round),
            Cmd::Size => size_text(self.cfg.size),
            Cmd::Kill => format!("{}  + {}", self.cfg.kill_key, tr("Leertaste")),
            Cmd::Lang => tr(lang::LANGS.iter().find(|l| l.0 == self.cfg.lang).map_or("", |l| l.2)).into(),
            Cmd::Games if self.cfg.games_key != (0, 0) => hotkey_name(self.cfg.games_key),
            Cmd::Clips if !self.cfg.clips => tr("Aus").into(),
            Cmd::Clips if self.cfg.clip_key != (0, 0) => hotkey_name(self.cfg.clip_key),
            _ => String::new(),
        };
        let sub = match self.own_name(c.id, c.title()) {
            Some(n) if sub.is_empty() => n.own.clone(),
            Some(n) => format!("{}  ·  {sub}", n.own),
            None => sub,
        };
        Item { section, title, sub: sub.into(), kind, glyph: c.glyph, action, pinned, detail: None }
    }

    fn act_item(&self, a: &actions::Act, section: &'static str) -> Item {
        let sub = self.own_name(&a.id, &a.title).map_or("", |n| &n.own).into();
        let action = Action::Act(a.id.clone(), a.app.clone());
        Item { section, title: a.title.clone(), sub, kind: tr("Aktion"), glyph: a.spec.glyph, action, pinned: self.pins.has(&a.id), detail: None }
    }

    /// Eingeschaltete Aktionen
    fn shown_acts(&self) -> impl Iterator<Item = &actions::Act> {
        self.acts.iter().filter(|a| self.cfg.shows(a.spec.group))
    }

    fn rated_acts(&self, q: &str) -> Vec<(f32, &actions::Act)> {
        let score = |a: &actions::Act| Some(self.with_own(q, &a.id, &a.title, a.score(q))? + self.usage.boost(&a.id));
        let mut v: Vec<_> = self.shown_acts().filter_map(|a| Some((score(a)?, a))).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v
    }

    /// Seite "Aktionen für Programme"
    fn act_page(&self, q: &str) -> Vec<Item> {
        let mut items: Vec<Item> = if q.is_empty() {
            self.shown_acts().map(|a| self.act_item(a, a.spec.section())).collect()
        } else {
            self.rated_acts(q).iter().map(|x| self.act_item(x.1, tr("Aktionen"))).collect()
        };
        let row = |title: &str, sub, glyph, a| simple(tr("Verwalten"), title, sub, glyph, Action::Acts(a));
        let there = actions::GROUPS.iter().filter(|g| self.acts.iter().any(|a| a.spec.group == g.0));
        let mut more: Vec<Item> = there
            .map(|g| match self.cfg.shows(g.0) {
                true => row(&say!("{} ausblenden", "Hide {}", tr(g.2)), tr("Aktionen nicht mehr zeigen"), '\u{ED1A}', Acts::Switch(g.0)),
                false => row(&say!("{} einblenden", "Show {}", tr(g.2)), tr(g.3), '\u{E7B3}', Acts::Switch(g.0)),
            })
            .collect();
        more.push(row(tr("In den Einstellungen verwalten"), "", '\u{E713}', Acts::Manage));
        more.retain(|i| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some());
        items.extend(more);
        items
    }

    fn enter_acts(&mut self, forward: bool) -> Result<()> {
        self.leave_sub();
        self.ui.acts = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(forward)
    }

    /// Fuehrt eine Aktion aus. Ohne `path` fragt sie selbst nach dem Ordner, falls sie einen braucht.
    fn start_act(&mut self, id: &str, path: &str) -> Result<()> {
        self.usage.add(id);
        let group = actions::by_id(id).map(|s| s.group);
        if group == Some(actions::Group::ShareX) {
            // Aufgenommen wird das Fenster von vorher, Husch muss dafuer schon weg sein.
            if let Some(p) = self.prev {
                let _ = window::focus(p);
            }
            self.ui.hide(true)?;
            apps::launch_act(id, path);
        } else {
            apps::launch_act(id, path);
            self.ui.hide(true)?;
        }
        if self.ui.acts {
            self.leave_sub();
        }
        Ok(())
    }

    /// Gibt dem Suchfenster die Aktionen fuer Strg+K.
    fn show_acts(&mut self) {
        let extra = |a: &actions::Act| Extra { app: a.app.clone(), id: a.id.clone(), label: tr(a.spec.label), needs: a.spec.needs };
        self.ui.extras = self.shown_acts().map(extra).collect();
    }

    fn own_name(&self, id: &str, title: &str) -> Option<&names::Name> {
        names::find(&self.cfg.names, id, title, |x| exists(&self.apps, x))
    }

    /// Guete des besseren Treffers: Name oder Kuerzel
    fn with_own(&self, q: &str, id: &str, title: &str, score: Option<f32>) -> Option<f32> {
        let own = self.own_name(id, title).and_then(|n| n.score(q));
        score.into_iter().chain(own).max_by(f32::total_cmp)
    }

    /// Seite "Kürzel": alle Programme und Befehle, die mit Kuerzel zuerst
    fn name_page(&self, q: &str) -> Vec<Item> {
        let cmd = |i: &Item| matches!(i.action, Action::Cmd(_) | Action::Act(..));
        let all = if q.is_empty() { self.home() } else { self.find(q) };
        let mut items: Vec<Item> = all.into_iter().filter(|i| cmd(i) || matches!(i.action, Action::App(_))).collect();
        let short = |i: &Item| match &i.action {
            Action::App(id) | Action::Act(id, _) => self.own_name(id, &i.title),
            Action::Cmd(c) => commands::all().find(|x| x.cmd == *c).and_then(|c| self.own_name(c.id, c.title())),
            _ => None,
        };
        for i in &mut items {
            let own = short(i).map(|n| n.own.as_str());
            i.section = match (own, cmd(i)) {
                _ if !q.is_empty() => tr("Treffer"),
                (Some(_), _) => tr("Mit Kürzel"),
                (_, true) => tr("Befehle"),
                _ => tr("Programme"),
            };
            i.sub = own.unwrap_or("").into();
            i.pinned = false;
        }
        if q.is_empty() {
            // Seiten der Windows-Einstellungen stehen sonst nur in der Suche, ihre Kuerzel gehoeren trotzdem hierher.
            let pages = pages::ALL.iter().filter(|c| self.own_name(c.id, c.title()).is_some());
            items.extend(pages.map(|c| self.cmd_item(c, tr("Mit Kürzel"))));
            let acts = self.shown_acts().filter(|a| self.own_name(&a.id, &a.title).is_some());
            items.extend(acts.map(|a| Item { pinned: false, ..self.act_item(a, tr("Mit Kürzel")) }));
            items.sort_by_cached_key(|i| {
                let group = [tr("Mit Kürzel"), tr("Programme")].iter().position(|s| *s == i.section).unwrap_or(2);
                (group, if cmd(i) && group == 2 { Vec::new() } else { search::normalize(&i.title) })
            });
        }
        let manage = simple(tr("Verwalten"), tr("In den Einstellungen verwalten"), "", '\u{E713}', Action::Names(Names::Manage));
        if q.is_empty() || search::score(q, &search::normalize(&manage.title)).is_some() {
            items.push(manage);
        }
        items
    }

    fn enter_names(&mut self, forward: bool) -> Result<()> {
        self.leave_sub();
        self.ui.names = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(forward)
    }

    /// Fragt nach dem Kuerzel der Auswahl.
    fn start_naming(&mut self) -> Result<()> {
        let title = match self.ui.selected() {
            Some(Action::App(id)) => self.apps.iter().find(|a| a.id == id).map(|a| a.name.to_string()),
            Some(Action::Cmd(c)) => commands::all().find(|x| x.cmd == c).map(|c| c.title().into()),
            Some(Action::Act(id, _)) => self.acts.iter().find(|a| a.id == id).map(|a| a.title.to_string()),
            _ => None,
        };
        let (Some(id), Some(title)) = (self.selected_id(), title) else {
            self.ui.flash = Some(tr("Das geht nur bei Programmen und Befehlen"));
            return self.ui.paint();
        };
        let old = self.own_name(&id, &title).map(|n| n.own.clone());
        if old.is_none() && self.cfg.names.len() >= names::MAX {
            self.ui.flash = Some(tr("Mehr als 300 Kürzel gehen nicht"));
            return self.ui.paint();
        }
        let (page, text) = (self.ui.names, self.ui.edit.string());
        self.leave_sub();
        self.ui.form = Some(tr("Kürzel, zum Beispiel DC"));
        self.ui.naming = true;
        self.ui.edit.set(old.as_deref().unwrap_or(""));
        self.ui.edit.select_all();
        let row = |name: &str, glyph, n| simple(if lang::en() { "Alias" } else { "Kürzel" }, name, &title, glyph, Action::Names(n));
        let mut rows = vec![row(tr("Speichern"), '\u{E74E}', Names::Save)];
        if old.is_some() {
            rows.push(row(tr("Kürzel entfernen"), '\u{E74D}', Names::Drop));
        }
        self.naming = Some(Naming { id, title, page, text });
        self.ui.set_items(rows, false)?;
        self.ui.slide_page(true)
    }

    /// Vergibt das Kuerzel, leer entfernt es.
    fn set_name(&mut self, id: &str, title: &str, own: &str) -> Result<()> {
        let ids: std::collections::HashSet<String> = self.apps.iter().map(|a| a.id.to_string()).collect();
        self.change(|c| names::set(&mut c.names, id, title, own, |x| ids.contains(actions::owner(x)) || commands::by_id(x).is_some()))
    }

    fn finish_naming(&mut self, own: &str, saved: bool) -> Result<()> {
        let Some(n) = self.naming.take() else { return Ok(()) };
        self.leave_sub();
        self.ui.names = n.page;
        // Nach dem Speichern steht das neue Kuerzel gleich im Suchfeld, so sieht man, dass er wirkt.
        self.ui.edit.set(if n.page { "" } else if saved && !own.is_empty() { own } else { &n.text });
        if saved {
            self.set_name(&n.id, &n.title, own)?;
            self.ui.flash = Some(if own.is_empty() { tr("Kürzel entfernt") } else { tr("Gespeichert") });
        }
        self.search(false)?;
        self.ui.slide_page(saved)
    }

    fn run_names(&mut self, n: Names) -> Result<()> {
        match n {
            Names::Manage => {
                self.ui.hide(true)?;
                self.leave_sub();
                self.open_settings(Some(Tab::Names));
                Ok(())
            }
            Names::Save => {
                let own = self.ui.edit.string().trim().to_string();
                if own.is_empty() {
                    self.ui.flash = Some(tr("Bitte erst ein Kürzel eingeben"));
                    return self.ui.paint();
                }
                self.finish_naming(&own, true)
            }
            Names::Drop => self.finish_naming("", true),
        }
    }

    fn text_item(&self, s: &snippets::Snippet) -> Item {
        let keys = if s.hotkey == (0, 0) { String::new() } else { hotkey_name(s.hotkey) };
        let sub = match (s.name.is_empty(), keys.is_empty()) {
            (true, _) => keys,
            (false, true) => s.preview(),
            (false, false) => format!("{keys}  ·  {}", s.preview()),
        };
        Item {
            section: tr("Snippets"),
            title: s.title().into(),
            sub: sub.into(),
            kind: "Text",
            glyph: '\u{E8D2}',
            pinned: self.pins.has(&s.id()),
            detail: None,
            action: Action::Snippet(s.text.as_str().into(), s.id()),
        }
    }

    /// Zeilen der Seite "Textbausteine"
    fn text_page(&self) -> Vec<Item> {
        let now = schedule::now();
        let filter = self.ui.filter;
        // Zuletzt Benutztes steht oben, so wie in der Zwischenablage.
        let mut own: Vec<_> = self.texts().map(|s| (self.usage.last(&s.id()), s)).collect();
        own.sort_by_key(|x| std::cmp::Reverse(x.0.map_or(0, |l| l.0)));
        let own = own.into_iter().map(|(last, s)| {
            let item = self.text_item(s);
            let mut facts = vec![(tr("Name"), Fact::Is(item.title.to_string())), (tr("Zeichen"), Fact::Chars)];
            if s.hotkey != (0, 0) {
                facts.push((tr("Tasten"), Fact::Is(hotkey_name(s.hotkey))));
            }
            facts.push((tr("Eingefügt"), Fact::Is(match last.map_or(0, |l| l.1) {
                0 => tr("Noch nie").into(),
                1 => tr("1-mal").into(),
                n => say!("{n}-mal", "{n} times"),
            })));
            if let Some((at, _)) = last {
                facts.push((tr("Zuletzt eingefügt"), Fact::Is(schedule::when(at, now))));
            }
            let section = last.map_or(tr("Noch nicht benutzt"), |l| schedule::section(l.0, now));
            let text = if let Action::Snippet(text, _) = &item.action { text.clone() } else { "".into() };
            (s.hotkey, Item { section, detail: Some(Box::new(Detail { text, view: None, color: None, facts })), ..item })
        });
        let fits = |keys, i: &Item| match filter {
            1 => i.pinned,
            2 => keys != (0, 0),
            3 => keys == (0, 0),
            _ => true,
        };
        let own = own.filter(|(keys, i)| fits(*keys, i)).map(|x| x.1);
        let new = simple(tr("Verwalten"), tr("Neues Snippet"), "", '\u{E710}', Action::Texts(Texts::New));
        let all = simple(tr("Verwalten"), tr("In den Einstellungen verwalten"), "", '\u{E713}', Action::Texts(Texts::Manage));
        own.chain([new, all].into_iter().filter(|_| filter == 0)).collect()
    }

    fn enter_texts(&mut self, forward: bool) -> Result<()> {
        self.leave_sub();
        self.ui.texts = true;
        self.ui.filters = &snippets::FILTERS;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(forward)
    }

    /// Zeilen der Seite "Zwischenablage-Verlauf"
    fn clip_page(&self, q: &str) -> Vec<Item> {
        let words: Vec<String> = index::lower(q).split_whitespace().map(String::from).collect();
        let now = schedule::now();
        let filter = self.ui.filter;
        let own = self.clips.iter().filter(|c| c.fits(filter) && (words.is_empty() || c.has(&words))).map(|c| {
            let (key, path) = match (c.image(), c.file()) {
                (Some(name), _) => (format!("C|{name}"), ""),
                // Bilddateien zeigen sich selbst, so wie kopierte Bilder.
                (_, Some((path, false))) if clips::local(path) && pictures::is_picture(path) => (format!("C|{path}"), ""),
                (_, Some((path, dir))) if clips::local(path) => (file_key(path, dir), path),
                _ => (String::new(), ""),
            };
            let a = Action::Clip(c.id, key.into(), path.into());
            let detail = Some(Box::new(clip_detail(c, now)));
            Item { kind: c.label(), detail, ..simple(schedule::section(c.at, now), &c.title(), "", c.glyph(), a) }
        });
        let row = |title, sub, glyph, l| simple(tr("Verwalten"), title, sub, glyph, Action::Log(l));
        let mut more = vec![if self.cfg.clips {
            row(tr("Verlauf ausschalten"), tr("Danach wird nichts Neues mehr gemerkt"), '\u{E769}', Log::Switch)
        } else {
            row(tr("Verlauf einschalten"), tr("Zurzeit wird nichts Neues gemerkt"), '\u{E768}', Log::Switch)
        }];
        if self.clips.iter().next().is_some() {
            more.push(row(tr("Ganzen Verlauf löschen"), "", '\u{E74D}', Log::Wipe));
        }
        more.push(row(tr("In den Einstellungen verwalten"), tr("Tasten und Dauer"), '\u{E713}', Log::Manage));
        more.retain(|_| filter == 0);
        more.retain(|i| words.is_empty() || search::score(q, &search::normalize(&i.title)).is_some());
        own.chain(more).collect()
    }

    fn enter_clips(&mut self, forward: bool) -> Result<()> {
        self.leave_sub();
        self.ui.clips = true;
        self.ui.filters = &clips::FILTERS;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(forward)
    }

    /// Eigener Hotkey: oeffnet Husch gleich mit dem Verlauf, noch einmal schliesst es.
    fn open_clips(&mut self) -> Result<()> {
        if self.ui.visible {
            return if self.ui.clips { self.open() } else { self.enter_clips(true) };
        }
        self.leave_sub();
        self.ui.clips = true;
        self.ui.filters = &clips::FILTERS;
        self.ui.edit.set("");
        self.search(false)?;
        self.back = true;
        self.open()
    }

    /// Zeilen der Seite "Spiele"
    fn game_page(&self, q: &str) -> Vec<Item> {
        let row = |a: &apps::App, section| {
            let mut i = self.app_item(a, section);
            // Hier ist alles ein Spiel, interessanter ist, woher es kommt.
            i.kind = match &*a.source {
                "" => tr("Markiert"),
                s => games::SOURCES.into_iter().find(|x| *x == s).unwrap_or(tr(GAME)),
            };
            i.glyph = '\u{E7FC}';
            i
        };
        let all = self.apps.iter().filter(|a| a.game);
        let add = simple(tr("Verwalten"), tr("Spiel hinzufügen"), tr("Programm oder Verknüpfung aussuchen"), '\u{E710}', Action::Games(Games::Add));
        let manage = simple(tr("Verwalten"), tr("In den Einstellungen verwalten"), "", '\u{E713}', Action::Games(Games::Manage));
        let mut items: Vec<Item> = if q.is_empty() {
            let mut top: Vec<_> = all.clone().map(|a| (self.usage.get(&a.id), a)).filter(|x| x.0 > 0.0).collect();
            top.sort_by(|a, b| b.0.total_cmp(&a.0));
            top.truncate(5);
            let rest = all.filter(|a| !top.iter().any(|t| t.1.id == a.id));
            top.iter().map(|t| row(t.1, tr("Häufig gespielt"))).chain(rest.map(|a| row(a, tr("Alle Spiele")))).collect()
        } else {
            // Auch die Herkunft zaehlt: "steam" zeigt alles von Steam.
            let score = |a: &apps::App| {
                let by = search::score(q, &search::normalize(&a.source)).filter(|s| *s > 50.0).map(|s| s - 30.0);
                let name = self.with_own(q, &a.id, &a.name, search::score(q, &a.key));
                Some(name.into_iter().chain(by).max_by(f32::total_cmp)? + self.usage.boost(&a.id))
            };
            let mut hits: Vec<_> = all.filter_map(|a| Some((score(a)?, a))).collect();
            hits.sort_by(|a, b| b.0.total_cmp(&a.0));
            hits.iter().map(|h| row(h.1, tr("Spiele"))).collect()
        };
        let fits = |i: &Item| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some();
        items.extend([add, manage].into_iter().filter(fits));
        items
    }

    fn enter_kill(&mut self, text: &str) -> Result<()> {
        self.leave_sub();
        self.ui.kills = true;
        self.ui.edit.set(text);
        self.ui.empty = tr("Laufende Programme werden gesucht …");
        running::scan(self.out.clone());
        self.search(false)?;
        self.ui.slide_page(true)
    }

    /// Laufende Programme sind da oder haben sich geaendert.
    fn show_running(&mut self, all: Vec<running::Running>) -> Result<()> {
        if !self.ui.kills {
            return Ok(());
        }
        let app = |r: &running::Running| {
            let a = apps::running(&self.apps, &r.path, &r.name)?;
            Some((a.id.clone(), a.name.to_string()))
        };
        let first = self.running.is_none();
        self.running = Some(all.into_iter().map(|of| Running { app: app(&of), of }).collect());
        self.ui.empty = tr("Keine Treffer");
        let later = self.later.take();
        self.search(!first)?;
        // Schneller getippt als gesucht: das Enter gilt jetzt.
        match later {
            Some(n) if self.ui.visible => self.act(n),
            _ => Ok(()),
        }
    }

    fn kill_page(&self, q: &str) -> Vec<Item> {
        let all = self.running.iter().flatten();
        let mut hits: Vec<(f32, f32, &Running)> = all
            .filter_map(|r| {
                // Unbekanntes ohne Fenster sind meist Hilfsprogramme, die zeigt nur die Suche.
                if q.is_empty() {
                    return (r.of.open() > 0 || r.app.is_some() || r.of.shell).then_some((0.0, 0.0, r));
                }
                let of = |t: &str| search::score(q, &search::normalize(t));
                let own = r.app.as_ref().and_then(|(id, name)| self.with_own(q, id, name, of(name)));
                let file = of(running::file(&r.of.path.to_lowercase()).trim_end_matches(".exe"));
                let s = [own, of(&r.of.name), file, of(&r.of.title).map(|s| s - 30.0)].into_iter().flatten().max_by(f32::total_cmp)?;
                Some((s, if r.of.open() > 0 { s + 5.0 } else { s }, r))
            })
            .collect();
        let least = search::least(hits.iter().map(|h| h.0));
        hits.retain(|h| h.0 >= least);
        hits.sort_by(|a, b| b.1.total_cmp(&a.1));
        // Der Abschnitt mit dem besten Treffer steht oben.
        let front = hits.first().is_none_or(|h| h.2.of.open() > 0);
        hits.sort_by_key(|h| (h.2.of.open() > 0) != front);
        let row = |r: &Running| {
            let (open, name) = (r.of.open(), r.app.as_ref().map_or(r.of.name.as_str(), |a| &a.1));
            let sub = match open {
                _ if r.of.shell => tr("Startet danach neu, mit der Taskleiste").into(),
                1 if r.of.title != name => r.of.title.clone(),
                0 | 1 => String::new(),
                n => say!("{n} Fenster", "{n} windows"),
            };
            let icon = r.app.as_ref().map_or_else(|| format!("F|{}", r.of.path).into(), |a| a.0.clone());
            let section = if open > 0 { tr("Offene Programme") } else { tr("Im Hintergrund") };
            simple(section, name, &sub, '\u{ECAA}', Action::Kill(r.of.id.as_str().into(), icon))
        };
        hits.iter().map(|h| row(h.2)).collect()
    }

    fn kill(&mut self) -> Result<()> {
        let Some(Action::Kill(id, _)) = self.ui.selected() else { return Ok(()) };
        running::end(self.out.clone(), id.to_string());
        self.ui.flash = Some(tr("Wird beendet …"));
        // Weitertippen sucht gleich das naechste.
        self.ui.edit.select_all();
        self.ui.paint()
    }

    fn ended(&mut self, r: std::result::Result<bool, running::Stay>) -> Result<()> {
        let text = match r {
            Ok(false) => tr("Ist beendet"),
            Ok(true) => tr("Explorer neu gestartet"),
            Err(running::Stay::Alive) => tr("Das Programm lässt sich nicht beenden"),
            Err(running::Stay::Denied) => tr("Windows lässt es nicht zu, das Programm hat mehr Rechte als Husch"),
        };
        if self.ui.visible {
            self.ui.flash = Some(text);
            return self.ui.paint();
        }
        if r.is_err() {
            tray::notify(self.ui.hwnd, tr("Programm nicht beendet"), text);
        }
        Ok(())
    }

    fn enter_games(&mut self, forward: bool) -> Result<()> {
        self.leave_sub();
        self.ui.games = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(forward)
    }

    /// Eigener Hotkey: oeffnet Husch gleich mit den Spielen, noch einmal schliesst es.
    fn open_games(&mut self) -> Result<()> {
        if self.ui.visible {
            return if self.ui.games { self.open() } else { self.enter_games(true) };
        }
        self.leave_sub();
        self.ui.games = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.back = true;
        self.open()
    }

    fn run_games(&mut self, g: Games) -> Result<()> {
        self.ui.hide(true)?;
        match g {
            Games::Add => apps::pick_game(self.out.clone(), HWND::default(), true),
            Games::Manage => {
                self.leave_sub();
                self.open_settings(Some(Tab::Games));
            }
        }
        Ok(())
    }

    /// Strg+G: die Auswahl als Spiel behandeln oder eben nicht mehr.
    fn toggle_game(&mut self) -> Result<()> {
        let at = self.ui.index();
        let on = match self.ui.selected() {
            Some(Action::App(id)) => {
                let Some(a) = self.apps.iter().find(|a| a.id == id) else { return Ok(()) };
                self.marks.set(&a.id, &a.name, !a.source.is_empty(), !a.game);
                !a.game
            }
            Some(Action::File(path, key)) if *key != *"F|:" => {
                let id = format!("{OWN}{path}");
                let on = !self.marks.has(&id);
                self.marks.set(&id, games::stem(&path), false, on);
                on
            }
            _ => {
                self.ui.flash = Some(tr("Das geht nur bei Programmen und Dateien"));
                return self.ui.paint();
            }
        };
        self.sort_games();
        self.ui.flash = Some(if on { tr("Ist jetzt bei den Spielen") } else { tr("Gilt nicht mehr als Spiel") });
        self.search(true)?;
        if self.ui.games { self.ui.go_near(at) } else { Ok(()) }
    }

    /// Bringt die Apps auf den Stand der Markierungen.
    fn sort_games(&mut self) {
        self.apps = apps::build(&self.raw, &self.marks);
        self.acts = actions::build(&self.apps);
        self.show_acts();
        self.show_marks();
        self.show_programs();
    }

    /// Gibt den Einstellungen die Liste, zu der man dort Kuerzel eintragen kann.
    fn show_programs(&mut self) {
        if self.settings.is_none() || self.raw.is_empty() {
            return;
        }
        let apps = self.apps.iter().map(|a| (a.id.to_string(), a.name.to_string()));
        let cmds = commands::ALL.iter().chain(commands::SYSTEM).map(|c| (c.id.to_string(), c.title().to_string()));
        let acts = self.acts.iter().map(|a| (a.id.to_string(), a.title.to_string()));
        let list: Vec<_> = apps.chain(cmds).chain(acts).collect();
        self.save_settings();
        if let Some(s) = &mut self.settings
            && s.set_programs(list)
        {
            self.reply(Reply::None);
        }
    }

    /// Zeigt in den Einstellungen, wie viel selbst markiert ist.
    fn show_marks(&mut self) {
        let n = self.marks.count();
        if let Some(s) = &mut self.settings
            && s.marks != n
        {
            s.marks = n;
            self.reply(Reply::None);
        }
    }

    /// Eine Datei wurde ausgesucht (leer = abgebrochen), um sie als Spiel hinzuzufuegen.
    fn add_game(&mut self, launcher: bool, path: &str) -> Result<()> {
        let done = tr("Ist jetzt bei den Spielen");
        if !path.is_empty() {
            self.marks.set(&format!("{OWN}{path}"), games::stem(path), false, true);
            self.sort_games();
        }
        if launcher {
            if !self.ui.visible {
                self.open_games()?;
            }
            if !path.is_empty() {
                self.ui.flash = Some(done);
                return self.ui.paint();
            }
        } else if !path.is_empty() {
            self.tell(done);
        }
        Ok(())
    }

    fn use_clip(&mut self, id: u64, paste: bool) -> Result<()> {
        let Some((kind, text)) = self.clips.get(id) else { return Ok(()) };
        let no = if paste && self.prev.is_none() {
            Some(tr("Es ist kein Fenster offen, in das das kann"))
        } else if kind != Kind::Text {
            // Weiter geht es, sobald alles bereitliegt, siehe `Event::ClipPut`.
            apps::put_clip(self.out.clone(), kind, text.to_string(), paste);
            return Ok(());
        } else {
            (!edit::copy_text(self.ui.hwnd, &text.encode_utf16().collect::<Vec<_>>()))
                .then_some(tr("Die Zwischenablage ist gerade belegt, bitte noch einmal"))
        };
        if no.is_some() {
            self.ui.flash = no;
            return self.ui.paint();
        }
        self.finish_clip(paste)
    }

    /// Der Eintrag liegt in der Zwischenablage: zurueck ins vorige Fenster und auf Wunsch einfuegen.
    fn finish_clip(&mut self, paste: bool) -> Result<()> {
        if let Some(p) = self.prev {
            let _ = window::focus(p);
        }
        self.ui.hide(paste)?;
        self.leave_sub();
        if paste {
            snippets::insert(self.out.clone(), None, VK_RETURN.0 as u32, self.prev);
        }
        Ok(())
    }

    /// Bestellt die Vorschau zum ausgewaehlten Bild, falls sie noch fehlt.
    fn look(&mut self) {
        self.tint();
        if let Some((name, w, h)) = self.ui.want_view() {
            apps::view_picture(self.out.clone(), &name, w, h);
        }
        if let Some(path) = self.ui.want_size() {
            apps::file_size(self.out.clone(), path);
        }
    }

    fn run_log(&mut self, l: Log) -> Result<()> {
        match l {
            Log::Switch => self.change(|c| c.clips ^= true),
            Log::Wipe => self.ask(Yes::Wipe, (tr("Ganzen Verlauf löschen?"), tr("Ja, alles löschen"))),
            Log::Manage => {
                self.ui.hide(true)?;
                self.leave_sub();
                self.open_settings(Some(Tab::Clips));
                Ok(())
            }
        }
    }

    /// Bringt Aufbewahrung und Meldungen von Windows auf den Stand der Einstellungen.
    fn listen(&mut self) {
        self.clips.keep(self.cfg.clip_days, schedule::now());
        if self.cfg.clips != self.listening && !cfg!(feature = "dry") {
            let h = self.ui.hwnd;
            let r = unsafe { if self.cfg.clips { AddClipboardFormatListener(h) } else { RemoveClipboardFormatListener(h) } };
            if r.is_ok() {
                self.listening = self.cfg.clips;
            }
        }
    }

    /// Platz des Textbausteins in den Einstellungen
    fn find_text(&self, text: &str, id: &str) -> Option<usize> {
        self.cfg.snippets.iter().position(|s| s.text == text && *s.id() == *id)
    }

    /// Beginnt mit dem Anlegen oder Aendern.
    fn start_draft(&mut self, old: Option<snippets::Snippet>) -> Result<()> {
        if old.is_none() && self.cfg.snippets.len() >= snippets::MAX {
            self.ui.flash = Some(tr("Mehr als 50 Snippets gehen nicht"));
            return self.ui.paint();
        }
        self.leave_sub();
        self.draft = Some(snippets::Draft { new: old.clone().unwrap_or_default(), old, step: 0 });
        self.show_step(true)
    }

    fn show_step(&mut self, forward: bool) -> Result<()> {
        let Some(d) = &self.draft else { return Ok(()) };
        let row = |title: &str, sub: &str, glyph, t| {
            let section = [tr("Schritt 1 von 3: Text"), tr("Schritt 2 von 3: Name"), tr("Schritt 3 von 3: Tasten")][d.step.min(2) as usize];
            simple(section, title, sub, glyph, Action::Texts(t))
        };
        let (hint, input, rows) = match d.step {
            0 => (
                tr("Text eingeben, zum Beispiel deine E-Mail-Adresse"),
                d.new.text.replace('\n', &snippets::BREAK.to_string()),
                vec![row(tr("Weiter"), tr("Umschalt+Enter macht eine neue Zeile"), '\u{E72A}', Texts::Next)],
            ),
            1 => (
                tr("Name zum Wiederfinden, darf leer bleiben"),
                d.new.name.clone(),
                vec![row(tr("Weiter"), &d.new.preview(), '\u{E72A}', Texts::Next)],
            ),
            _ => {
                let mut rows = Vec::new();
                if d.new.hotkey != (0, 0) {
                    rows.push(row(tr("Tasten behalten"), &hotkey_name(d.new.hotkey), '\u{E73E}', Texts::Keep));
                }
                rows.push(row(tr("Ohne Tasten speichern"), tr("Einfügen geht dann über die Suche"), '\u{E74E}', Texts::NoKeys));
                (tr("Jetzt Tasten drücken, zum Beispiel Alt+E"), String::new(), rows)
            }
        };
        let record = d.step >= 2;
        self.ui.form = Some(hint);
        self.ui.edit.lines = d.step == 0;
        self.ui.edit.set(&input);
        // Die eigenen Hotkeys freigeben, sonst kommen ihre Tasten hier nicht an.
        if record {
            self.release_hotkey();
        } else if std::mem::take(&mut self.ui.record) {
            self.hotkey();
        }
        self.ui.record = record;
        self.ui.set_items(rows, false)?;
        self.ui.slide_page(forward)
    }

    /// Uebernimmt, was gerade im Feld steht.
    fn keep_input(&mut self) {
        let s = self.ui.edit.string();
        match &mut self.draft {
            Some(d) if d.step == 0 => d.new.text = s.replace(snippets::BREAK, "\n"),
            Some(d) if d.step == 1 => d.new.name = s.trim().into(),
            _ => {}
        }
    }

    fn run_texts(&mut self, t: Texts) -> Result<()> {
        match t {
            Texts::New => self.start_draft(None),
            Texts::Manage => {
                self.ui.hide(true)?;
                self.leave_sub();
                self.open_settings(Some(Tab::Texts));
                Ok(())
            }
            Texts::Next => {
                self.keep_input();
                let Some(d) = &mut self.draft else { return Ok(()) };
                if d.new.text.trim().is_empty() {
                    self.ui.flash = Some(tr("Bitte erst einen Text eingeben"));
                    return self.ui.paint();
                }
                d.step += 1;
                self.show_step(true)
            }
            Texts::Keep => self.finish_draft(None),
            Texts::NoKeys => self.finish_draft(Some((0, 0))),
        }
    }

    /// Prueft aufgenommene Tasten und speichert damit.
    fn take_keys(&mut self, hk: (u32, u32)) -> Result<()> {
        const TEST: i32 = 99;
        let free = || unsafe {
            let h = Some(self.ui.hwnd);
            RegisterHotKey(h, TEST, HOT_KEY_MODIFIERS(hk.0) | MOD_NOREPEAT, hk.1).and_then(|_| UnregisterHotKey(h, TEST)).is_ok()
        };
        let no = if hk == self.cfg.hotkey {
            Some(tr("Damit öffnest du Husch. Bitte andere Tasten."))
        } else if let Some(m) = settings::unfit(hk) {
            Some(m)
        } else {
            (!free()).then_some(tr("Diese Tasten hat schon ein anderes Programm. Bitte andere."))
        };
        if no.is_some() {
            self.ui.flash = no;
            return self.ui.paint();
        }
        self.finish_draft(Some(hk))
    }

    fn finish_draft(&mut self, keys: Option<(u32, u32)>) -> Result<()> {
        let Some(snippets::Draft { old, mut new, .. }) = self.draft.take() else { return Ok(()) };
        new.hotkey = keys.unwrap_or(new.hotkey);
        self.leave_sub();
        self.ui.texts = true;
        self.ui.filters = &snippets::FILTERS;
        self.ui.edit.set("");
        if let Some(o) = &old
            && self.pins.has(&o.id())
        {
            // Mit neuem Namen bleibt der Baustein angepinnt.
            let ids: Vec<String> = self.pins.ids().map(|p| if *p == *o.id() { new.id().to_string() } else { p.into() }).collect();
            self.pins.replace(&ids);
        }
        let shown = Action::Snippet(new.text.as_str().into(), new.id());
        self.change(|c| {
            let at = old.and_then(|o| c.snippets.iter().position(|s| *s == o));
            c.free(new.hotkey);
            match at {
                Some(i) => c.snippets[i] = new,
                None => c.snippets.push(new),
            }
        })?;
        self.ui.choose(&shown)?;
        self.ui.slide_page(true)
    }

    fn drop_text(&mut self, text: &str, id: &str) -> Result<()> {
        let at = self.find_text(text, id);
        self.leave_sub();
        self.ui.texts = true;
        self.ui.filters = &snippets::FILTERS;
        self.ui.edit.set("");
        if let Some(i) = at {
            self.change(|c| {
                c.snippets.remove(i);
            })?;
            self.ui.flash = Some(tr("Gelöscht"));
        }
        self.search(false)?;
        self.ui.slide_page(false)
    }

    /// Bausteine, die auch einen Text haben
    fn texts(&self) -> impl Iterator<Item = &snippets::Snippet> {
        self.cfg.snippets.iter().filter(|s| !s.text.is_empty())
    }

    /// Meldet die eigenen Hotkeys an, wenn sich daran etwas geaendert hat.
    fn bind(&mut self) {
        let key = |s: &snippets::Snippet| if s.text.is_empty() { (0, 0) } else { s.hotkey };
        self.listen();
        if self.marks.auto != self.cfg.games {
            self.marks.auto = self.cfg.games;
            self.sort_games();
        }
        let want: Vec<_> = [self.cfg.clip_key, self.cfg.games_key].into_iter().chain(self.cfg.snippets.iter().map(key)).collect();
        if self.bound.as_ref() != Some(&want) {
            self.unbind();
            let reg = |(i, h): (usize, &(u32, u32))| unsafe {
                let mods = HOT_KEY_MODIFIERS(h.0) | MOD_NOREPEAT;
                (*h != (0, 0) && RegisterHotKey(Some(self.ui.hwnd), HK_CLIPS + i as i32, mods, h.1).is_err()).then_some(*h)
            };
            self.busy = want.iter().enumerate().filter_map(reg).collect();
            self.bound = Some(want);
        }
        if let Some(s) = &mut self.settings {
            s.busy = self.busy.clone();
        }
    }

    fn unbind(&mut self) {
        for i in 0..self.bound.take().map_or(0, |b| b.len()) {
            unsafe {
                let _ = UnregisterHotKey(Some(self.ui.hwnd), HK_CLIPS + i as i32);
            }
        }
    }

    fn insert_by_hotkey(&mut self, i: i32) {
        if let Some(s) = usize::try_from(i).ok().and_then(|i| self.cfg.snippets.get(i)) {
            snippets::insert(self.out.clone(), Some(s.text.clone()), s.hotkey.1, None);
            self.usage.add(&s.id());
        }
    }

    /// Ansicht ohne Suchtext: Angepinntes, oft Genutztes, Befehle, dann alle Apps von A bis Z.
    fn home(&self) -> Vec<Item> {
        let pinned_at = tr("Angepinnt");
        let pinned = self.pins.ids().filter_map(|id| {
            let cmd = commands::by_id(id).map(|c| self.cmd_item(c, pinned_at));
            let text = || self.texts().find(|s| *s.id() == *id).map(|s| Item { section: pinned_at, ..self.text_item(s) });
            let act = || self.shown_acts().find(|a| *a.id == *id).map(|a| self.act_item(a, pinned_at));
            cmd.or_else(text).or_else(act).or_else(|| self.apps.iter().find(|a| *a.id == *id).map(|a| self.app_item(a, pinned_at)))
        });
        let free = |a: &&apps::App| !self.pins.has(&a.id);
        let mut top: Vec<_> =
            self.apps.iter().filter(free).map(|a| (self.usage.get(&a.id), a)).filter(|x| x.0 > 0.0).collect();
        top.sort_by(|a, b| b.0.total_cmp(&a.0));
        top.truncate(6);
        // Die vielen Seiten der Windows-Einstellungen gibt es nur ueber die Suche.
        let cmds = commands::ALL.iter().filter(|c| !self.pins.has(c.id));
        let system = commands::SYSTEM.iter().filter(|c| !self.pins.has(c.id));
        let rest = self.apps.iter().filter(free).filter(|a| !top.iter().any(|t| t.1.id == a.id));
        pinned
            .chain(top.iter().map(|t| self.app_item(t.1, tr("Häufig genutzt"))))
            .chain(cmds.map(|c| self.cmd_item(c, tr("Befehle"))))
            .chain(self.texts().map(|s| self.text_item(s)).filter(|i| !i.pinned))
            .chain(system.map(|c| self.cmd_item(c, "System")))
            .chain(rest.map(|a| self.app_item(a, "Apps")))
            .collect()
    }

    /// Zeilen im Untermenue "Auto Dark Mode"
    fn plan(&self) -> Vec<Item> {
        let c = &self.cfg;
        let row = |section, title: &str, sub: String, kind, glyph, p| Item {
            section,
            title: title.into(),
            sub: sub.into(),
            kind,
            glyph,
            action: Action::Plan(p),
            pinned: false,
            detail: None,
        };
        let set = |a: Auto, title, sub, glyph| {
            row(tr("Zeitplan"), title, sub, if c.auto == a { tr("✓  Aktiv") } else { "" }, glyph, Plan::Set(a))
        };
        let times = say!("hell ab {}, dunkel ab {}", "light from {}, dark from {}", config::format_time(c.light_at), config::format_time(c.dark_at));
        let sun = match schedule::sun_today(c) {
            Some((rise, down)) if c.lat.is_some() && c.lon.is_some() => say!("heute {rise} und {down}", "today {rise} and {down}"),
            Some((rise, down)) => say!("heute etwa {rise} und {down}, nach deiner Region", "today about {rise} and {down}, based on your region"),
            None => tr("Standort fehlt oder heute kein Wechsel").into(),
        };
        let wall = |dark: bool, title| {
            let p = std::path::Path::new(if dark { &c.wall_dark } else { &c.wall_light });
            let name = p.file_name().map_or(tr("keins, das Bild bleibt wie es ist").into(), |n| n.to_string_lossy().into_owned());
            row(tr("Hintergrundbilder"), title, name, tr("Bild"), '\u{E8B9}', Plan::Wall(dark))
        };
        let here = if c.lat.is_some() && c.lon.is_some() { tr("gespeichert") } else { tr("noch geschätzt nach deiner Region") };
        vec![
            set(Auto::Sun, tr("Sonnenauf- und -untergang"), sun, '\u{E706}'),
            set(Auto::Times, tr("Feste Uhrzeiten"), times, '\u{E823}'),
            set(Auto::Off, tr("Aus"), String::new(), '\u{E711}'),
            row(tr("Zeitplan"), tr("Aktuellen Standort verwenden"), here.into(), tr("Standort"), '\u{E707}', Plan::Here),
            row(tr("Zeitplan"), tr("Uhrzeiten und Standort ändern"), String::new(), tr("Einstellungen"), '\u{E713}', Plan::Edit),
            wall(false, tr("Hell")),
            wall(true, tr("Dunkel")),
        ]
    }

    fn enter_auto(&mut self) -> Result<()> {
        self.leave_sub();
        self.ui.auto = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.choose(&Action::Plan(Plan::Set(self.cfg.auto)))?;
        self.ui.slide_page(true)
    }

    /// Zeilen der Seite "Sprache"
    fn lang_page(&self, q: &str) -> Vec<Item> {
        let row = |(l, _, name): (Lang, &str, &'static str)| {
            let kind = if l == self.cfg.lang { tr("✓  Aktiv") } else { "" };
            let sub = if l == Lang::Auto { tr("Automatisch nimmt die Sprache von Windows") } else { "" };
            Item { kind, ..simple(tr("Sprache"), tr(name), sub, '\u{F2B7}', Action::Lang(l)) }
        };
        let fits = |i: &Item| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some();
        lang::LANGS.into_iter().map(row).filter(fits).collect()
    }

    fn enter_lang(&mut self) -> Result<()> {
        self.leave_sub();
        self.ui.langs = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.choose(&Action::Lang(self.cfg.lang))?;
        self.ui.slide_page(true)
    }

    /// Bringt alles auf die eingestellte Sprache, was seine Texte nicht bei jedem Zeichnen neu holt.
    fn speak(&mut self) {
        if !lang::set(self.cfg.lang) {
            return;
        }
        self.show_hint();
        if !self.ui.files {
            self.ui.empty = tr("Keine Treffer");
        }
        let note = self.hotkey_note();
        if let Some(s) = &mut self.settings {
            s.note = note;
            s.translate();
        }
        self.acts = actions::build(&self.apps);
        self.show_acts();
        self.show_programs();
    }

    /// Zeilen der Seite "Transparenz". Eine getippte Zahl ist selbst eine Stufe.
    fn glass_page(&self, q: &str) -> Vec<Item> {
        let now = self.cfg.glass;
        let row = |title: &str, g: u32| {
            let glyph = if g == 0 { '\u{E73B}' } else { '\u{E790}' };
            let kind = if g == now { tr("✓  Aktiv") } else { "" };
            Item { kind, ..simple(tr("Transparenz des Suchfensters"), title, &format!("{g} %"), glyph, Action::Glass(Some(g))) }
        };
        if let Some(g) = config::parse_glass(q) {
            return vec![row(tr("Eigener Wert"), g)];
        }
        let mut steps = vec![(0, tr("Undurchsichtig")), (25, tr("Wenig")), (config::GLASS, tr("Standard")), (75, tr("Viel")), (100, tr("Maximal"))];
        if steps.iter().all(|s| s.0 != now) {
            steps.push((now, tr("Eigener Wert")));
            steps.sort();
        }
        let manage = simple(tr("Verwalten"), tr("In den Einstellungen einstellen"), "", '\u{E713}', Action::Glass(None));
        let mut items: Vec<Item> = steps.into_iter().map(|(g, t)| row(t, g)).chain([manage]).collect();
        items.retain(|i| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some());
        items
    }

    fn accent_name(&self) -> String {
        match self.cfg.accent {
            None => tr("Von Windows").into(),
            Some(c) => theme::COLORS.iter().find(|x| x.1 == c).map_or_else(|| config::hex(c), |x| tr(x.0).into()),
        }
    }

    /// Zeilen der Seite "Akzentfarbe", bedient wie die Transparenz
    fn accent_page(&self, q: &str) -> Vec<Item> {
        let now = self.cfg.accent;
        let row = |title: &str, c: Option<u32>| {
            let kind = if c == now { tr("✓  Aktiv") } else { "" };
            let sub = c.map_or_else(|| tr("Standard").to_string(), config::hex);
            Item { kind, ..simple(tr("Akzentfarbe"), title, &sub, '\u{E91F}', Action::Accent(Some(c))) }
        };
        if let Some(c) = config::parse_color(q) {
            return vec![row(tr("Eigene Farbe"), Some(c))];
        }
        let mut all = vec![(tr("Von Windows"), None)];
        all.extend(theme::COLORS.iter().map(|c| (tr(c.0), Some(c.1))));
        if all.iter().all(|c| c.1 != now) {
            all.insert(1, (tr("Eigene Farbe"), now));
        }
        let manage = simple(tr("Verwalten"), tr("In den Einstellungen einstellen"), "", '\u{E713}', Action::Accent(None));
        let mut items: Vec<Item> = all.into_iter().map(|(t, c)| row(t, c)).chain([manage]).collect();
        items.retain(|i| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some());
        items
    }

    fn enter_accent(&mut self) -> Result<()> {
        self.leave_sub();
        self.ui.tints = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(true)
    }

    /// Zeilen der Seite "Eckenradius", bedient wie die Transparenz
    fn round_page(&self, q: &str) -> Vec<Item> {
        let now = self.cfg.round;
        let row = |title: &str, r: u32| {
            let kind = if r == now { tr("✓  Aktiv") } else { "" };
            Item { kind, ..simple(tr("Ecken des Suchfensters"), title, &format!("{r} px"), '\u{F16B}', Action::Round(Some(r))) }
        };
        if let Some(r) = config::parse_round(q) {
            return vec![row(tr("Eigener Wert"), r)];
        }
        let mut steps = vec![(0, tr("Eckig")), (8, tr("Wie andere Fenster")), (config::ROUND, tr("Standard")), (config::ROUNDEST, tr("Sehr rund"))];
        if steps.iter().all(|s| s.0 != now) {
            steps.push((now, tr("Eigener Wert")));
            steps.sort();
        }
        let manage = simple(tr("Verwalten"), tr("In den Einstellungen einstellen"), "", '\u{E713}', Action::Round(None));
        let mut items: Vec<Item> = steps.into_iter().map(|(r, t)| row(t, r)).chain([manage]).collect();
        items.retain(|i| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some());
        items
    }

    fn enter_round(&mut self) -> Result<()> {
        self.leave_sub();
        self.ui.rounds = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.slide_page(true)
    }

    /// Zeilen der Seite "Fenstergröße". Auch eine getippte Groesse gilt.
    fn size_page(&self, q: &str) -> Vec<Item> {
        let now = self.cfg.size;
        let row = |title: &str, s: (u32, u32)| {
            let kind = if s == now { tr("✓  Aktiv") } else { "" };
            Item { kind, ..simple(tr("Größe des Suchfensters"), title, &size_text(s), '\u{E799}', Action::Size(Some(s))) }
        };
        if let Some(s) = config::parse_size(q) {
            return vec![row(tr("Eigener Wert"), s)];
        }
        let mut steps = vec![((600, 394), tr("Klein")), (config::SIZE, tr("Standard")), ((900, 594), tr("Groß")), ((1100, 754), tr("Sehr groß"))];
        if steps.iter().all(|s| s.0 != now) {
            steps.push((now, tr("Eigener Wert")));
            steps.sort();
        }
        let manage = simple(tr("Verwalten"), tr("In den Einstellungen einstellen"), "", '\u{E713}', Action::Size(None));
        let mut items: Vec<Item> = steps.into_iter().map(|(s, t)| row(t, s)).chain([manage]).collect();
        items.retain(|i| q.is_empty() || search::score(q, &search::normalize(&i.title)).is_some());
        items
    }

    fn enter_size(&mut self) -> Result<()> {
        self.leave_sub();
        self.ui.sizes = true;
        self.ui.edit.set("");
        self.search(false)?;
        self.ui.choose(&Action::Size(Some(self.cfg.size)))?;
        self.ui.slide_page(true)
    }

    /// Merkt sich die Groesse, auf die das Fenster gezogen wurde.
    fn keep_size(&mut self) -> Result<()> {
        let size = self.ui.size;
        if self.ui.dragging() || size == self.cfg.size {
            return Ok(());
        }
        // Erst sichern, was im Einstellungsfenster steht, das hat eine eigene Kopie.
        self.save_settings();
        self.cfg.size = size;
        self.cfg.save();
        self.ui.set_size(size)?;
        if let Some(s) = &mut self.settings {
            s.sync(&self.cfg);
            self.reply(Reply::None);
        }
        if self.ui.visible && self.ui.sizes { self.search(true) } else { Ok(()) }
    }

    fn enter_glass(&mut self) -> Result<()> {
        self.leave_sub();
        self.ui.sheer = true;
        self.ui.edit.set("");
        if !self.ui.theme().transparency {
            self.ui.flash = Some(tr("Transparenzeffekte sind in Windows ausgeschaltet"));
        }
        self.search(false)?;
        self.ui.slide_page(true)
    }

    /// Auf den Seiten "Transparenz", "Eckenradius" und "Akzentfarbe" zeigt das Fenster gleich die ausgewaehlte Stufe, sonst die gespeicherte.
    fn tint(&mut self) {
        let glass = match self.ui.selected() {
            Some(Action::Glass(Some(g))) if self.ui.visible && self.ui.sheer => g,
            _ => self.cfg.glass,
        };
        let _ = self.ui.set_glass(glass);
        let round = match self.ui.selected() {
            Some(Action::Round(Some(r))) if self.ui.visible && self.ui.rounds => r,
            _ => self.cfg.round,
        };
        let _ = self.ui.set_radius(round);
        let own = match self.ui.selected() {
            Some(Action::Accent(Some(c))) if self.ui.visible && self.ui.tints => c,
            _ => self.cfg.accent,
        };
        let dark = self.ui.theme().dark;
        let _ = self.ui.set_accent(theme::accent(dark, own));
        if let Some(s) = &mut self.settings {
            let _ = s.set_accent(theme::accent(dark, self.cfg.accent));
        }
    }

    /// Aendert den Plan vom Untermenue aus. Ein offenes Einstellungsfenster hat eine
    /// eigene Kopie: erst dessen Eingaben sichern, danach zeigt es den neuen Stand.
    fn change(&mut self, f: impl FnOnce(&mut Config)) -> Result<()> {
        self.save_settings();
        let mut new = self.cfg.clone();
        f(&mut new);
        if new != self.cfg {
            self.cfg = new;
            self.cfg.save();
            // Zuerst, denn was gleich folgt, sichert das offene Fenster. Mit dessen altem Stand
            // waere die Aenderung sonst wieder weg.
            if let Some(s) = &mut self.settings {
                s.sync(&self.cfg);
            }
            self.ui.set_size(self.cfg.size)?;
            self.speak();
            self.show_acts();
            self.bind();
            self.tick(true)?;
        }
        if let Some(s) = &mut self.settings {
            s.sync(&self.cfg);
            self.reply(Reply::None);
        }
        self.ui.flash = Some(tr("Gespeichert"));
        self.search(true)
    }

    fn transfer(&mut self, export: bool, owner: HWND) {
        self.save_settings();
        if export {
            apps::export_settings(self.out.clone(), owner, self.cfg.export(self.pins.ids(), self.marks.lines()));
        } else {
            apps::import_settings(self.out.clone(), owner);
        }
    }

    /// Uebernimmt importierte Einstellungen. Der alte Stand bleibt als Datei daneben liegen.
    fn adopt(&mut self, new: Config, pins: &[String], games: &[String]) -> Result<()> {
        Config::backup(&self.cfg.export(self.pins.ids(), self.marks.lines()));
        self.pins.replace(pins);
        // Aeltere Exporte kennen keine Spiele, dann bleiben die eigenen.
        if !games.is_empty() {
            self.marks.replace(games);
            self.sort_games();
        }
        self.change(|c| *c = new)?;
        self.ui.flash = None;
        if self.active != Some(self.cfg.hotkey) {
            self.hotkey();
        }
        Ok(())
    }

    /// Kurze Rueckmeldung im Einstellungsfenster oder, wenn es zu ist, neben der Uhr.
    fn tell(&mut self, text: &'static str) {
        if let Some(s) = &mut self.settings {
            s.message = text;
            self.reply(Reply::None);
        } else {
            tray::notify(self.ui.hwnd, "Husch", text);
        }
    }

    /// Zeigt den Stand des Datei-Index in den Einstellungen.
    fn show_index(&mut self) {
        let state = (self.files.building(), self.files.stamp);
        if let Some(s) = &mut self.settings
            && s.index != state
        {
            s.index = state;
            self.reply(Reply::None);
        }
    }

    fn locate(&mut self) {
        if !std::mem::replace(&mut self.locating, true) {
            apps::find_place(self.out.clone());
        }
    }

    fn run_plan(&mut self, p: Plan) -> Result<()> {
        match p {
            Plan::Set(a) => self.change(|c| c.auto = a),
            Plan::Wall(dark) => {
                self.ui.hide(true)?;
                apps::pick_wallpaper(self.out.clone(), HWND::default(), dark);
                Ok(())
            }
            Plan::Here => {
                self.locate();
                self.ui.flash = Some(tr("Standort wird ermittelt …"));
                self.ui.paint()
            }
            Plan::Edit => {
                self.ui.hide(true)?;
                self.open_settings(Some(Tab::Design));
                Ok(())
            }
        }
    }

    /// Feste Kennung der Auswahl, wie sie in pins.txt steht
    fn selected_id(&self) -> Option<String> {
        Some(match self.ui.selected()? {
            Action::App(id) => id.to_string(),
            Action::Snippet(_, id) | Action::Act(id, _) => id.to_string(),
            Action::Cmd(c) => commands::all().find(|x| x.cmd == c)?.id.to_string(),
            Action::Copy(_) | Action::File(..) | Action::Plan(_) | Action::Glass(_) | Action::Round(_) | Action::Accent(_) | Action::Size(_) | Action::Lang(_) | Action::Sure(_) | Action::Texts(_) | Action::Clip(..) | Action::Log(_) | Action::Games(_) | Action::Names(_) | Action::Acts(_) | Action::Kill(..) | Action::Quote(_) | Action::Web(_) | Action::Find(_) => return None,
        })
    }

    /// Verschiebt die angepinnte Auswahl um einen Platz.
    fn shift(&mut self, up: bool) -> Result<()> {
        let Some(id) = self.selected_id() else { return Ok(()) };
        let from = self.ui.index();
        let (apps, cfg) = (&self.apps, &self.cfg);
        let exists = |x: &str| cfg.snippets.iter().any(|s| *s.id() == *x) || exists(apps, x);
        if !self.pins.shift(&id, up, exists) {
            return Ok(());
        }
        self.search(true)?;
        self.ui.slide(from)
    }

    fn pin(&mut self) -> Result<()> {
        let Some(id) = self.selected_id() else { return Ok(()) };
        let (apps, cfg) = (&self.apps, &self.cfg);
        // Solange die App-Liste noch laedt, gilt alles als vorhanden.
        let exists = |x: &str| apps.is_empty() || cfg.snippets.iter().any(|s| *s.id() == *x) || exists(apps, x);
        self.ui.flash = Some(match self.pins.toggle(&id, exists) {
            Change::Added => tr("Angepinnt"),
            Change::Removed => tr("Nicht mehr angepinnt"),
            Change::Full => tr("Höchstens 5 Einträge, bitte erst einen lösen"),
        });
        self.search(true)
    }

    fn find(&self, q: &str) -> Vec<Item> {
        // Je Treffer: wie gut der Text passt, und dasselbe mit der Nutzung
        type Rated<'a, T> = Vec<(f32, f32, &'a T)>;
        let rate = |s: f32, id: &str| (s, s + self.usage.boost(id));
        let mut apps: Rated<apps::App> = self
            .apps
            .iter()
            .filter_map(|a| {
                let (s, mut all) = rate(self.with_own(q, &a.id, &a.name, search::score(q, &a.key))?, &a.id);
                let n = a.name.to_lowercase();
                if n.contains("uninstall") || n.contains("deinstall") {
                    all -= 40.0;
                }
                Some((s, all, a))
            })
            .collect();
        let command = |c: &'static commands::Command, s: Option<f32>| {
            let (s, all) = rate(self.with_own(q, c.id, c.title(), s)?, c.id);
            Some((s, all, c))
        };
        let mut cmds: Rated<commands::Command> =
            commands::ALL.iter().chain(commands::SYSTEM).filter_map(|c| command(c, c.score(q))).collect();
        let mut pages: Rated<commands::Command> = pages::ALL.iter().filter_map(|c| command(c, pages::score(c, q))).collect();
        let mut texts: Rated<snippets::Snippet> = self
            .texts()
            .filter_map(|s| {
                let name = search::score(q, &search::normalize(&s.title()));
                let text = search::score(q, &search::normalize(&s.preview())).filter(|v| *v > 50.0).map(|v| v - 10.0);
                let (v, all) = rate(name.into_iter().chain(text).max_by(f32::total_cmp)?, &s.id());
                Some((v, all, s))
            })
            .collect();
        let mut acts: Rated<actions::Act> = self
            .shown_acts()
            .filter_map(|a| {
                let (s, all) = rate(self.with_own(q, &a.id, &a.title, a.score(q))?, &a.id);
                Some((s, all, a))
            })
            .collect();

        fn scores<'a, T>(v: &'a Rated<T>) -> impl Iterator<Item = f32> + 'a {
            v.iter().map(|x| x.0)
        }
        let every = scores(&apps).chain(scores(&cmds)).chain(scores(&pages)).chain(scores(&texts)).chain(scores(&acts));
        let least = search::least(every);
        /// Sortiert und liefert die Guete des besten Treffers.
        fn top<T>(v: &mut Rated<T>, least: f32, most: usize) -> f32 {
            v.retain(|x| x.0 >= least);
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            v.truncate(most);
            v.first().map_or(f32::MIN, |x| x.1)
        }
        // Der Abschnitt mit dem besten Treffer steht oben, Enter startet ihn direkt. Bei Gleichstand Befehle.
        // "neues" passt auf jeden Browser, das soll nicht alles andere verdraengen.
        // Wer "sharex" tippt, sucht dagegen in der ganzen Liste.
        let most_acts = if search::normalize(q).iter().collect::<String>().contains("sharex") { usize::MAX } else { 8 };
        let mut all: [(f32, Vec<Item>); 5] = [
            (top(&mut texts, least, usize::MAX), texts.iter().map(|x| self.text_item(x.2)).collect()),
            (top(&mut cmds, least, usize::MAX), cmds.iter().map(|x| self.cmd_item(x.2, tr("Befehle"))).collect()),
            (top(&mut apps, least, 30), apps.iter().map(|x| self.app_item(x.2, "Apps")).collect()),
            (top(&mut acts, least, most_acts), acts.iter().map(|x| self.act_item(x.2, tr("Aktionen"))).collect()),
            (top(&mut pages, least, 6), pages.iter().map(|x| self.cmd_item(x.2, tr("Windows-Einstellungen"))).collect()),
        ];
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.into_iter().flat_map(|x| x.1).collect()
    }

    fn load_icons(&mut self) {
        // Vor dem ersten Oeffnen steht die Skalierung noch nicht fest.
        if self.loading_icons {
            return;
        }
        let (mut ids, mut size) = if self.ui.visible { self.ui.missing_icons() } else { (Vec::new(), 0) };
        if ids.is_empty()
            && let Some(s) = &mut self.settings
        {
            (ids, size) = s.missing_icons();
        }
        if ids.is_empty() {
            // Sonst nichts zu tun: Symbole der uebrigen Programme und gaengiger Dateiarten vorab holen. In kleinen Gruppen,
            // damit zwischendurch drankommt, was gerade zu sehen ist.
            (ids, size) = (self.ui.without_icon(self.apps.iter().map(|a| &a.id)), self.ui.icon_px);
            ids.truncate(24);
        }
        if !ids.is_empty() {
            self.loading_icons = true;
            let keep = if size == self.ui.icon_px { apps::Keep::Add } else { apps::Keep::No };
            apps::icons(self.out.clone(), ids, size, keep);
        }
    }

    /// Sieht einmal am Tag nach, ob Programme neue Symbole haben, aber nie, waehrend jemand Husch benutzt.
    fn renew_icons(&mut self) {
        if self.loading_icons || self.ui.visible || self.settings.is_some() || self.apps.is_empty() || !stock::old(self.ui.icons_at) {
            return;
        }
        self.loading_icons = true;
        self.ui.icons_at = schedule::now();
        let ids = self.apps.iter().map(|a| a.id.to_string()).collect();
        apps::icons(self.out.clone(), ids, self.ui.icon_px, apps::Keep::Renew);
    }

    /// Ergebnisse der Hintergrund-Threads einsammeln.
    fn work(&mut self) -> Result<()> {
        let (mut paint, mut paint_settings) = (false, false);
        while let Ok(e) = self.events.try_recv() {
            match e {
                apps::Event::Apps(raw) if !raw.is_empty() => {
                    if raw != self.raw {
                        self.raw = raw;
                        self.sort_games();
                        self.search(true)?;
                        self.load_icons();
                    }
                }
                apps::Event::Apps(_) => {}
                apps::Event::Game(launcher, path) => self.add_game(launcher, &path)?,
                apps::Event::Icon(id, size, mut px) => {
                    if self.settings.as_mut().is_some_and(|s| s.put_icon(&id, size, &mut px)) {
                        paint_settings = true;
                    } else {
                        self.ui.put_icon(id, size, px);
                        paint = true;
                    }
                }
                apps::Event::Picked(dark, path) => {
                    if self.ui.auto && !self.ui.visible {
                        // Vom Untermenue aus gewaehlt: dorthin geht es auch zurueck.
                        if !path.is_empty() {
                            self.change(|c| *(if dark { &mut c.wall_dark } else { &mut c.wall_light }) = path)?;
                        }
                        self.closed = Some(Instant::now());
                        self.back = true;
                        self.open()?;
                    } else if !path.is_empty()
                        && let Some(s) = &mut self.settings
                    {
                        s.picked(dark, path);
                        self.reply(Reply::Changed);
                    }
                }
                apps::Event::Located(r) => {
                    self.locating = false;
                    if !self.ui.visible
                        && let Some(s) = &mut self.settings
                    {
                        s.located(r);
                        self.reply(Reply::Changed);
                        continue;
                    }
                    let text = match r {
                        Ok((lat, lon)) => {
                            // Wer seinen Standort waehlt, will nach der Sonne wechseln.
                            self.change(|c| (c.lat, c.lon, c.auto) = (Some(lat), Some(lon), Auto::Sun))?;
                            tr("Standort gespeichert, Wechsel nach der Sonne ist an")
                        }
                        Err(true) => tr("Standort ist in den Windows-Einstellungen aus"),
                        Err(false) => tr("Windows konnte den Standort nicht ermitteln"),
                    };
                    if self.ui.visible {
                        self.ui.flash = Some(text);
                        paint = true;
                    } else {
                        tray::notify(self.ui.hwnd, "Auto Dark Mode", text);
                    }
                }
                apps::Event::Exported(ok) => {
                    self.tell(if ok { tr("Einstellungen exportiert.") } else { tr("Die Datei ließ sich nicht schreiben.") });
                }
                apps::Event::Imported(text) => {
                    let text = match text.and_then(|t| self.cfg.import(&t)) {
                        Some((new, pins, games)) => {
                            self.adopt(new, &pins, &games)?;
                            tr("Einstellungen importiert.")
                        }
                        None => tr("Das ist keine Datei mit Husch-Einstellungen."),
                    };
                    self.tell(text);
                }
                apps::Event::Indexed(ok) => {
                    self.files.finished(ok);
                    self.show_index();
                    if self.ui.files {
                        self.search(true)?;
                    }
                    if std::mem::take(&mut self.files.asked) {
                        let text = if ok { tr("Datei-Index ist fertig aufgebaut.") } else { tr("Der Datei-Index ließ sich nicht aufbauen.") };
                        if self.ui.visible {
                            self.ui.flash = Some(text);
                            paint = true;
                        } else {
                            self.tell(text);
                        }
                    }
                }
                apps::Event::Files(n, count, hits) => self.show_files(n, count, hits)?,
                apps::Event::Clip(kind, text) if self.cfg.clips => {
                    self.clips.add(kind, &text, schedule::now());
                    unsafe {
                        SetTimer(Some(self.ui.hwnd), T_CLIP_SAVE, 2000, None);
                    }
                    if self.ui.clips && self.ui.visible {
                        self.search(true)?;
                    }
                }
                apps::Event::Clip(kind, text) => self.clips.refuse(kind, &text),
                // Wer inzwischen geschlossen hat, will nichts mehr eingefuegt haben.
                apps::Event::ClipPut(..) if !self.ui.visible || !self.ui.clips => {}
                apps::Event::ClipPut(Ok(()), paste) => self.finish_clip(paste)?,
                apps::Event::ClipPut(Err(e), _) => {
                    self.ui.flash = Some(match e {
                        clips::Fail::Busy => tr("Die Zwischenablage ist gerade belegt, bitte noch einmal"),
                        clips::Fail::Missing => tr("Gibt es nicht mehr: verschoben oder gelöscht"),
                    });
                    paint = true;
                }
                apps::Event::View(name, view) => {
                    self.ui.put_view(name, view);
                    paint = true;
                }
                apps::Event::Size(path, n) => {
                    self.ui.put_size(&path, n);
                    paint = true;
                }
                apps::Event::FitFailed => {
                    tray::notify(self.ui.hwnd, tr("Fenster nicht verschoben"), tr("Der Fenster-Helfer wurde von Windows abgelehnt."));
                }
                apps::Event::InsertFailed => {
                    tray::notify(self.ui.hwnd, tr("Text nicht eingefügt"), tr("Das Fenster war nicht bereit. Bitte ins Textfeld klicken und noch einmal versuchen."));
                }
                apps::Event::SystemFailed => {
                    tray::notify(self.ui.hwnd, "Husch", tr("Windows hat den Befehl abgelehnt oder er ist auf diesem PC ausgeschaltet."));
                }
                apps::Event::ThemeFailed => {
                    tray::notify(self.ui.hwnd, tr("Umschalten fehlgeschlagen"), tr("Theme oder Wallpaper ließ sich nicht setzen."));
                }
                apps::Event::Running(all) => self.show_running(all)?,
                apps::Event::Ended(r) => self.ended(r)?,
                apps::Event::IconsDone => {
                    self.loading_icons = false;
                    self.load_icons();
                }
            }
        }
        if paint_settings {
            self.reply(Reply::None);
        }
        self.look();
        if paint && self.ui.visible { self.ui.paint() } else { Ok(()) }
    }

    /// Neu installierte Apps finden: beim Oeffnen, aber hoechstens alle zwei Minuten.
    /// So kommt man vom Suchfeld in die Dateisuche.
    fn file_keys(&self) -> String {
        if self.cfg.file_now { self.cfg.file_key.clone() } else { format!("{}  + {}", self.cfg.file_key, tr("Leertaste")) }
    }

    fn enter_files(&mut self, text: &str) -> Result<()> {
        self.ui.auto = false;
        self.ui.sheer = false;
        self.ui.rounds = false;
        self.ui.tints = false;
        self.ui.sizes = false;
        self.ui.langs = false;
        self.ui.games = false;
        self.ui.acts = false;
        self.ui.files = true;
        self.ui.edit.set(text);
        self.files.open();
        self.files.refresh();
        self.ui.empty = if self.files.ready() {
            tr("Tippe einen Namen, auch mehrere Wörter oder *.pdf")
        } else {
            tr("Der Datei-Index wird gerade erstellt, das dauert nur einen Moment …")
        };
        self.ui.set_items(Vec::new(), false)?;
        self.search(false)?;
        self.ui.slide_page(true)
    }

    /// Fragt nach, bevor etwas passiert. "Abbrechen" ist ausgewaehlt, ein doppeltes Enter schadet also nicht.
    fn ask(&mut self, s: Yes, (question, yes): (&'static str, &'static str)) -> Result<()> {
        let row = |title: &str, glyph, a| simple(tr("Sicher?"), title, "", glyph, Action::Sure(a));
        self.leave_sub();
        self.ui.ask = Some(question);
        self.ui.edit.set("");
        self.ui.set_items(vec![row(tr("Abbrechen"), '\u{E711}', None), row(yes, '\u{E73E}', Some(s))], false)?;
        self.ui.slide_page(true)
    }

    fn leave_sub(&mut self) {
        self.ui.ask = None;
        self.ui.texts = false;
        self.ui.filter = 0;
        if std::mem::take(&mut self.ui.clips) {
            self.ui.drop_file_icons();
        }
        self.ui.drop_views();
        self.ui.form = None;
        self.ui.edit.lines = false;
        self.draft = None;
        self.naming = None;
        self.ui.naming = false;
        self.ui.names = false;
        self.ui.acts = false;
        if std::mem::take(&mut self.ui.record) {
            self.hotkey();
        }
        self.ui.auto = false;
        self.ui.sheer = false;
        self.ui.rounds = false;
        self.ui.tints = false;
        self.ui.sizes = false;
        self.ui.langs = false;
        if std::mem::take(&mut self.ui.kills) {
            self.running = None;
            self.later = None;
            self.ui.empty = tr("Keine Treffer");
            self.ui.drop_file_icons();
        }
        self.ui.games = false;
        if std::mem::take(&mut self.ui.files) {
            self.files.close();
            self.later = None;
            self.ui.empty = tr("Keine Treffer");
            self.ui.drop_file_icons();
        }
    }

    fn show_files(&mut self, n: u64, count: usize, hits: Vec<index::Found>) -> Result<()> {
        if !self.ui.files || n <= self.files.shown {
            return Ok(());
        }
        self.files.shown = n;
        if self.files.pending() {
            return Ok(());
        }
        let typed = !self.ui.edit.string().trim().is_empty();
        self.ui.empty = match (typed, count) {
            (_, 0) => tr("Der Datei-Index wird gerade erstellt, das dauert nur einen Moment …"),
            (true, _) => tr("Keine Treffer"),
            (false, _) => tr("Tippe einen Namen, auch mehrere Wörter oder *.pdf"),
        };
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let marks = &self.marks;
        let item = |f: index::Found| {
            let (dir, name) = f.path.rsplit_once('\\').unwrap_or(("", &f.path));
            let short = dir.strip_prefix(&home).filter(|r| r.is_empty() || r.starts_with('\\'));
            let key = file_key(&f.path, f.dir);
            Item {
                section: tr("Dateien"),
                title: name.into(),
                sub: short.map_or(dir.to_string(), |r| format!("~{r}")).into(),
                kind: match f.dir {
                    true => tr("Ordner"),
                    false if marks.has(&format!("{OWN}{}", f.path)) => tr(GAME),
                    false => tr("Datei"),
                },
                glyph: if f.dir { '\u{E8B7}' } else { '\u{E8A5}' },
                action: Action::File(f.path.as_str().into(), key.into()),
                pinned: false,
                detail: None,
            }
        };
        let keep = std::mem::take(&mut self.hold);
        self.ui.set_items(hits.into_iter().map(item).collect(), keep)?;
        self.load_icons();
        match self.later.take() {
            Some(n) => self.next(n),
            None => Ok(()),
        }
    }

    fn rescan(&mut self) {
        if self.scanned.is_none_or(|t| t.elapsed() > Duration::from_secs(120)) {
            self.scanned = Some(Instant::now());
            apps::scan(self.out.clone());
        }
    }

    fn refresh_theme(&mut self) -> Result<()> {
        let t = Theme::read(self.cfg.accent);
        if t == self.ui.theme() {
            return Ok(());
        }
        if let Some(s) = &mut self.settings {
            let _ = s.set_theme(t);
        }
        self.ui.set_theme(t)
    }

    fn open(&mut self) -> Result<()> {
        if self.ui.visible {
            let r = self.ui.hide(false);
            self.settle();
            return r;
        }
        self.prev = window::previous();
        // Ein halb fertiger Textbaustein soll nicht verloren gehen, wenn man kurz woanders etwas kopiert.
        let limit = Duration::from_secs(if self.draft.is_some() || self.naming.is_some() { 120 } else { self.cfg.resume as u64 });
        let resume = std::mem::take(&mut self.back)
            | self.closed.take().is_some_and(|t| self.ui.sub() && self.ui.ask.is_none() && !self.ui.kills && t.elapsed() < limit);
        if !resume {
            self.leave_sub();
        }
        self.refresh_theme()?;
        // Ist der Wunsch-Hotkey inzwischen frei, z. B. weil Raycast beendet wurde?
        if self.active != Some(self.cfg.hotkey) {
            self.hotkey();
        }
        if resume {
            // Der alte Text ist markiert: weitertippen ersetzt ihn, die Treffer stehen noch da.
            if self.draft.is_none() && self.naming.is_none() {
                self.ui.edit.select_all();
            }
            if self.ui.record {
                self.release_hotkey();
            }
            if self.ui.files {
                self.files.open();
                self.files.refresh();
            }
        } else {
            self.ui.edit.set("");
        }
        self.ui.flash = None;
        (self.ui.compact, self.ui.favorites) = (self.cfg.compact, self.cfg.favorites);
        self.ui.file_keys = self.file_keys();
        self.ui.set_size(self.cfg.size)?;
        self.search(resume)?;
        self.tint();
        self.ui.show()?;
        self.load_icons();
        self.look();
        self.rescan();
        Ok(())
    }

    /// Ist das Fenster zu, braucht die Dateisuche keinen Speicher mehr.
    fn settle(&mut self) {
        if self.ui.sub() && !self.ui.visible {
            self.files.close();
            self.closed.get_or_insert_with(Instant::now);
            if self.ui.record {
                self.hotkey();
            }
        }
    }

    fn next(&mut self, n: Next) -> Result<()> {
        let r = self.act(n);
        self.settle();
        self.look();
        r
    }

    fn act(&mut self, n: Next) -> Result<()> {
        // Schneller getippt als gesucht: erst ausfuehren, wenn die Treffer zum Text passen.
        if self.ui.files && self.files.pending() && matches!(n, Next::Run | Next::Reveal | Next::CopyPath | Next::Admin) {
            self.later = Some(n);
            return Ok(());
        }
        if self.ui.kills && self.running.is_none() && matches!(n, Next::Run) {
            self.later = Some(n);
            return Ok(());
        }
        match n {
            Next::Leave if self.draft.is_some() => {
                self.keep_input();
                match &mut self.draft {
                    Some(d) if d.step > 0 => {
                        d.step -= 1;
                        self.show_step(false)
                    }
                    _ => self.enter_texts(false),
                }
            }
            Next::Leave if self.naming.is_some() => self.finish_naming("", false),
            Next::Leave => {
                self.leave_sub();
                self.search(false)?;
                self.ui.slide_page(false)
            }
            Next::Reveal | Next::CopyPath => {
                let Some(Action::File(path, _)) = self.ui.selected() else { return Ok(()) };
                if let Next::CopyPath = n {
                    edit::copy_text(self.ui.hwnd, &path.encode_utf16().collect::<Vec<_>>());
                    self.ui.flash = Some(tr("Pfad kopiert"));
                    return self.ui.paint();
                }
                apps::launch_file(&path, true);
                self.ui.hide(true)
            }
            Next::Admin => {
                match self.ui.selected() {
                    None => return Ok(()),
                    Some(Action::App(id)) => {
                        apps::launch_admin(&id);
                        self.usage.add(&id);
                    }
                    Some(Action::File(path, _)) if apps::is_program(&path) => apps::launch_file_admin(&path),
                    Some(_) => {
                        self.ui.flash = Some(tr("Als Admin nur bei Programmen"));
                        return self.ui.paint();
                    }
                }
                self.ui.hide(true)
            }
            Next::Act(n) => {
                let Some(id) = self.ui.extras.get(n).map(|x| x.id.clone()) else { return Ok(()) };
                let path = match self.ui.selected() {
                    Some(Action::File(path, _)) => path,
                    _ => "".into(),
                };
                self.start_act(&id, &path)
            }
            Next::Game => self.toggle_game(),
            Next::Name if self.naming.is_some() => Ok(()),
            Next::Name => self.start_naming(),
            Next::Clear => {
                match self.ui.selected() {
                    Some(Action::Plan(Plan::Wall(dark))) => {
                        self.change(|c| if dark { &mut c.wall_dark } else { &mut c.wall_light }.clear())
                    }
                    Some(Action::Plan(Plan::Here)) => self.change(|c| (c.lat, c.lon) = (None, None)),
                    _ => Ok(()),
                }
            }
            Next::Files => {
                self.usage.add("husch:files");
                self.enter_files("")
            }
            Next::Keys(hk) => self.take_keys(hk),
            Next::CopyClip => match self.ui.selected() {
                Some(Action::Clip(id, ..)) => self.use_clip(id, false),
                _ => Ok(()),
            },
            Next::Edit | Next::Remove => {
                if let (Next::Remove, Some(Action::Clip(id, key, _))) = (n, self.ui.selected()) {
                    let at = self.ui.index();
                    if let Some(name) = key.strip_prefix("C|") {
                        self.ui.forget(Some(name));
                    }
                    self.clips.remove(id);
                    self.clips.save();
                    self.ui.flash = Some(tr("Gelöscht"));
                    self.search(true)?;
                    return self.ui.go_near(at);
                }
                if self.ui.names && let (Next::Remove, Some(id)) = (n, self.selected_id()) {
                    let at = self.ui.index();
                    let title = self.apps.iter().find(|a| *a.id == *id).map(|a| a.name.to_string());
                    self.set_name(&id, &title.unwrap_or_default(), "")?;
                    self.ui.flash = Some(tr("Kürzel entfernt"));
                    return self.ui.go_near(at);
                }
                let Some(Action::Snippet(text, id)) = self.ui.selected() else { return Ok(()) };
                if let Next::Edit = n {
                    let old = self.find_text(&text, &id).map(|i| self.cfg.snippets[i].clone());
                    return if old.is_some() { self.start_draft(old) } else { Ok(()) };
                }
                self.ask(Yes::Drop(text, id), (tr("Snippet löschen?"), tr("Ja, löschen")))
            }
            Next::Filters => self.ui.open_filters(),
            Next::Filter(n) => {
                self.ui.filter = n;
                self.search(false)
            }
            Next::Nothing => Ok(()),
            Next::Search => self.search(false),
            Next::Hide => self.ui.hide(false),
            Next::Pin => self.pin(),
            Next::Shift(up) => self.shift(up),
            Next::Run => {
                let Some(a) = self.ui.selected() else { return Ok(()) };
                if self.ui.names && matches!(a, Action::App(_) | Action::Cmd(_) | Action::Act(..)) {
                    return self.start_naming();
                }
                if let Action::Act(id, _) = &a {
                    return self.start_act(id, "");
                }
                if let Action::Acts(x) = a {
                    if let Acts::Switch(g) = x {
                        return self.change(|c| c.acts[g as usize] ^= true);
                    }
                    self.ui.hide(true)?;
                    self.leave_sub();
                    self.open_settings(Some(Tab::Acts));
                    return Ok(());
                }
                if a == Action::Cmd(Cmd::Acts) {
                    self.usage.add("husch:actions");
                    return self.enter_acts(true);
                }
                if let Action::Names(n) = a {
                    return self.run_names(n);
                }
                if a == Action::Cmd(Cmd::Names) {
                    self.usage.add("husch:names");
                    return self.enter_names(true);
                }
                if let Action::Copy(text) = &a {
                    if text.is_empty() {
                        return Ok(());
                    }
                    edit::copy_text(self.ui.hwnd, &text.encode_utf16().collect::<Vec<_>>());
                    // Zurueck ins vorige Fenster, dort laesst sich gleich einfuegen.
                    if let Some(p) = self.prev {
                        let _ = window::focus(p);
                    }
                    return self.ui.hide(false);
                }
                if a == Action::Cmd(commands::Cmd::Files) {
                    self.usage.add("husch:files");
                    return self.enter_files("");
                }
                if a == Action::Cmd(Cmd::Reindex) {
                    self.usage.add("husch:reindex");
                    self.files.rebuild();
                    self.show_index();
                    // Bleibt offen und meldet sich, wenn der Index fertig ist.
                    self.ui.flash = Some(tr("Der Datei-Index wird neu aufgebaut …"));
                    return self.ui.paint();
                }
                if a == Action::Cmd(Cmd::Clips) {
                    self.usage.add("husch:clips");
                    return self.enter_clips(true);
                }
                if let Action::Clip(id, ..) = a {
                    return self.use_clip(id, true);
                }
                if let Action::Log(l) = a {
                    return self.run_log(l);
                }
                if a == Action::Cmd(Cmd::Texts) {
                    self.usage.add("husch:texts");
                    return self.enter_texts(true);
                }
                if a == Action::Cmd(Cmd::NewText) {
                    self.usage.add("husch:new-text");
                    return self.start_draft(None);
                }
                if let Action::Texts(t) = a {
                    return self.run_texts(t);
                }
                if a == Action::Cmd(Cmd::AutoDark) {
                    self.usage.add("husch:auto-dark");
                    return self.enter_auto();
                }
                if a == Action::Cmd(Cmd::Games) {
                    self.usage.add("husch:games");
                    return self.enter_games(true);
                }
                if let Action::Games(g) = a {
                    return self.run_games(g);
                }
                if a == Action::Cmd(Cmd::Lang) {
                    self.usage.add("husch:language");
                    return self.enter_lang();
                }
                if let Action::Lang(l) = a {
                    return self.change(|c| c.lang = l);
                }
                if let Action::Find(text) = &a {
                    self.usage.add("husch:files");
                    return self.enter_files(text);
                }
                if let Action::Web(text) = &a {
                    apps::search_web(text);
                    return self.ui.hide(false);
                }
                if let Action::Quote(text) = &a {
                    apps::show_quote(text);
                    return self.ui.hide(false);
                }
                if let Action::Kill(..) = a {
                    return self.kill();
                }
                if a == Action::Cmd(Cmd::Kill) {
                    self.usage.add("husch:kill");
                    return self.enter_kill("");
                }
                if a == Action::Cmd(Cmd::Size) {
                    self.usage.add("husch:size");
                    return self.enter_size();
                }
                if a == Action::Cmd(Cmd::ResetSize) {
                    self.usage.add("husch:reset-size");
                    return self.change(|c| c.size = config::SIZE);
                }
                if let Action::Size(Some(s)) = a {
                    return self.change(|c| c.size = s);
                }
                if a == Action::Size(None) {
                    self.ui.hide(true)?;
                    self.leave_sub();
                    self.open_settings(Some(Tab::View));
                    return Ok(());
                }
                if a == Action::Cmd(Cmd::Accent) {
                    self.usage.add("husch:accent");
                    return self.enter_accent();
                }
                if let Action::Accent(own) = a {
                    if let Some(own) = own {
                        return self.change(|c| c.accent = own);
                    }
                    self.ui.hide(true)?;
                    self.leave_sub();
                    self.open_settings(Some(Tab::View));
                    return Ok(());
                }
                if a == Action::Cmd(Cmd::Round) {
                    self.usage.add("husch:round");
                    return self.enter_round();
                }
                if let Action::Round(r) = a {
                    if let Some(r) = r {
                        return self.change(|c| c.round = r);
                    }
                    self.ui.hide(true)?;
                    self.leave_sub();
                    self.open_settings(Some(Tab::View));
                    return Ok(());
                }
                if a == Action::Cmd(Cmd::Glass) {
                    self.usage.add("husch:glass");
                    return self.enter_glass();
                }
                if let Action::Glass(g) = a {
                    if let Some(g) = g {
                        return self.change(|c| c.glass = g);
                    }
                    self.ui.hide(true)?;
                    self.leave_sub();
                    self.open_settings(Some(Tab::View));
                    return Ok(());
                }
                if let Action::Cmd(Cmd::Sys(s)) = a {
                    if let Some(q) = s.question() {
                        return self.ask(Yes::Sys(s), q);
                    }
                    if s.stays() {
                        apps::system(self.out.clone(), s);
                        return Ok(());
                    }
                }
                if let Action::Snippet(text, id) = &a {
                    self.usage.add(id);
                    let Some(p) = self.prev else {
                        self.ui.flash = Some(tr("Es ist kein Fenster offen, in das der Text kann"));
                        return self.ui.paint();
                    };
                    let _ = window::focus(p);
                    self.ui.hide(true)?;
                    self.leave_sub();
                    snippets::insert(self.out.clone(), Some(text.to_string()), VK_RETURN.0 as u32, Some(p));
                    return Ok(());
                }
                if let Action::Sure(s) = a {
                    let s = match s {
                        None => return self.act(Next::Leave),
                        Some(Yes::Drop(text, id)) => return self.drop_text(&text, &id),
                        Some(Yes::Wipe) => {
                            self.clips.clear();
                            self.ui.forget(None);
                            self.enter_clips(false)?;
                            self.ui.flash = Some(tr("Gelöscht"));
                            return self.ui.paint();
                        }
                        Some(Yes::Sys(s)) => s,
                    };
                    self.ui.hide(true)?;
                    self.leave_sub();
                    return self.run(Cmd::Sys(s));
                }
                if let Action::Plan(p) = a {
                    return self.run_plan(p);
                }
                if let Action::File(path, _) = &a {
                    apps::launch_file(path, false);
                }
                if let Action::App(id) = &a {
                    apps::launch(id);
                    self.usage.add(id);
                    if self.ui.games {
                        // Wer spielt, will beim naechsten Oeffnen wieder die Startseite.
                        self.ui.hide(true)?;
                        self.leave_sub();
                        return Ok(());
                    }
                }
                let Action::Cmd(c) = a else { return self.ui.hide(true) };
                if let Some(c) = commands::all().find(|x| x.cmd == c) {
                    self.usage.add(c.id);
                }
                // Fokus zurueckgeben, solange Husch noch vorne ist und das darf.
                if let Some(p) = self.prev {
                    let _ = window::focus(p);
                }
                self.ui.hide(true)?;
                self.run(c)
            }
        }
    }

    fn run(&mut self, c: Cmd) -> Result<()> {
        match c {
            Cmd::Center => self.fit(window::Fit::Center),
            Cmd::AlmostMax => self.fit(window::Fit::Almost(self.cfg.percent)),
            Cmd::ToggleTheme => self.switch(!Theme::read(self.cfg.accent).dark),
            // Werden schon vor dem Schliessen des Fensters abgefangen.
            Cmd::Files | Cmd::Games | Cmd::Acts | Cmd::Reindex | Cmd::AutoDark | Cmd::Glass | Cmd::Round | Cmd::Accent | Cmd::Kill | Cmd::Size | Cmd::ResetSize | Cmd::Lang | Cmd::Texts | Cmd::NewText | Cmd::Names | Cmd::Clips => {}
            Cmd::Settings => self.open_settings(None),
            Cmd::Calc => self.open_settings(Some(Tab::Calc)),
            Cmd::Home => apps::show_home(),
            Cmd::Sys(s) => apps::system(self.out.clone(), s),
            Cmd::Page(uri) => apps::show_settings(uri),
            Cmd::Export => self.transfer(true, HWND::default()),
            Cmd::Import => self.transfer(false, HWND::default()),
            Cmd::Quit => unsafe { PostMessageW(Some(self.ui.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))? },
        }
        Ok(())
    }

    /// Von Hand oder nach Plan umschalten, samt passendem Wallpaper.
    fn switch(&self, dark: bool) {
        let mut wall = if dark { &self.cfg.wall_dark } else { &self.cfg.wall_light }.clone();
        if !wall.is_empty() && !std::path::Path::new(&wall).is_file() {
            tray::notify(self.ui.hwnd, tr("Wallpaper nicht gefunden"), tr("Bitte in den Einstellungen neu auswählen."));
            wall.clear();
        }
        apps::switch_theme(self.out.clone(), dark, wall);
    }

    /// Holt einen faelligen Wechsel nach und stellt den Wecker auf den naechsten.
    /// Von Hand Umgeschaltetes bleibt so bis zum naechsten geplanten Wechsel.
    /// Programme einlesen und Hell/Dunkel nachholen
    fn begin(&mut self) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.ui.hwnd), T_EARLY);
        }
        self.scanned = None;
        self.rescan();
        self.tick(false)
    }

    fn tick(&mut self, force: bool) -> Result<()> {
        let now = schedule::now();
        let (last, next) = schedule::around(&self.cfg, now);
        if self.cfg.applied > now {
            // Die Uhr wurde zurueckgestellt.
            self.cfg.applied = 0;
        }
        if let Some((t, dark)) = last
            && (force || t > self.cfg.applied)
        {
            self.cfg.applied = t;
            self.cfg.save();
            self.switch(dark);
        }
        unsafe {
            match next {
                Some((t, _)) => {
                    let ms = ((t - now).clamp(0, 86400) * 1000 + 500) as u32;
                    SetTimer(Some(self.ui.hwnd), T_SCHEDULE, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.ui.hwnd), T_SCHEDULE);
                }
            }
        }
        Ok(())
    }

    fn hotkey(&mut self) {
        let hwnd = self.ui.hwnd;
        let reg = |(m, vk): (u32, u32)| unsafe {
            RegisterHotKey(Some(hwnd), HK_OPEN, HOT_KEY_MODIFIERS(m) | MOD_NOREPEAT, vk).is_ok()
        };
        // Der Hotkey fuer das Fenster hat Vorrang vor denen der Textbausteine.
        self.release_hotkey();
        // Ersatz: Strg+Alt+Leertaste
        self.active = [self.cfg.hotkey, (3, 0x20)].into_iter().find(|h| reg(*h));
        self.show_hint();
        let note = self.hotkey_note();
        if let Some(s) = &mut self.settings {
            s.note = note;
        }
        self.bind();
    }

    fn show_hint(&mut self) {
        self.ui.hint = match self.active {
            Some(h) => format!("Husch  ·  {}", hotkey_name(h)),
            None => tr("Husch  ·  kein Hotkey frei").into(),
        };
    }

    fn release_hotkey(&mut self) {
        self.unbind();
        if self.active.take().is_some() {
            unsafe {
                let _ = UnregisterHotKey(Some(self.ui.hwnd), HK_OPEN);
            }
        }
    }

    fn hotkey_note(&self) -> String {
        match self.active {
            Some(h) if h == self.cfg.hotkey => String::new(),
            Some(h) => say!("Belegt. Zurzeit gilt {}", "In use. Currently {}", hotkey_name(h)),
            None => tr("Belegt. Öffnen geht über das Tray-Symbol").into(),
        }
    }

    /// `tab`: gleich diese Kategorie zeigen, sonst die erste oder die gerade offene.
    fn open_settings(&mut self, tab: Option<Tab>) {
        if let Some(s) = &mut self.settings {
            let r = tab.map_or(Reply::None, |t| s.show_tab(t));
            unsafe {
                let _ = ShowWindow(s.hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(s.hwnd);
            }
            return self.reply(r);
        }
        let tab = tab.unwrap_or(Tab::General);
        match Settings::open(self.ui.gfx(), self.cfg.clone(), Theme::read(self.cfg.accent), self.hotkey_note(), tab) {
            Ok(s) => {
                self.settings = Some(s);
                self.show_index();
                self.show_marks();
                self.show_programs();
                self.bind();
                self.reply(Reply::None);
            }
            Err(e) => tray::notify(self.ui.hwnd, tr("Einstellungen lassen sich nicht öffnen"), &e.message()),
        }
    }

    fn open_menu(&mut self, x: i32, y: i32) {
        self.close_menu();
        self.menu = Menu::open(self.ui.gfx(), Theme::read(self.cfg.accent), x, y).ok();
    }

    fn close_menu(&mut self) {
        if let Some(m) = self.menu.take() {
            let h = m.hwnd;
            drop(m);
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }

    fn picked(&mut self, p: Pick) {
        let e = match p {
            Pick::Nothing => {
                if self.menu.as_mut().is_some_and(|m| m.paint().is_err()) {
                    self.close_menu();
                }
                return;
            }
            Pick::Close => return self.close_menu(),
            Pick::Run(e) => e,
        };
        match e {
            Entry::Open => {
                let _ = self.open();
            }
            Entry::Theme => self.switch(!Theme::read(self.cfg.accent).dark),
            Entry::GitHub => apps::show_home(),
            Entry::Version => {}
            Entry::Settings => self.open_settings(None),
            Entry::Quit => unsafe {
                let _ = PostMessageW(Some(self.ui.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
        }
        // Erst jetzt schliessen: solange das Menue vorne ist, darf das neue Fenster den Fokus bekommen.
        self.close_menu();
    }

    /// Sichert, was im Einstellungsfenster noch in den Feldern steht.
    fn save_settings(&mut self) {
        if let Some(s) = &mut self.settings {
            s.commit();
            if (Config { applied: self.cfg.applied, ..s.cfg.clone() }) != self.cfg {
                self.reply(Reply::Changed);
            }
        }
    }

    fn close_settings(&mut self) {
        self.save_settings();
        if self.active.is_none() {
            self.hotkey();
        }
        if let Some(s) = self.settings.take() {
            let h = s.hwnd;
            drop(s);
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }

    /// Reagiert auf Eingaben im Einstellungsfenster.
    fn reply(&mut self, r: Reply) {
        match r {
            Reply::None => {}
            Reply::Close => return self.close_settings(),
            Reply::Record => self.release_hotkey(),
            Reply::Pick(dark) => {
                if let Some(s) = &self.settings {
                    apps::pick_wallpaper(self.out.clone(), s.hwnd, dark);
                }
            }
            Reply::Locate => self.locate(),
            Reply::Reindex => {
                self.files.rebuild();
                self.show_index();
            }
            Reply::AddGame => {
                if let Some(s) = &self.settings {
                    apps::pick_game(self.out.clone(), s.hwnd, false);
                }
            }
            Reply::ResetGames => {
                self.marks.replace(&[]);
                self.sort_games();
                if self.ui.visible {
                    let _ = self.search(true);
                }
            }
            Reply::Wipe => {
                self.clips.clear();
                self.ui.forget(None);
                if self.ui.visible && self.ui.clips {
                    let _ = self.search(true);
                }
            }
            Reply::Transfer(export) => {
                if let Some(h) = self.settings.as_ref().map(|s| s.hwnd) {
                    return self.transfer(export, h);
                }
            }
            Reply::Changed => {
                let Some(s) = &self.settings else { return };
                let new = Config { applied: self.cfg.applied, ..s.cfg.clone() };
                let old = std::mem::replace(&mut self.cfg, new);
                let c = &self.cfg;
                let plan = |c: &Config| (c.auto, c.light_at, c.dark_at, c.lat, c.lon);
                // Nur sofort umschalten, wenn der Plan oder ein Bild geaendert wurde.
                let force = plan(c) != plan(&old) || (&c.wall_dark, &c.wall_light) != (&old.wall_dark, &old.wall_light);
                self.cfg.save();
                self.speak();
                if self.active != Some(self.cfg.hotkey) {
                    self.hotkey();
                }
                self.bind();
                self.show_acts();
                if force {
                    let _ = self.tick(true);
                }
                self.tint();
                let _ = self.ui.set_size(self.cfg.size);
                // Steht das Suchfenster noch offen, soll es denselben Stand zeigen.
                if self.ui.visible && !self.ui.files {
                    let _ = self.search(true);
                }
            }
        }
        if let Some(s) = &mut self.settings
            && s.paint().is_err()
        {
            // Grafiktreiber neu gestartet: Fenster schliessen, es laesst sich neu oeffnen.
            self.close_settings();
        }
        self.load_icons();
    }

    fn moving(&self) -> bool {
        (self.ui.visible && self.ui.moving) || self.settings.as_ref().is_some_and(|s| s.moving)
    }

    /// Zeichnet das naechste Bild aller laufenden Bewegungen.
    fn frame(&mut self) -> Result<()> {
        if self.settings.as_ref().is_some_and(|s| s.moving) {
            self.reply(Reply::None);
        }
        if self.ui.visible && self.ui.moving { self.ui.frame() } else { Ok(()) }
    }

    fn fit(&self, f: window::Fit) {
        let r = self.prev.ok_or(window::NONE).and_then(|h| window::apply(h, f));
        // Admin-Fenster darf nur der Helfer anfassen, falls er installiert ist.
        if r == Err(window::ADMIN)
            && let Some(h) = self.prev
            && apps::fit_helper().is_some()
        {
            return apps::fit_admin(self.out.clone(), h, f);
        }
        if let Err(text) = r {
            tray::notify(self.ui.hwnd, tr("Fenster nicht verschoben"), tr(text));
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let post = |m| unsafe {
        let _ = PostMessageW(Some(hwnd), m, WPARAM(0), LPARAM(0));
    };
    let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let r = match msg {
        // Kein Fensterrahmen: die ganze Flaeche gehoert uns.
        WM_NCCALCSIZE if wp.0 != 0 => return LRESULT(0),
        // Kein Ziehen am unsichtbaren Rand.
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        WM_ERASEBKGND => return LRESULT(1),
        // Auch beim Ausblenden soll das Acrylic bleiben und nicht grau werden.
        WM_NCACTIVATE => return unsafe { DefWindowProcW(hwnd, msg, WPARAM(1), lp) },
        // Windows schickt diese Nachrichten mitten in andere Aufrufe hinein, deshalb erst einreihen.
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 => {
            post(M_HIDE);
            None
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            post(M_THEME);
            None
        }
        M_HIDE => with(|a| {
            if unsafe { GetForegroundWindow() } == hwnd {
                return Ok(());
            }
            let r = a.ui.hide(false);
            a.settle();
            r.and_then(|_| a.keep_size())
        }),
        M_THEME => with(App::refresh_theme),
        WM_HOTKEY if wp.0 as i32 == HK_OPEN => with(App::open),
        WM_HOTKEY if wp.0 as i32 == HK_CLIPS => with(App::open_clips),
        WM_HOTKEY if wp.0 as i32 == HK_GAMES => with(App::open_games),
        // Kurz warten: manche Programme kopieren in mehreren Schritten.
        WM_CLIPBOARDUPDATE => {
            unsafe {
                SetTimer(Some(hwnd), T_CLIP, 100, None);
            }
            return LRESULT(0);
        }
        WM_HOTKEY => with(|a| {
            a.insert_by_hotkey(wp.0 as i32 - HK_TEXT);
            Ok(())
        }),
        M_SETTINGS => with(|a| {
            a.open_settings(None);
            Ok(())
        }),
        M_MENU => with(|a| {
            a.open_menu(wp.0 as i16 as i32, (wp.0 >> 16) as i16 as i32);
            Ok(())
        }),
        M_MENU_CLOSE => with(|a| {
            if a.menu.as_ref().is_some_and(|m| m.hwnd.0 as usize == wp.0) {
                a.close_menu();
            }
            Ok(())
        }),
        M_WORK => with(App::work),
        M_OPEN => with(|a| if a.ui.visible { Ok(()) } else { a.open() }),
        WM_CHAR => with(|a| {
            let n = a.ui.char(wp.0 as u16);
            a.next(n)
        }),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = VIRTUAL_KEY(wp.0 as u16);
            // Kombinationen mit Alt zaehlen nur, wenn gerade welche aufgenommen werden.
            let record = with(|a| a.ui.record) == Some(true) && vk != VK_F4;
            if msg == WM_SYSKEYDOWN && vk != VK_LEFT && vk != VK_RIGHT && !record {
                None
            } else {
                with(|a| a.ui.key(vk).and_then(|n| a.next(n)))
            }
        }
        // Verhindert das Systemmenue auf Alt+Leertaste im eigenen Fenster.
        WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize => return LRESULT(0),
        WM_MOUSEMOVE => with(|a| {
            let r = a.ui.mouse_move(x, y);
            a.look();
            r
        }),
        WM_MOUSELEAVE => with(|a| a.ui.mouse_leave()),
        WM_SETCURSOR if lp.0 as u32 & 0xFFFF == HTCLIENT && with(|a| a.ui.cursor()) == Some(true) => return LRESULT(1),
        WM_CAPTURECHANGED => with(|a| a.ui.lost_mouse().and_then(|_| a.keep_size())),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => with(|a| a.ui.press(x, y, msg == WM_LBUTTONDBLCLK)),
        WM_LBUTTONUP => with(|a| {
            let n = a.ui.click(x, y)?;
            a.keep_size()?;
            a.next(n)
        }),
        WM_RBUTTONUP => with(|a| {
            let r = a.ui.context(x, y);
            a.look();
            r
        }),
        WM_MOUSEWHEEL => with(|a| a.ui.wheel((wp.0 >> 16) as i16)),
        // Aufgewacht oder Uhr/Zeitzone geaendert: Verpasstes nachholen.
        WM_POWERBROADCAST | WM_TIMECHANGE => {
            post(M_TICK);
            None
        }
        M_TICK => with(|a| a.tick(false)),
        WM_TIMER if wp.0 == T_INDEX => {
            unsafe {
                // Nach dem ersten Mal genuegt eine Pruefung pro Stunde.
                SetTimer(Some(hwnd), T_INDEX, 3_600_000, None);
            }
            with(|a| {
                a.clips.prune(schedule::now());
                a.clips.save();
                a.files.refresh();
                a.renew_icons();
                a.show_index();
                Ok(())
            })
        }
        WM_TIMER if wp.0 == T_SCHEDULE => with(|a| a.tick(false)),
        WM_TIMER if wp.0 == T_EARLY => with(App::begin),
        WM_TIMER if wp.0 == T_CLIP || wp.0 == T_CLIP_SAVE => with(|a| {
            unsafe {
                let _ = KillTimer(Some(hwnd), wp.0);
            }
            if wp.0 == T_CLIP_SAVE {
                a.clips.save();
            } else if a.cfg.clips {
                clips::fetch(a.out.clone());
            }
            Ok(())
        }),
        // Windows faehrt herunter: gleich sichern.
        WM_ENDSESSION if wp.0 != 0 => with(|a| {
            a.clips.save();
            Ok(())
        }),
        WM_TIMER => with(|a| a.ui.timer(wp.0)),
        M_TRAY => {
            match (lp.0 & 0xFFFF) as u32 {
                // NIN_SELECT (Klick) und NIN_KEYSELECT (Tastatur)
                0x400 | 0x401 => post(M_OPEN),
                // Position des Symbols, auch wenn das Menue per Tastatur geoeffnet wird
                WM_CONTEXTMENU => unsafe {
                    let _ = PostMessageW(Some(hwnd), M_MENU, wp, LPARAM(0));
                },
                _ => {}
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            with(|a| a.clips.close());
            with(App::close_settings);
            tray::remove(hwnd);
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {
            // Nach einem Neustart des Explorers muss das Tray-Icon neu angemeldet werden.
            if with(|a| a.taskbar_created == msg) == Some(true) {
                tray::add(hwnd, M_TRAY, "Husch");
                if unsafe { KillTimer(Some(hwnd), T_EARLY) }.is_ok() {
                    with(App::begin);
                }
            }
            None
        }
    };
    match r {
        Some(Err(e)) if device_lost(&e) => {
            // Grafiktreiber neu gestartet: Fenster-Oberflaeche frisch aufbauen.
            rebuild(hwnd);
            LRESULT(0)
        }
        Some(_) => LRESULT(0),
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Die alte Oberflaeche muss weg sein, bevor das Fenster eine neue bekommt.
fn rebuild(hwnd: HWND) {
    with(App::close_settings);
    with(App::close_menu);
    let Some(old) = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())) else { return };
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    let App { ui, taskbar_created, apps, acts, raw, marks, usage, pins, out, events, scanned, loading_icons, prev, cfg, active, bound, busy, draft, naming, clips, listening, settings, menu, files, closed, back, locating, hold, later, running } = old;
    let hint = ui.hint.clone();
    drop(ui);
    match Launcher::new(hwnd, Theme::read(cfg.accent), cfg.glass, cfg.round) {
        Ok(mut ui) => {
            ui.hint = hint;
            let mut app = App { ui, taskbar_created, apps, acts, raw, marks, usage, pins, out, events, scanned, loading_icons, prev, cfg, active, bound, busy, draft, naming, clips, listening, settings, menu, files, closed, back, locating, hold, later, running };
            app.show_acts();
            APP.with(|a| *a.borrow_mut() = Some(app));
        }
        Err(_) => unsafe { PostQuitMessage(1) },
    }
}

fn device_lost(e: &Error) -> bool {
    // DXGI_ERROR_DEVICE_REMOVED, _HUNG, _RESET, D2DERR_RECREATE_TARGET
    [0x887A0005u32, 0x887A0006, 0x887A0007, 0x8899000C].contains(&(e.code().0 as u32))
}

extern "system" fn menu_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let handled = with(|a| {
        let Some(m) = &mut a.menu else { return false };
        let p = match msg {
            WM_MOUSEMOVE if !m.hover(x, y) => return true,
            WM_MOUSEMOVE => Pick::Nothing,
            WM_LBUTTONDOWN => {
                m.press(x, y);
                Pick::Nothing
            }
            WM_LBUTTONUP => m.release(x, y),
            WM_KEYDOWN | WM_SYSKEYDOWN => m.key(VIRTUAL_KEY(wp.0 as u16)),
            _ => return false,
        };
        a.picked(p);
        true
    });
    match msg {
        _ if handled == Some(true) => LRESULT(0),
        WM_NCCALCSIZE if wp.0 != 0 => LRESULT(0),
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        // Klick daneben: Menue schliessen.
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 => {
            unsafe {
                if let Ok(main) = FindWindowW(CLASS, None) {
                    let _ = PostMessageW(Some(main), M_MENU_CLOSE, WPARAM(hwnd.0 as usize), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = with(|a| {
        let Some(s) = &mut a.settings else { return false };
        let r = match msg {
            WM_CLOSE => Reply::Close,
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let at = (msg == WM_MOUSEMOVE).then_some((lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32));
                if !s.mouse(at) {
                    return true;
                }
                Reply::None
            }
            WM_LBUTTONDOWN => s.press(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32),
            WM_LBUTTONDBLCLK => s.double(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32),
            WM_LBUTTONUP => s.release(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32),
            WM_CAPTURECHANGED => s.cancel(),
            WM_MOUSEWHEEL => s.wheel((wp.0 >> 16) as i16),
            WM_SETCURSOR if s.text_cursor(lp.0 as u32 & 0xFFFF) => return true,
            WM_ACTIVATE => {
                s.set_active(wp.0 & 0xFFFF != 0);
                a.reply(Reply::None);
                return false;
            }
            WM_TIMER => {
                s.caret_tick();
                Reply::None
            }
            // Alt+F4 bleibt Windows ueberlassen.
            WM_SYSKEYDOWN if wp.0 as u16 == VK_F4.0 => return false,
            WM_KEYDOWN | WM_SYSKEYDOWN => s.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR => {
                s.char(wp.0 as u16);
                Reply::None
            }
            WM_DPICHANGED => {
                let r = unsafe { &*(lp.0 as *const RECT) };
                let _ = s.dpi_changed((wp.0 & 0xFFFF) as u32, r.left, r.top);
                return true;
            }
            _ => return false,
        };
        a.reply(r);
        true
    });
    match msg {
        _ if handled == Some(true) => LRESULT(0),
        WM_ERASEBKGND => LRESULT(1),
        WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn run() -> Result<()> {
    unsafe {
        // DLLs nur aus dem Windows-Ordner laden, nie aus dem Ordner der Exe.
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.first().is_some_and(|a| a == "--worker") {
            lang::set(Config::load().lang);
            apps::worker(&args[1..]);
            return Ok(());
        }
        if setup::handled(&args) {
            return Ok(());
        }
        let hidden = args.iter().any(|a| a == "--hidden");
        let _one = CreateMutexW(None, false, w!("Local\\HuschLauncherInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Laeuft schon: das vorhandene Fenster oeffnen und beenden. Beim Autostart nichts zeigen.
            if !hidden && let Ok(h) = FindWindowW(CLASS, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(h), M_OPEN, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        RegisterClassExW(&WNDCLASSEXW { style: WNDCLASS_STYLES(0), lpfnWndProc: Some(menu_proc), lpszClassName: menu::CLASS, ..wc });
        let icon = LoadImageW(Some(inst), PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED)?;
        RegisterClassExW(&WNDCLASSEXW {
            lpfnWndProc: Some(settings_proc),
            lpszClassName: settings::CLASS,
            hIcon: HICON(icon.0),
            ..wc
        });
        if Config::is_first_run() {
            autostart::first_run();
            Config::default().save();
        }
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Husch"),
            // Ohne WS_THICKFRAME zeigt DWM statt Acrylic nur eine einfarbige Flaeche.
            WS_POPUP | WS_THICKFRAME,
            0,
            0,
            config::SIZE.0 as i32,
            config::SIZE.1 as i32,
            None,
            None,
            Some(inst),
            None,
        )?;
        let cfg = Config::load();
        lang::set(cfg.lang);
        let games_on = cfg.games;
        // Gleich nach dem Anmelden ist die Grafik vielleicht noch nicht bereit.
        let mut tries = if hidden { 20 } else { 0 };
        let ui = loop {
            match Launcher::new(hwnd, Theme::read(cfg.accent), cfg.glass, cfg.round) {
                Err(_) if tries > 0 => {
                    tries -= 1;
                    std::thread::sleep(Duration::from_millis(500));
                }
                r => break r?,
            }
        };
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let (tx, events) = channel();
        let out = apps::Out { tx, hwnd: hwnd.0 as isize, msg: M_WORK };
        let app = App {
            ui,
            taskbar_created,
            clips: Clips::load(cfg.clip_days, schedule::now()),
            listening: false,
            cfg,
            apps: Vec::new(),
            acts: Vec::new(),
            raw: Vec::new(),
            marks: Marks::load(games_on),
            usage: Usage::load(),
            pins: Pins::load(),
            out: out.clone(),
            events,
            scanned: None,
            loading_icons: false,
            prev: None,
            active: None,
            bound: None,
            busy: Vec::new(),
            draft: None,
            naming: None,
            settings: None,
            menu: None,
            files: Files::new(out.clone()),
            closed: None,
            back: false,
            locating: false,
            hold: false,
            later: None,
            running: None,
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        // Die Aufgabe startet Husch oft noch vor der Taskleiste. Programmliste und Hintergrundbild
        // brauchen aber den Explorer: dann warten, bis er sich meldet, laengstens zehn Sekunden.
        let early = if cfg!(feature = "dry") {
            std::env::var_os("HUSCH_FRUEH").is_some()
        } else {
            FindWindowW(w!("Shell_TrayWnd"), None).is_err()
        };
        if early {
            SetTimer(Some(hwnd), T_EARLY, 10_000, None);
        } else {
            with(App::begin);
        }
        tray::add(hwnd, M_TRAY, "Husch");
        with(|a| {
            // Fehlt der Index, gleich anfangen; sonst warten, bis Windows fertig gestartet ist.
            SetTimer(Some(hwnd), T_INDEX, if a.files.ready() { 90_000 } else { 2_000 }, None);
            a.hotkey();
            let text = a.hotkey_note();
            if !text.is_empty() {
                tray::notify(hwnd, &format!("Hotkey {}", hotkey_name(a.cfg.hotkey)), &text);
            }
        });
        // Beim Autostart unsichtbar bleiben, beim Doppelklick sofort zeigen.
        if !hidden {
            PostMessageW(Some(hwnd), M_OPEN, WPARAM(0), LPARAM(0))?;
        }
        let mut m = MSG::default();
        'run: loop {
            if with(|a| a.moving()) == Some(true) {
                // Eingaben haben Vorrang: erst alles Wartende abarbeiten, dann das naechste Bild.
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        break 'run;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                let _ = DwmFlush();
                if let Some(Err(e)) = with(App::frame)
                    && device_lost(&e)
                {
                    rebuild(hwnd);
                }
            } else {
                // Im Ruhezustand schlaeft das Programm hier.
                if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        APP.with(|a| a.borrow_mut().take());
        Ok(())
    }
}

fn main() {
    if let Err(e) = run() {
        let t = HSTRING::from(say!("Husch konnte nicht starten.\n\n{e}", "Husch could not start.\n\n{e}"));
        unsafe {
            MessageBoxW(None, &t, w!("Husch"), MB_ICONERROR);
        }
    }
}
