//! What the other core apps keep, as results of the Explorer: apps, doos, hotkeys, menus, triggers, plugins, themes,
//! bridges, contexts and settings.

use crate::{bridges, doos, hotkeys, kit, menus, triggers};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use umodo_core::core;
use umodo_explore::*;
use umodo_formats::time::Now;
use umodo_sdk::Waker;

/// Their names, titles and icons, and the app that each belongs to.
pub const KINDS: &[(&str, &str, &str, &str)] = &[
    ("app", "Apps", "layout-grid", "moapps"),
    ("doo", "Doos", "play", "doos"),
    ("hotkey", "Hotkeys", "keyboard", "hotkeys"),
    ("hotstring", "Hotstrings", "text-cursor-input", "hotkeys"),
    ("menu", "Menus", "square-menu", "menus"),
    ("trigger", "Triggers", "zap", "triggers"),
    ("context", "Contexts", "crosshair", "hotkeys"),
    ("plugin", "Plugins", "puzzle", "plugins"),
    ("theme", "Themes", "palette", "themes"),
    ("bridge", "Bridges", "plug", "bridges"),
    ("setting", "Settings", "settings", "settings"),
];

/// The app that a kind of things belongs to.
pub fn app_of(kind: &str) -> Option<&'static str> {
    let k = match kind { "group" | "operator" | "program" => "doo", k => k };
    KINDS.iter().find(|x| x.0 == k).map(|x| x.3)
}

pub struct Things {
    list: Listed,
    marks: kit::Marks,
    pics: menus::Pics,
}

impl Default for Things {
    fn default() -> Self {
        Things { list: Listed::new(vec![], vec![], &[Tree::Folders, Tree::Tags, Tree::Contexts]), marks: Default::default(), pics: Default::default() }
    }
}

impl Things {
    pub fn start(&mut self, w: Waker) {
        self.pics.start(w);
    }

    pub fn keep(&mut self) {
        self.pics.take();
        let c = core();
        let apps = c.apps.read().unwrap().len() as u64;
        if self.marks.new(&[c.keys.mark(), c.doos.mark(), c.menus.mark(), c.triggers.mark(), c.bridges.mark(), c.packages.mark.load(Ordering::Relaxed), c.settings.mark(), c.log.mark.load(Ordering::Relaxed), self.pics.mark(), apps]) {
            let l = self.all();
            self.list.set(l);
        }
    }

    fn all(&mut self) -> Vec<Item> {
        let c = core();
        let mut l: Vec<Item> = vec![];
        for m in c.apps.read().unwrap().iter().filter(|m| m.name != "umodo") {
            l.push(Item::new("app", format!("app/{}", m.name), &m.title, &m.icon).hue(m.hue).info("about", m.about.clone()).info("of", "Umodo").info("name", m.name.clone()));
        }
        l.extend(hotkeys::items(&c.keys.all()));
        l.extend(doos::items().0);
        l.extend(menus::items(&mut self.pics));
        l.extend(triggers::items());
        l.extend(bridges::items().into_iter().filter(|i| i.kind == "bridge" && !i.dim));
        for p in c.installed().iter().filter(|p| p.kind == "plugin") {
            l.push(Item::new("plugin", format!("plugin/{}", p.name), p.manifest.head.title.clone().unwrap_or(p.name.clone()), "puzzle").dim(p.off).info("version", p.version.clone()).info("state", if p.off { "off" } else { "on" }));
        }
        for (name, title, _) in umodo_core::services::themes(c) {
            l.push(Item::new("theme", format!("theme/{name}"), title, "palette").info("name", name));
        }
        let mut used: std::collections::HashMap<String, usize> = Default::default();
        for b in &c.keys.all().all {
            let mut l: Vec<&str> = b.when.iter().filter_map(|w| match w { umodo_formats::types::run::Context::Name(n) => Some(n.trim_start_matches('!')), _ => None }).collect();
            l.sort();
            l.dedup();
            l.into_iter().for_each(|n| *used.entry(n.to_string()).or_default() += 1);
        }
        for (name, title, about) in c.contexts() {
            let (of, icon) = kit::who(name.split(':').next().unwrap_or(""));
            let n = used.get(&name).copied().unwrap_or(0);
            l.push(Item::new("context", format!("context/{name}"), title, &icon).at(of.clone()).info("name", name).info("of", of).info("about", about).info("used", json!(n)));
        }
        for (app, title, s) in c.settings.all() {
            let v = c.settings.get(&app, &s.name);
            l.push(Item::new("setting", format!("setting/{app}/{}", s.name), &s.title, "settings").at(format!("{title}/{}", s.group)).info("about", s.about.clone()).info("of", title).info("value", if v.is_string() { v } else { json!(v.to_string()) }));
        }
        l
    }

    pub fn infos(&self, kind: &str) -> Vec<InfoKind> {
        let text = |n: &str, t: &str, i: &str, w: f32| InfoKind::text(n, t, i).wide(w);
        let mut l = match kind {
            "hotkey" | "hotstring" => hotkeys::infos(),
            "doo" => doos::infos(),
            "menu" => menus::infos(),
            "trigger" => triggers::infos(),
            "bridge" => vec![text("state", "State", "plug-zap", 110.0), text("version", "Version", "tag", 90.0), text("about", "Description", "align-left", 300.0)],
            "plugin" => vec![text("state", "State", "power", 80.0), text("version", "Version", "tag", 90.0)],
            "context" => vec![text("name", "Name", "code-xml", 200.0), text("of", "From", "package", 120.0).filter(), InfoKind::new("used", "Hotkeys", "keyboard", Shown::Number(String::new())), text("about", "Description", "align-left", 300.0)],
            "setting" => vec![text("value", "Value", "sliders-horizontal", 140.0), text("of", "From", "package", 110.0).filter(), text("about", "Description", "align-left", 320.0)],
            _ => vec![text("about", "Description", "align-left", 340.0), text("of", "From", "package", 110.0).filter().unseen(), text("name", "Name", "code-xml", 130.0).unseen()],
        };
        // They are changed in their own apps.
        l.iter_mut().for_each(|k| k.edit = false);
        l
    }

    pub fn mark(&self) -> u64 {
        self.list.mark()
    }

    pub fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        let mut a = ask.clone();
        if a.kind == "doo" {
            a.kind = String::new();
            a.find = format!("<@doo | @group | @program | @operator> {}", a.find);
        }
        self.list.find(&a, now)
    }

    pub fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        self.list.below(tree, path)
    }

    pub fn values(&mut self, kind: &str, info: &str) -> Vec<(serde_json::Value, usize)> {
        let mut m: Vec<(serde_json::Value, usize)> = vec![];
        for i in self.list.items().iter().filter(|i| app_of(&i.kind) == app_of(kind)) {
            let l = match i.get(info) { serde_json::Value::Array(a) => a, serde_json::Value::Null => continue, v => vec![v] };
            for v in l {
                match m.iter_mut().find(|x| x.0 == v) { Some(x) => x.1 += 1, None => m.push((v, 1)) }
            }
        }
        m.sort_by_key(|x| std::cmp::Reverse(x.1));
        m
    }

    pub fn get(&self, id: &str) -> Option<Item> {
        self.list.get(id)
    }
}
