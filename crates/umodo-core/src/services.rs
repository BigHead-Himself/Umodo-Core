//! What apps can ask for with `cx.call`, and the settings of Umodo itself.

use crate::core::Core;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use umodo_formats::types::run::Does;
use umodo_host::{Look, Services, SetBy, Setting};

pub fn settings() -> Vec<Setting> {
    let c = |l: &[&str]| SetBy::Choice(l.iter().map(|s| s.to_string()).collect());
    let n = |min, max, step, unit: &str| SetBy::Number { min, max, step, unit: unit.into() };
    let mut l = vec![
        Setting::new("Look", "mode", "Light or dark", "The look of all windows and menus.", c(&["dark", "light", "system", "time"]), "dark"),
        Setting::new("Look", "light-hours", "Light between", "For the choice \"time\": the hours of the day that are light.", SetBy::Text, "7-19"),
        Setting::new("Look", "theme", "Theme", "The theme that everything follows. The app Themes has more of them.", SetBy::Text, "Umodo"),
        Setting::new("Look", "zoom", "Size of everything", "Text, buttons and the space between them.", n(60.0, 200.0, 5.0, "%"), 100),
        Setting::new("Look", "tips", "Tips", "What a tooltip shows: only the name, or also what it is for and its hotkey.", c(&["full", "short", "off"]), "full"),
        Setting::new("Look", "movements", "Movements", "Boxes, areas and switches move to where they go, so that one can follow them. Without it, they are there at once. \"system\": as it is set for all programs.", c(&["system", "on", "off"]), "system"),
        Setting::new("Look", "keys-in-buttons", "Hotkeys in buttons", "Apps that are used with many hotkeys, such as Drawdoo, show them in their buttons. The tooltips of all apps name them.", SetBy::Switch, true),
        Setting::new("Windows", "start-with-system", "Start with the computer", "Umodo is there as soon as somebody logs in.", SetBy::Switch, true),
        Setting::new("Windows", "in-programs", "In the menu of programs", "The Start menu on Windows. On Linux the icon of Umodo's windows comes from there too.", SetBy::Switch, true),
        Setting::new("Windows", "newest", "Always open the newest versions", "Umodo.exe starts the newest version of Umodo that is here, with the newest one of each app. Without it, everything stays at the version that was chosen last.", SetBy::Switch, false).restart(),
        Setting::new("Windows", "restore", "Open as it was", "Windows, tabs and what was in them come back.", SetBy::Switch, true),
        Setting::new("Windows", "stay", "Keep running without windows", "Hotkeys, menus and triggers go on. An icon beside the clock ends it.", SetBy::Switch, true),
        Setting::new("Windows", "tips-bar", "Tips bar", "The line at the bottom that says what the mouse and the keys do here.", SetBy::Switch, true),
        Setting::new("Windows", "messages", "Messages of the system", "Reminders come as messages of the system while another program is in front. Without them they wait in Umodo's window.", SetBy::Switch, true),
        Setting::new("Windows", "most-memory", "Ask about memory above", "Once Umodo and its apps take more than this, it says so, and which app to stop. The list of all files isn't counted. 0: it never asks.", n(0.0, 64.0, 0.5, "GB"), 2),
        Setting::new("Windows", "sounds", "Sounds", "A pause that is over, a timer that has run out.", SetBy::Switch, true),
        Setting::new("Hotkeys", "hotkeys-on", "Hotkeys in all programs", "Without them, only those in Umodo's own windows work.", SetBy::Switch, true),
        Setting::new("Hotkeys", "hold-time", "Longest press", "A key that is held longer than this isn't tapped. For a button of the mouse, it is a little less.", n(150.0, 800.0, 10.0, "ms"), 350),
        Setting::new("Menus", "menu-theme", "Theme of menus", "For menus that have none of their own. Empty: as everything else.", SetBy::Text, ""),
        Setting::new("Menus", "menu-background", "Behind menus", "A picture for menus that have none of their own. Empty: what is on the screen.", SetBy::Text, ""),
        Setting::new("Menus", "menu-screenshot", "See through menus", "What is behind a menu shines through, blurred and darkened.", SetBy::Switch, true),
        Setting::new("Menus", "menu-moves-mouse", "Move the mouse to the menu", "When there is no room at the mouse, the mouse goes where the menu fits.", SetBy::Switch, true),
        Setting::new("Clipboard", "clipboard-history", "Keep what was copied", "The last things that were copied, for menus. Passwords that programs mark as such are left out.", SetBy::Switch, true),
        Setting::new("Clipboard", "clipboard-most", "How many", "Older ones are forgotten, except those that are pinned.", n(10.0, 2000.0, 10.0, ""), 200),
        Setting::new("Doos", "doos-without", "Folders that are left out", "Files and folders whose names have one of these in them, separated by commas.", SetBy::Text, "!,node_modules,__pycache__"),
        Setting::new("Doos", "editor", "Editor for code", "The program that opens a doo's code. Empty: Umodo's own.", SetBy::Text, ""),
        Setting::new("Time", "stands-at", "Stand still at", "For demonstrations and tests: everything goes by this moment, as 2026-11-18T14:30, instead of the clock.", SetBy::Text, ""),
        Setting::new("Privacy", "searches-kept", "Earlier searches", "The clock beside a search lists them, also after a restart. So much room they may take for each app; the oldest make room. 0 keeps none.", n(0.0, 200.0, 5.0, "MB"), 10),
        Setting::new("Privacy", "ask-permissions", "Ask before a package may do more", "Packages say what they need; new needs are asked for once.", SetBy::Switch, true),
        Setting::new("Privacy", "catalog", "Look for updates", "Once a day, the catalogue is asked for newer versions.", SetBy::Switch, true),
        Setting::new("Privacy", "updates", "Install updates by themselves", "Those that ask for something new wait until somebody has allowed it.", SetBy::Switch, true),
    ];
    if cfg!(any(target_os = "android", target_os = "ios")) {
        l.retain(|s| !["newest", "start-with-system", "in-programs", "stay", "most-memory", "tips-bar", "hotkeys-on", "menu-moves-mouse"].contains(&s.name.as_str()));
    }
    l
}

