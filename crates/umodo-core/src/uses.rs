//! Who uses what: the hotkeys, menus, triggers and groups that call a doo or show a menu. And what follows from it: a name
//! that changes, changes wherever it is used.

use crate::core::Core;
use crate::doos::{Doo, sidecar};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use umodo_formats::doc::File;
use umodo_formats::types::doo::{Doos, Keys, When};
use umodo_formats::types::menu::Menu;

/// One place where something is used.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    /// The app that shows it: "hotkeys", "menus", "triggers", "doos".
    pub app: &'static str,
    pub id: String,
    pub title: String,
    pub icon: String,
}

pub type All = Arc<BTreeMap<String, Vec<Use>>>;

#[derive(Default)]
pub struct Uses(Mutex<(Vec<u64>, All)>);

/// The keys under which a file says what runs.
const DOES: &[&str] = &["does", "does-twice", "does-after", "runs", "program", "doo", "doos", "menu", "caller"];

/// Everything that a part of a file calls: "resize.py", "Umodo.umenu", "umodo:send".
pub fn calls(v: &Value, out: &mut Vec<String>) {
    fn does(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Array(l) => l.iter().for_each(|x| does(x, out)),
            Value::Object(m) => {
                for (k, x) in m {
                    match (k.as_str(), x) {
                        ("doo" | "doos", Value::String(s)) => out.push(s.clone()),
                        ("menu", Value::String(s)) => out.push(format!("{}.umenu", s.trim_end_matches(".umenu"))),
                        ("send" | "types" | "open", _) => out.push(format!("umodo:{}", k.trim_end_matches('s'))),
                        // Values, whatever they are called.
                        ("with", _) => {}
                        _ => calls(x, out),
                    }
                }
            }
            _ => {}
        }
    }
    match v {
        Value::Array(l) => l.iter().for_each(|x| calls(x, out)),
        Value::Object(m) => {
            for (k, x) in m {
                if ["does", "does-twice", "does-after", "runs", "program"].contains(&k.as_str()) { does(x, out) } else if k != "with" { calls(x, out) }
            }
        }
        _ => {}
    }
}

/// Puts another name wherever a file calls `old`.
fn swap(v: &mut Value, old: &str, new: &str) -> bool {
    let mut yes = false;
    match v {
        Value::Array(l) => l.iter_mut().for_each(|x| yes |= swap(x, old, new)),
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if k == "with" {
                    continue;
                }
                let here = DOES.contains(&k.as_str());
                match x {
                    Value::String(s) if here && s.trim_end_matches(".umenu").eq_ignore_ascii_case(old.trim_end_matches(".umenu")) && (k == "menu" || s.eq_ignore_ascii_case(old)) => {
                        *s = if k == "menu" && !s.ends_with(".umenu") { new.trim_end_matches(".umenu").into() } else { new.into() };
                        yes = true;
                    }
                    Value::Array(l) if here => {
                        for x in l {
                            match x {
                                Value::String(s) if s.eq_ignore_ascii_case(old) => {
                                    *s = new.into();
                                    yes = true;
                                }
                                x => yes |= swap(x, old, new),
                            }
                        }
                    }
                    x => yes |= swap(x, old, new),
                }
            }
        }
        _ => {}
    }
    yes
}

fn swap_in<T: umodo_formats::doc::Format + serde::Serialize + serde::de::DeserializeOwned>(p: &Path, old: &str, new: &str) -> Result<bool, String> {
    let mut f = File::<T>::load(p).map_err(|e| e.to_string())?;
    let mut v = serde_json::to_value(&f.data).map_err(|e| e.to_string())?;
    if !swap(&mut v, old, new) {
        return Ok(false);
    }
    f.data = serde_json::from_value(v).map_err(|e| e.to_string())?;
    f.save(p).map(|_| true)
}

impl Core {
    /// By what is called: "resize.py", "umodo:send", "Umodo.umenu".
    pub fn uses(&self) -> All {
        let marks = vec![self.keys.mark(), self.menus.mark(), self.triggers.mark(), self.doos.mark()];
        let mut u = self.uses.0.lock().unwrap();
        if u.0 == marks {
            return u.1.clone();
        }
        let mut m: BTreeMap<String, Vec<Use>> = BTreeMap::new();
        let mut put = |v: &Value, u: Use| {
            let mut l = vec![];
            calls(v, &mut l);
            for n in l {
                let n = self.plain_name(&n);
                let l = m.entry(n).or_default();
                if !l.contains(&u) {
                    l.push(u.clone());
                }
            }
        };
        for b in self.keys.all().all.iter().filter(|b| !b.off && !self.keys.is_of_app(&b.id)) {
            put(&serde_json::to_value(&b.hotkey).unwrap_or_default(), Use { app: "hotkeys", id: b.id.clone(), title: b.hotkey.hotkey.clone().unwrap_or(b.text.clone()), icon: "keyboard".into() });
        }
        for x in self.menus.all.read().unwrap().iter() {
            put(&serde_json::to_value(&*x.doc).unwrap_or_default(), Use { app: "menus", id: x.name.clone(), title: x.title.clone(), icon: x.icon.clone() });
        }
        for x in self.triggers.all.read().unwrap().iter() {
            put(&serde_json::to_value(&x.doc).unwrap_or_default(), Use { app: "triggers", id: x.name.clone(), title: x.title.clone(), icon: "zap".into() });
        }
        for d in self.doos.all.read().unwrap().iter().filter(|d| d.path.extension().is_some_and(|e| e == "udoos")) {
            if let Ok(f) = File::<Doos>::load(&d.path) {
                put(&serde_json::to_value(&f.data).unwrap_or_default(), Use { app: "doos", id: d.name.clone(), title: d.title.clone(), icon: d.icon.clone() });
            }
        }
        *u = (marks, Arc::new(m));
        u.1.clone()
    }

    /// The name that a doo has in lists, however it is called.
    fn plain_name(&self, n: &str) -> String {
        if n.contains(':') || n.ends_with(".umenu") { n.into() } else { self.doos.get(n).map_or(n.into(), |d| d.name) }
    }

    pub fn uses_of(&self, name: &str) -> Vec<Use> {
        self.uses().get(name).cloned().unwrap_or_default()
    }

    /// Everything of one's own that calls `old` calls `new` from now on. How many files changed.
    pub fn call_it(&self, old: &str, new: &str) -> usize {
        let mut n = 0;
        for (kind, end) in [("hotkeys", "ukeys"), ("menus", "umenu"), ("triggers", "uwhen"), ("doos", "udoos")] {
            for p in crate::home::files(&self.home.assets(kind), &[end], &[]) {
                let r = match kind {
                    "hotkeys" => swap_in::<Keys>(&p, old, new),
                    "menus" => swap_in::<Menu>(&p, old, new),
                    "triggers" => swap_in::<When>(&p, old, new),
                    _ => swap_in::<Doos>(&p, old, new),
                };
                n += usize::from(r == Ok(true));
            }
        }
        n
    }

    /// Gives a doo's file another name, and says so wherever it is used. The new name of the doo.
    pub fn rename_doo(&self, d: &Doo, to: &str) -> Result<String, String> {
        if !d.from.is_empty() {
            return Err(format!("It belongs to {}", metalcore::theme::pretty(&d.from)));
        }
        let ext = d.path.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
        let stem = clean(to.trim().trim_end_matches(&ext));
        if stem.is_empty() {
            return Err("It needs a name".into());
        }
        let p = d.path.with_file_name(format!("{stem}{ext}"));
        if p == d.path {
            return Ok(d.name.clone());
        }
        if p.exists() && !p.to_string_lossy().eq_ignore_ascii_case(&d.path.to_string_lossy()) {
            return Err(format!("There is already a \"{stem}{ext}\""));
        }
        std::fs::rename(&d.path, &p).map_err(|e| e.to_string())?;
        let side = sidecar(&d.path);
        if side.exists() {
            std::fs::rename(side, sidecar(&p)).map_err(|e| e.to_string())?;
        }
        let new = format!("{stem}{ext}");
        // A title of its own stays.
        if d.doc.head.title.as_deref().is_some_and(|t| t == metalcore::theme::pretty(d.path.file_stem().unwrap_or_default().to_string_lossy().as_ref())) {
            let mut n = Doo::read(&p, &self.home.assets("doos"), "");
            n.title = metalcore::theme::pretty(&stem);
            let _ = self.doos.save(&n);
        }
        self.call_it(&d.name, &new);
        self.reload();
        Ok(new)
    }

    /// A copy of a doo that is one's own: "resize (2).py".
    pub fn copy_doo(&self, d: &Doo) -> Result<String, String> {
        let folder = if d.from.is_empty() { d.path.parent().unwrap_or(Path::new("")).to_path_buf() } else { self.home.assets("doos") };
        let (stem, ext) = (d.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), d.path.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())));
        let p = free_name(&folder, &stem, &ext);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        std::fs::copy(&d.path, &p).map_err(|e| e.to_string())?;
        if sidecar(&d.path).exists() {
            std::fs::copy(sidecar(&d.path), sidecar(&p)).map_err(|e| e.to_string())?;
        }
        self.reload();
        Ok(p.file_name().unwrap_or_default().to_string_lossy().into_owned())
    }

    /// Files go to the trash of the system; where there is none, they are deleted.
    pub fn throw_away(&self, p: &Path) -> Result<(), String> {
        if self.sys.trash(p).is_ok() {
            return Ok(());
        }
        let bin = self.home.local("trash");
        std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        std::fs::rename(p, bin.join(p.file_name().unwrap_or_default())).map_err(|e| e.to_string())
    }
}

/// A name as a file may be called.
pub fn clean(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    t.trim_end_matches(['.', ' ']).to_string()
}

/// "resize.py", or "resize (2).py" with the lowest number that is free.
pub fn free_name(folder: &Path, stem: &str, ext: &str) -> PathBuf {
    let base = stem.rsplit_once(" (").filter(|x| x.1.strip_suffix(')').is_some_and(|n| n.parse::<u32>().is_ok())).map_or(stem, |x| x.0);
    let first = folder.join(format!("{stem}{ext}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| folder.join(format!("{base} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_are_found_and_changed_wherever_something_runs() {
        let mut v = json!({
            "keys": [
                {"hotkey": "F2", "does": "resize.py", "title": "resize.py"},
                {"hotkey": "F3", "does": {"menu": "Files"}, "does-twice": ["Resize.py", {"doo": "a.py", "with": {"does": "x"}}]},
                {"hotkey": "F4", "does": {"send": "Ctrl+C"}}
            ],
            "layout": {"row": [{"button": "Go", "does": "resize.py"}]}
        });
        let mut l = vec![];
        calls(&v, &mut l);
        assert_eq!(l, ["resize.py", "Files.umenu", "Resize.py", "a.py", "umodo:send", "resize.py"]);
        assert!(swap(&mut v, "resize.py", "small.py"));
        assert_eq!(v["keys"][0]["does"], "small.py");
        assert_eq!(v["keys"][0]["title"], "resize.py");
        assert_eq!(v["keys"][1]["does-twice"][0], "small.py");
        assert_eq!(v["layout"]["row"][0]["does"], "small.py");
        assert!(swap(&mut v, "Files.umenu", "Papers.umenu"));
        assert_eq!(v["keys"][1]["does"]["menu"], "Papers");
    }
}