/// Whether everything is light now: as it is set, as the system wants it, or by the time of the day.
pub fn is_light(core: &Core) -> bool {
    match core.settings.text("umodo", "mode").as_str() {
        "light" => true,
        "system" => core.sys.light().unwrap_or(false),
        "time" => {
            let s = core.settings.text("umodo", "light-hours");
            let (a, b) = s.split_once('-').and_then(|(a, b)| Some((a.trim().parse::<i8>().ok()?, b.trim().parse::<i8>().ok()?))).unwrap_or((7, 19));
            (a..b).contains(&core.now().local().hour())
        }
        _ => false,
    }
}

/// Whether nothing moves by itself: as it is set, or as the system wants it.
pub fn is_still(core: &Core) -> bool {
    match core.settings.text("umodo", "movements").as_str() {
        "on" => false,
        "off" => true,
        _ => core.sys.still().unwrap_or(false),
    }
}

/// The theme that is chosen, as the files that it is made of, and those of apps that have one of their own.
pub fn look(core: &Core) -> Look {
    let name = core.trying.read().unwrap().clone().unwrap_or_else(|| core.settings.text("umodo", "theme"));
    let mut l = look_of(core, &name);
    l.keys = core.settings.is_on("umodo", "keys-in-buttons");
    l.tips = core.settings.text("umodo", "tips");
    l.still = is_still(core);
    if let Value::Object(m) = core.settings.get("umodo", "themes-for") {
        l.own = m.iter().filter_map(|(a, n)| Some((a.clone(), look_of(core, n.as_str()?).files))).collect();
    }
    l
}

/// A theme by its name, as the files that it is made of.
pub fn look_of(core: &Core, name: &str) -> Look {
    look_in(core, name, is_light(core))
}

/// The same, for a light or a dark room.
pub fn look_in(core: &Core, name: &str, light: bool) -> Look {
    let mut l = Look { light, ..Default::default() };
    if name.is_empty() || name == "Umodo" {
        return l;
    }
    let all = themes(core);
    // A theme that is only dark can name the one that goes with it for light rooms, and the other way round.
    let said = |t: &(String, String, PathBuf), k: &str| serde_json::from_str::<Value>(&t.1).ok().and_then(|v| v[k].as_str().or(v["infos"][k].as_str()).map(str::to_string));
    let t = all.iter().find(|t| t.0 == name);
    let other = t.filter(|t| said(t, "scheme").is_some_and(|s| (s == "light") != l.light)).and_then(|t| said(t, "goes-with")).and_then(|n| all.iter().find(|t| t.0 == n));
    if let Some(t) = other.or(t).cloned() {
        // What it is based on comes first.
        let mut chain = vec![t.1.clone()];
        let mut at = t.1;
        for _ in 0..8 {
            let Some(b) = serde_json::from_str::<Value>(&at).ok().and_then(|v| v["base"].as_str().map(str::to_string)) else { break };
            let Some(t) = themes(core).into_iter().find(|t| t.0 == b) else { break };
            chain.insert(0, t.1.clone());
            at = t.1;
        }
        l.files = chain;
    }
    l
}

/// Where somebody's own themes are.
pub fn own_themes(core: &Core) -> PathBuf {
    core.home.stuff().join("setup/theme")
}

/// Names, texts and paths of the themes that are there.
pub fn themes(core: &Core) -> Vec<(String, String, PathBuf)> {
    let mut roots = vec![own_themes(core)];
    roots.extend(core.home.all("themes").into_iter().map(|t| t.0));
    let mut out: Vec<(String, String, PathBuf)> = vec![];
    for r in roots {
        for p in crate::home::files(&r, &["ulook"], &[]) {
            let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if let Ok(s) = std::fs::read_to_string(&p) && !out.iter().any(|o| o.0 == n) {
                out.push((n, s, p));
            }
        }
    }
    out
}

/// What the apps of this process and those in processes of their own are given.
pub struct For(pub Arc<Core>, pub String);

impl Services for For {
    fn call(&self, what: &str, with: Value) -> Result<Value, String> {
        call(&self.0, &self.1, what, with)
    }
}

pub fn call(core: &Arc<Core>, who: &str, what: &str, with: Value) -> Result<Value, String> {
    let t = |k: &str| with[k].as_str().unwrap_or("").to_string();
    let app = || if with["app"].is_string() { t("app") } else { who.to_string() };
    core.may(who, what)?;
    let path = || -> PathBuf { let p = t("path"); if Path::new(&p).is_absolute() { p.into() } else { core.home.stuff().join(p) } };
    Ok(match what {
        // Umodo was started once more: its window comes to the front, or there is a new one.
        // Something has changed the files of the main folder: packages, settings, doos, hotkeys, menus.
        "reload" => { core.read_again(); Value::Null }
        "front" => {
            core.window(|s| match s.windows.iter().rev().find(|w| !w.popup).map(|w| w.id) {
                Some(w) => s.asks.push(umodo_shell::Ask::Front(w)),
                None => { s.open_window("launcher"); }
            });
            Value::Null
        }
        "quit" => {
            core.window(|s| s.asks.push(umodo_shell::Ask::End));
            Value::Null
        }
        "open-app" => {
            let (a, k, state) = (t("app"), t("area"), with["state"].clone());
            if core.of(&a, |_| ()).is_none() {
                return Err(format!("There is no app \"{a}\""));
            }
            core.window(move |s| if state.is_null() { s.open_or_focus(&a, &k, "") } else { s.open(&a, &k, umodo_host::How::Best, None, state); });
            Value::Null
        }
        "setting" => core.settings.get(&app(), &t("name")),
        "set" => {
            let by = if who.is_empty() { "umodo".into() } else { format!("app:{who}") };
            core.settings.set_by(&app(), &t("name"), Some(with["value"].clone()).filter(|v| !v.is_null()), &by)?;
            Value::Null
        }
        "settings" => core.settings.json(&app()),
        "run" => {
            let d: Does = serde_json::from_value(with["does"].clone()).map_err(|e| e.to_string())?;
            let m = with["with"].as_object().cloned().unwrap_or_default();
            if with["wait"] == true {
                return core.run_now(&d, &m).map(Value::Object);
            }
            core.run(&d, m);
            Value::Null
        }
        "doos" => json!(core.doos.all.read().unwrap().iter().filter(|d| !d.twice).map(|d| json!({"name": d.name, "title": d.title, "icon": d.icon, "about": d.about, "at": d.at, "inputs": d.inputs, "outputs": d.outputs})).collect::<Vec<_>>()),
        "open" => {
            core.open_any(&t("path"))?;
            Value::Null
        }
        "load" => core.load(),
        // How things are now, for tries and for programs beside Umodo.
        "world" => {
            let (app, window, field, said) = { let w = core.world.read().unwrap(); (w.app.clone(), w.window.clone(), w.text_field, w.said.iter().cloned().collect::<std::collections::BTreeSet<_>>()) };
            json!({"app": app, "window": window, "text-field": field, "contexts": said, "hotkeys": core.hooked.load(std::sync::atomic::Ordering::Relaxed), "menus": *core.menus.open.read().unwrap(), "helpers": core.helpers.all(), "mouse": core.sys.mouse(), "idle": core.sys.idle().map(|d| d.as_secs_f32()),
                "windows": core.sys.windows().iter().map(|w| json!({"id": w.id, "app": w.app, "title": w.title, "rect": w.rect})).collect::<Vec<_>>()})
        }
        "contexts" => json!(core.contexts().into_iter().map(|c| json!({"name": c.0, "title": c.1, "about": c.2})).collect::<Vec<_>>()),
        "say-contexts" => {
            core.say(who, with["contexts"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect());
            Value::Null
        }
        // What is done for an app while it doesn't run. Without an app: what was left by which one.
        "meanwhile" if who.is_empty() => core.left(),
        "meanwhile" => {
            core.leave(who, serde_json::from_value(with).map_err(|e| e.to_string())?);
            Value::Null
        }
        // Whether the app's own program is there that goes on without it (`helpers`). With `starts`, it is started if it isn't.
        "helper" => {
            if let Some(l) = with["starts"].as_array().filter(|_| !core.helpers.is_there(who)) {
                core.start_helper(who, &l.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>())?;
            }
            json!({"there": core.helpers.is_there(who)})
        }
        "event" => {
            core.triggers.heard(core, &t("event"), with["with"].as_object().unwrap_or(&Map::new()));
            Value::Null
        }
        "folder" => json!(match t("of").as_str() { "spaces" => core.home.spaces(), "drawdoos" => core.home.drawdoos(), "recodoos" => core.home.recodoos(), "stuff" | "" => core.home.stuff(), "local" => core.home.local(who), k => core.home.assets(k) }.to_string_lossy()),
        "read" => json!(std::fs::read_to_string(path()).map_err(|e| e.to_string())?),
        "write" => {
            let p = path();
            if !p.starts_with(&core.home.root) {
                return Err("Only files in the main folder can be written this way".into());
            }
            std::fs::create_dir_all(p.parent().unwrap_or(&p)).and_then(|_| std::fs::write(&p, t("text"))).map_err(|e| e.to_string())?;
            Value::Null
        }
        "trash" => {
            core.sys.trash(&path())?;
            Value::Null
        }
        "copy" => {
            core.sys.copy(&crate::sys::Clip::text(t("text")))?;
            Value::Null
        }
        "clip" => json!(core.sys.clip().and_then(|c| c.text)),
        // The picture on the clipboard as a file. False: there is none.
        "clip-picture" => {
            let Some(p) = core.sys.clip().and_then(|c| c.picture) else { return Ok(json!(false)) };
            std::fs::write(t("to"), metalcore::render::png(&p)).map_err(|e| e.to_string())?;
            json!(true)
        }
        // A picture or a film that stands for something of the app: a copy of it in the user's folder, so that it stays when the
        // first one goes. The answer is where that is, from the user's folder on.
        "keep-picture" => json!(crate::pictures::keep(&core.home.stuff(), &app(), &path())?),
        // How wide and how high a picture is, without reading all of it.
        "picture-size" => {
            let i = image::ImageReader::open(path()).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?;
            json!(i.into_dimensions().map_err(|e| e.to_string())?)
        }
        "copy-picture" => {
            let i = image::open(path()).map_err(|e| e.to_string())?.to_rgba8();
            let p = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
            core.sys.copy(&crate::sys::Clip { picture: Some(std::sync::Arc::new(p)), ..Default::default() })?;
            Value::Null
        }
        "toast" => {
            core.toast(&t("icon"), t("text"));
            Value::Null
        }
        // A line over the windows of all programs, as `Say::Note`.
        "note" => {
            let (who, n) = (app(), serde_json::from_value(with).map_err(|e| e.to_string())?);
            core.window(move |s| s.note(&who, n));
            Value::Null
        }
        // With `open`, a click on it opens that file or page.
        "remind" => {
            core.remind_of(&t("icon"), &t("title"), &t("text"), &t("open"));
            Value::Null
        }
        // The screen that a place is on, or the mouse: what bars leave of it and the whole of it, in pixels of the desktop, and
        // how many of them a point has.
        "screen" => {
            let at = with["at"].as_array().and_then(|a| Some((a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32)));
            let s = core.sys.screen(at.unwrap_or_else(|| core.sys.mouse()));
            json!({"work": s.work, "whole": s.whole, "scale": s.scale})
        }
        // What somebody dictates into a field. The app that hears it says here how far it is, and the field looks.
        "dictation" => {
            let mut d = core.dictation.lock().unwrap();
            if let Some(v) = with.get("is") {
                d.clone_from(v);
            }
            d.clone()
        }
        // Whether recordings of the screen show the pop-ups of an app, and what was opened from them.
        "in-recordings" => {
            let (who, on) = (app(), with["on"] != false);
            core.window(move |s| { s.in_recordings.insert(who, on); });
            Value::Null
        }
        "sound" => {
            core.sound(&t("name"))?;
            Value::Null
        }
        // The apps that are there now.
        "apps" => json!(core.apps.read().unwrap().iter().map(|m| json!({"name": m.name, "title": m.title, "icon": m.icon})).collect::<Vec<_>>()),
        "installed" => json!(core.installed().iter().map(|i| json!({"name": i.name, "kind": i.kind, "version": i.version, "off": i.off})).collect::<Vec<_>>()),
        o => {
            // Tracks, boxes and searches answer for themselves.
            let l = core.more.read().unwrap();
            let Some(f) = l.iter().find(|f| o.split_once('.').is_some_and(|x| x.0 == f.0)) else { return Err(format!("There is no service \"{o}\"")) };
            let f = f.1.clone();
            drop(l);
            return f(core, who, o, with);
        }
    })
}
