//! Saved searches (`.seek` files, in folders) and quick filters. All areas of an app share them.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use umodo_formats::doc::File;
use umodo_formats::types::common::Head;
use umodo_formats::types::info::{Filter, Search, Seek, Show, View, ViewKind};

#[derive(Clone, Debug, Default)]
pub struct Saved {
    pub name: String,
    pub icon: String,
    pub about: String,
    pub seek: Seek,
    /// A view that the app brings itself.
    pub extra: Option<String>,
    /// Where it is saved. Those that an app comes with have none.
    pub path: Option<PathBuf>,
    /// The folder it is in, from the folder of all of them on: "Work/Old".
    pub folder: String,
    /// When it was made, in microseconds.
    pub made: i64,
}

impl Saved {
    /// One that comes with the app. `find`: the search; `show`: infos, with `;` between them.
    pub fn new(name: &str, icon: &str, view: ViewKind, find: &str, show: &str) -> Saved {
        let mut seek = Seek { head: Head::new("seek", 1), ..Default::default() };
        seek.search = Some(Search { find: (!find.is_empty()).then(|| find.into()), ..Default::default() });
        seek.show = show.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|s| Show::Info(s.into())).collect();
        seek.view = Some(View { r#as: Some(view), ..Default::default() });
        Saved { name: name.into(), icon: icon.into(), seek, ..Default::default() }
    }
    pub fn about(mut self, s: &str) -> Self {
        self.about = s.into();
        self
    }
    fn view(&mut self) -> &mut View {
        self.seek.view.get_or_insert_with(Default::default)
    }
    pub fn sort(mut self, by: &str) -> Self {
        // "-date" is short for "date desc".
        self.view().sort = by.split(';').map(str::trim).map(|s| s.strip_prefix('-').map_or(s.to_string(), |s| format!("{s} desc"))).collect();
        self
    }
    pub fn group(mut self, by: &str) -> Self {
        self.view().group = by.split(';').map(|s| s.trim().into()).collect();
        self
    }
    pub fn size(mut self, s: f64) -> Self {
        self.view().size = Some(s);
        self
    }
    /// For graphs and lanes.
    pub fn axes(mut self, x: &str, y: &str) -> Self {
        let v = self.view();
        v.x = (!x.is_empty()).then(|| x.into());
        v.y = y.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        self
    }
    pub fn color(mut self, c: &str) -> Self {
        self.view().color = Some(c.into());
        self
    }
    /// Shown by the app itself.
    pub fn extra(mut self, name: &str) -> Self {
        self.extra = Some(name.into());
        self
    }

    /// What tells it from all others: its path in the folder, or its name if the app brings it.
    pub fn id(&self) -> String {
        match (&self.path, self.folder.is_empty()) {
            (None, _) => self.name.clone(),
            (_, true) => format!("{}.seek", self.name),
            _ => format!("{}/{}.seek", self.folder, self.name),
        }
    }

    /// Whether it saves the search, the infos, the view, and the panels.
    pub fn parts(&self) -> [bool; 4] {
        let s = &self.seek;
        [s.search.is_some(), !s.show.is_empty(), s.view.is_some() || self.extra.is_some(), s.ui.is_some()]
    }
    /// The type of things that it is for, as its search says.
    pub fn kind(&self) -> &str {
        if let Some(k) = &self.seek.item {
            return k;
        }
        let find = self.seek.search.as_ref().and_then(|s| s.find.as_deref()).unwrap_or("").trim_start();
        find.strip_prefix('@').and_then(|s| s.split_whitespace().next()).unwrap_or("")
    }

    /// Whether it asks for all things of its type, or for nothing: then it is only a way to look at them.
    pub fn asks_all(&self) -> bool {
        self.seek.search.as_ref().is_none_or(|s| {
            let find = s.find.as_deref().unwrap_or("").trim();
            (find.is_empty() || find.strip_prefix('@') == Some(self.kind())) && s.filters.is_empty() && s.r#in.is_empty()
        })
    }
}

/// What the parts of a saved search are called, and their hues.
pub const PARTS: [(&str, f32); 4] = [("Search", 212.0), ("Infos", 140.0), ("View", 35.0), ("Panels", 285.0)];

#[derive(Default)]
pub struct Shelf {
    pub folder: Option<PathBuf>,
    pub seeks: Vec<Saved>,
    /// The folders that they are in: "Work", "Work/Old".
    pub folders: Vec<String>,
    pub filters: Vec<Filter>,
    /// How often each was opened, and how many things it found the last time.
    counts: BTreeMap<String, (u64, u64)>,
    /// How each type of things was looked at last, and whether that has to be written down.
    looks: (BTreeMap<String, Last>, bool),
    undo: Option<Undo>,
    /// What was searched before, in all areas of the app.
    pub past: crate::past::Past,
    /// Another number when something has changed.
    pub mark: u64,
}

/// How things are looked at: the view with its order and its options, and the infos that are shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub show: Vec<Show>,
}

impl Last {
    pub fn is(&self, l: &Last) -> bool {
        self.show == l.show && self.view.clone().unwrap_or_default() == l.view.clone().unwrap_or_default()
    }

    /// Only what somebody changed since things were looked at like `lent`. The rest is as in `base`.
    pub fn since(&self, lent: &Last, base: &Last) -> Last {
        let part = |l: &Last| json!({ "view": l.view.clone().unwrap_or_default(), "show": l.show });
        fn go(now: &Value, lent: &Value, base: &Value) -> Value {
            if now == lent {
                return base.clone();
            }
            // Each option for itself.
            let (Value::Object(n), l, b) = (now, lent.as_object().cloned().unwrap_or_default(), base.as_object().cloned().unwrap_or_default()) else { return now.clone() };
            let names: std::collections::BTreeSet<&String> = n.keys().chain(l.keys()).chain(b.keys()).collect();
            let of = |m: &serde_json::Map<String, Value>, k: &String| m.get(k).cloned().unwrap_or_default();
            names.into_iter().map(|k| (k.clone(), go(&of(n, k), &of(&l, k), &of(&b, k)))).filter(|x| !x.1.is_null()).collect::<serde_json::Map<_, _>>().into()
        }
        serde_json::from_value(go(&part(self), &part(lent), &part(base))).unwrap_or_else(|_| self.clone())
    }
}

/// What takes the last change back.
enum Undo {
    /// What is called the first now was called the second.
    Put(String, String),
    /// Files and folders as they were: what was in them, or that they weren't there. A folder has no content.
    Files(Vec<(String, Option<Option<Vec<u8>>>)>),
    Filters(Vec<Filter>),
}

/// A name as a file may be called.
pub fn file_name(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    let t = t.trim_end_matches(['.', ' ']).to_string();
    if t.is_empty() { "Unnamed".into() } else { t }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.into() } else { format!("{folder}/{name}") }
}

const FILTERS: &str = "_filters.seek";
const COUNTS: &str = "_visits.json";
const LOOKS: &str = "_looks.json";

impl Shelf {
    /// Those that an app brings, and those in its folder.
    pub fn load(folder: Option<&Path>, seeks: Vec<Saved>, filters: Vec<Filter>) -> Shelf {
        let mut s = Shelf { folder: folder.map(Path::to_path_buf), filters, seeks, ..Default::default() };
        s.reload();
        s
    }

    /// Reads the files again.
    pub fn reload(&mut self) {
        self.seeks.retain(|s| s.path.is_none());
        self.folders.clear();
        self.mark += 1;
        let Some(folder) = self.folder.clone() else { return };
        fn go(s: &mut Shelf, dir: &Path, at: &str, depth: usize) {
            let mut l: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
            l.sort_by(|a, b| umodo_formats::query::natural(&a.to_string_lossy().to_lowercase(), &b.to_string_lossy().to_lowercase()));
            for p in l {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                if p.is_dir() {
                    let name = join(at, &p.file_name().unwrap_or_default().to_string_lossy());
                    if depth < 8 && !stem.starts_with(['_', '.']) {
                        s.folders.push(name.clone());
                        go(s, &p, &name, depth + 1);
                    }
                } else if p.extension().is_some_and(|e| e == "seek") && let Ok(f) = File::<Seek>::load(&p) {
                    if at.is_empty() && p.file_name().is_some_and(|n| n == FILTERS) {
                        s.filters = f.data.search.map(|x| x.filters).unwrap_or_default();
                        continue;
                    }
                    let icon = f.data.head.icon.clone().unwrap_or("search".into());
                    let made = std::fs::metadata(&p).ok().and_then(|m| m.created().or(m.modified()).ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_micros() as i64);
                    s.seeks.push(Saved { name: stem, icon, seek: f.data, path: Some(p), folder: at.into(), made, ..Default::default() });
                }
            }
        }
        go(self, &folder, "", 0);
        if let Some(m) = std::fs::read(folder.join(COUNTS)).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            self.counts = m;
        }
        if !self.looks.1 && let Some(m) = std::fs::read(folder.join(LOOKS)).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            self.looks.0 = m;
        }
    }

    /// Those right in a folder: its folders and its searches. Folders come first.
    pub fn below(&self, at: &str) -> (Vec<String>, Vec<Saved>) {
        let folders = self.folders.iter().filter(|f| f.rsplit_once('/').map_or("", |x| x.0) == at).cloned().collect();
        (folders, self.seeks.iter().filter(|s| s.folder == at).cloned().collect())
    }

    /// The one that the app brings for a type of things: it says how they usually look. That is one that asks for all of them
    /// if there is one, since the view of another one goes with what it looks for.
    pub fn usual(&self, kind: &str) -> Option<&Saved> {
        let own = || self.seeks.iter().filter(|s| s.path.is_none() && s.kind() == kind);
        own().find(|s| s.asks_all()).or_else(|| own().find(|_| !kind.is_empty())).or(self.start().filter(|s| s.kind().is_empty()))
    }

    /// How the things of a type were looked at last.
    pub fn look(&self, kind: &str) -> Option<&Last> {
        self.looks.0.get(kind)
    }

    /// From now on, the things of a type are looked at this way. None: as they usually are.
    pub fn set_look(&mut self, kind: &str, l: Option<Last>) {
        self.looks.1 = true;
        match l { Some(l) => self.looks.0.insert(kind.into(), l), None => self.looks.0.remove(kind) };
    }

    /// Writes down how things were looked at last, for the time after a restart.
    pub fn keep_looks(&mut self) {
        if std::mem::take(&mut self.looks.1) && let Some(f) = &self.folder && std::fs::create_dir_all(f).is_ok() {
            let _ = std::fs::write(f.join(LOOKS), serde_json::to_vec_pretty(&self.looks.0).unwrap_or_default());
        }
    }

    /// What is shown at first: the first one that the app brings. Those of people are never shown unasked.
    pub fn start(&self) -> Option<&Saved> {
        self.seeks.iter().find(|s| s.path.is_none())
    }

    pub fn get(&self, id: &str) -> Option<Saved> {
        self.seeks.iter().find(|s| s.id() == id).cloned()
    }

    /// What one of that name in that folder would be called.
    pub fn id_of(&self, folder: &str, name: &str) -> String {
        join(folder, &format!("{}.seek", file_name(name)))
    }

    /// Saves one. If there is one of that name in that folder, it takes its place. `instead`: another one that it replaces.
    pub fn save(&mut self, folder: &str, name: &str, icon: &str, mut seek: Seek, instead: Option<&str>) -> Result<String, String> {
        let all = self.folder.clone().ok_or("There is no folder for saved searches here")?;
        let id = self.id_of(folder, name);
        let path = all.join(&id);
        std::fs::create_dir_all(all.join(folder)).map_err(|e| e.to_string())?;
        // Only other capital letters: it is the same file.
        if let Some(old) = instead.filter(|o| *o != id && o.eq_ignore_ascii_case(&id)) {
            self.put(old, &id)?;
        }
        let instead = instead.filter(|o| !o.eq_ignore_ascii_case(&id));
        let was = std::fs::read(&path).ok();
        seek.head = Head::new("seek", 1);
        seek.head.icon = Some(icon.to_string()).filter(|i| !i.is_empty() && i != "search");
        File::new(seek).save(&path).map_err(|e| e.to_string())?;
        let mut before = vec![(id.clone(), was.map(Some))];
        if let Some(old) = instead && let Ok(b) = std::fs::read(all.join(old)) {
            before.push((old.into(), Some(Some(b))));
            let _ = std::fs::remove_file(all.join(old));
            if let Some(n) = self.counts.remove(old) {
                self.counts.insert(id.clone(), n);
                self.save_counts();
            }
        }
        self.undo = Some(Undo::Files(before));
        self.reload();
        Ok(id)
    }

    /// Copies a saved search from elsewhere into a folder.
    pub fn bring(&mut self, from: &Path, folder: &str) -> Result<String, String> {
        let dir = self.folder.clone().ok_or("There is no folder for saved searches here")?;
        let name = from.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let b = std::fs::read(from).map_err(|e| e.to_string())?;
        let id = (1..).map(|n| self.id_of(folder, &if n == 1 { name.clone() } else { format!("{name} {n}") })).find(|f| !dir.join(f).exists()).unwrap();
        std::fs::create_dir_all(dir.join(folder)).and_then(|_| std::fs::write(dir.join(&id), b)).map_err(|e| e.to_string())?;
        self.undo = Some(Undo::Files(vec![(id.clone(), None)]));
        self.reload();
        Ok(id)
    }

    pub fn make_folder(&mut self, at: &str, name: &str) -> Result<String, String> {
        let dir = self.folder.clone().ok_or("There is no folder for saved searches here")?;
        let name = file_name(name);
        let free = (1..).map(|n| join(at, &if n == 1 { name.clone() } else { format!("{name} {n}") })).find(|f| !dir.join(f).exists()).unwrap();
        std::fs::create_dir_all(dir.join(&free)).map_err(|e| e.to_string())?;
        self.undo = Some(Undo::Files(vec![(free.clone(), None)]));
        self.reload();
        Ok(free)
    }

    /// Writes down what is in one that is about to be deleted, and says which file or folder has to go.
    pub fn leaving(&mut self, id: &str) -> Option<PathBuf> {
        let dir = self.folder.clone()?;
        let path = self.path_of(id)?;
        fn go(dir: &Path, id: &str, out: &mut Vec<(String, Option<Option<Vec<u8>>>)>) {
            let p = dir.join(id);
            if !p.is_dir() {
                out.push((id.into(), Some(std::fs::read(&p).ok())));
                return;
            }
            out.push((id.into(), Some(None)));
            for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
                go(dir, &format!("{id}/{}", e.file_name().to_string_lossy()), out);
            }
        }
        let mut l = vec![];
        go(&dir, id, &mut l);
        self.undo = Some(Undo::Files(l));
        Some(path)
    }

    /// Takes the last change back. Once more: does it again. False: there is none.
    pub fn undo(&mut self) -> bool {
        let Some(u) = self.undo.take() else { return false };
        let dir = self.folder.clone().unwrap_or_default();
        self.undo = Some(match u {
            Undo::Put(now, was) => {
                if self.put(&now, &was).is_err() {
                    return false;
                }
                Undo::Put(was, now)
            }
            Undo::Files(l) => {
                let before = l.iter().map(|(id, _)| { let p = dir.join(id); (id.clone(), if p.is_dir() { Some(None) } else { std::fs::read(&p).ok().map(Some) }) }).collect();
                for (id, was) in &l {
                    let p = dir.join(id);
                    let _ = match was {
                        Some(None) => std::fs::create_dir_all(&p),
                        Some(Some(b)) => std::fs::write(&p, b),
                        // Only one that was made for this, and nothing else in it.
                        None if p.is_dir() => std::fs::remove_dir(&p),
                        None => std::fs::remove_file(&p),
                    };
                }
                Undo::Files(before)
            }
            Undo::Filters(l) => {
                let now = std::mem::replace(&mut self.filters, l);
                self.write_filters();
                Undo::Filters(now)
            }
        });
        self.reload();
        true
    }

    /// Gives a search ("Work/Bills.seek") or a folder ("Work") another place or name.
    fn put(&mut self, id: &str, to: &str) -> Result<(), String> {
        let dir = self.folder.clone().ok_or("There is no folder for saved searches here")?;
        if id == to {
            return Ok(());
        }
        // A name that only gets other capital letters is no other file.
        if dir.join(to).exists() && !id.eq_ignore_ascii_case(to) {
            return Err(format!("There already is \"{}\"", to.rsplit('/').next().unwrap_or(to).trim_end_matches(".seek")));
        }
        moved_on_disk(dir.join(id), dir.join(to)).map_err(|e| e.to_string())?;
        // What is in a folder goes with it.
        let moved: Vec<String> = self.counts.keys().filter(|k| *k == id || k.starts_with(&format!("{id}/"))).cloned().collect();
        for k in &moved {
            let n = self.counts.remove(k).unwrap();
            self.counts.insert(format!("{to}{}", &k[id.len()..]), n);
        }
        if !moved.is_empty() {
            self.save_counts();
        }
        self.undo = Some(Undo::Put(to.into(), id.into()));
        self.reload();
        Ok(())
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let at = id.rsplit_once('/').map_or("", |x| x.0);
        self.put(id, &join(at, &format!("{}{}", file_name(name), if id.ends_with(".seek") { ".seek" } else { "" })))
    }

    pub fn move_to(&mut self, id: &str, folder: &str) -> Result<(), String> {
        if folder == id || folder.starts_with(&format!("{id}/")) {
            return Err("A folder can't be put into itself".into());
        }
        self.put(id, &join(folder, id.rsplit('/').next().unwrap_or(id)))
    }

    /// The file or folder that has to go for one of them to be gone.
    pub fn path_of(&self, id: &str) -> Option<PathBuf> {
        Some(self.folder.as_ref()?.join(id)).filter(|p| p.exists() && !id.is_empty())
    }

    /// Changes the quick filters.
    pub fn set_filters(&mut self, l: Vec<Filter>) {
        let was = std::mem::replace(&mut self.filters, l);
        self.undo = Some(Undo::Filters(was));
        self.write_filters();
    }

    fn write_filters(&mut self) {
        self.mark += 1;
        let Some(folder) = &self.folder else { return };
        let _ = std::fs::create_dir_all(folder);
        let seek = Seek { head: Head::new("seek", 1), search: Some(Search { filters: self.filters.clone(), ..Default::default() }), ..Default::default() };
        let _ = File::new(seek).save(&folder.join(FILTERS));
    }

    /// How often one was opened, and how many things it found the last time.
    pub fn count(&self, id: &str) -> (u64, Option<u64>) {
        self.counts.get(id).map_or((0, None), |c| (c.0, Some(c.1)))
    }
    pub fn visit(&mut self, id: &str) {
        self.counts.entry(id.into()).or_default().0 += 1;
        self.save_counts();
    }
    pub fn found(&mut self, id: &str, n: u64) {
        if self.counts.get(id).is_some_and(|c| c.1 != n) {
            self.counts.get_mut(id).unwrap().1 = n;
            self.save_counts();
        }
    }
    fn save_counts(&mut self) {
        self.mark += 1;
        if let Some(f) = self.folder.as_ref().filter(|f| f.is_dir()) {
            let _ = std::fs::write(f.join(COUNTS), serde_json::to_vec_pretty(&json!(self.counts)).unwrap_or_default());
        }
    }

    /// The text that the quick filters that are on add to a search.
    pub fn text(&self, on: &BTreeSet<String>, any: bool) -> String {
        let l: Vec<String> = self.filters.iter().filter(|f| on.contains(&f.filter)).filter_map(|f| f.find.clone()).filter(|s| !s.trim().is_empty()).collect();
        // The loosest sign joins those of which one is enough, so they need nothing around them.
        if any { crate::source::grouped(&l.join(" | ")) } else { l.iter().map(|s| crate::source::grouped(s)).collect::<Vec<_>>().join(" ") }
    }
}

/// Moves a file or a folder. Who looks into new folders, as programs against viruses do, holds them for a moment.
fn moved_on_disk(a: impl AsRef<Path>, b: impl AsRef<Path>) -> std::io::Result<()> {
    for n in 1..8 {
        match std::fs::rename(&a, &b) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => std::thread::sleep(std::time::Duration::from_millis(8 * n)),
            r => return r,
        }
    }
    std::fs::rename(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_of_a_special_search_stays_with_it() {
        let own = vec![
            Saved::new("Recent", "", ViewKind::Table, "@file dm:today", "size").sort("-modified").group("modified by day"),
            Saved::new("All files", "", ViewKind::List, "@file", "").size(40.0),
        ];
        let s = Shelf::load(None, own, vec![]);
        // The one that asks for all files says how files usually look, although it isn't the first.
        assert_eq!(s.usual("file").unwrap().name, "All files");
        assert!(!s.seeks[0].asks_all() && s.usual("image").is_none());
        let look = |s: &Saved| Last { view: s.seek.view.clone(), show: s.seek.show.clone() };
        let (lent, base) = (look(&s.seeks[0]), look(&s.seeks[1]));
        assert!(lent.since(&lent, &base).is(&base));
        // Another view, and an option: that is all that somebody changed.
        let mut now = lent.clone();
        let v = now.view.as_mut().unwrap();
        v.r#as = Some(ViewKind::Icons);
        v.options.insert("icons-names".into(), json!("beside"));
        let l = now.since(&lent, &base);
        let v = l.view.unwrap();
        assert_eq!((v.r#as, v.size, v.options["icons-names"].as_str()), (Some(ViewKind::Icons), Some(40.0), Some("beside")));
        assert!(v.sort.is_empty() && v.group.is_empty() && l.show.is_empty());
    }

    #[test]
    fn folders_of_searches_are_folders_on_disk() {
        let dir = std::env::temp_dir().join(format!("umodo-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Shelf::load(Some(&dir), vec![Saved::new("All", "list", ViewKind::Table, "", "")], vec![]);
        let one = Saved::new("x", "", ViewKind::Cards, "@song rock", "artist").seek;
        let id = s.save("", "Rock: the best", "star", one.clone(), None).unwrap();
        assert_eq!(id, "Rock- the best.seek");
        let f = s.make_folder("", "Work").unwrap();
        assert_eq!((f.as_str(), s.make_folder("", "Work").unwrap().as_str(), s.make_folder("Work", "Old").unwrap().as_str()), ("Work", "Work 2", "Work/Old"));
        s.move_to(&id, "Work/Old").unwrap();
        assert!(dir.join("Work/Old/Rock- the best.seek").is_file());
        assert!(s.move_to("Work", "Work/Old").is_err(), "not into itself");
        s.rename("Work/Old/Rock- the best.seek", "Rock").unwrap();
        s.visit("Work/Old/Rock.seek");
        s.found("Work/Old/Rock.seek", 12);
        // All of it is there again the next time.
        let mut s = Shelf::load(Some(&dir), vec![], vec![]);
        let r = s.get("Work/Old/Rock.seek").unwrap();
        assert_eq!((r.icon.as_str(), r.kind(), r.parts()), ("star", "song", [true, true, true, false]));
        assert_eq!(s.count("Work/Old/Rock.seek"), (1, Some(12)));
        assert_eq!(s.below("Work").0, ["Work/Old"]);
        assert_eq!(s.below("").0, ["Work", "Work 2"]);
        s.rename("Work", "Job").unwrap();
        assert!(s.get("Job/Old/Rock.seek").is_some());
        // Every change can be taken back, and done again.
        assert!(s.undo() && s.get("Work/Old/Rock.seek").is_some() && s.get("Job/Old/Rock.seek").is_none());
        assert!(s.undo() && s.get("Job/Old/Rock.seek").is_some());
        assert_eq!(s.count("Job/Old/Rock.seek"), (1, Some(12)));
        let gone = s.leaving("Job").unwrap();
        std::fs::remove_dir_all(gone).unwrap();
        s.reload();
        assert!(s.get("Job/Old/Rock.seek").is_none());
        assert!(s.undo() && s.get("Job/Old/Rock.seek").is_some_and(|r| r.icon == "star"));
        s.save("Job/Old", "Rock", "sun", one.clone(), None).unwrap();
        assert_eq!(s.get("Job/Old/Rock.seek").unwrap().icon, "sun");
        assert!(s.undo() && s.get("Job/Old/Rock.seek").unwrap().icon == "star");
        // Another name while it is changed: the old one is gone, and comes back.
        s.save("Job/Old", "Stone", "sun", one.clone(), Some("Job/Old/Rock.seek")).unwrap();
        assert!(s.get("Job/Old/Rock.seek").is_none() && s.count("Job/Old/Stone.seek") == (1, Some(12)));
        assert!(s.undo() && s.get("Job/Old/Rock.seek").is_some() && s.get("Job/Old/Stone.seek").is_none());
        s.save("Job/Old", "ROCK", "sun", one, Some("Job/Old/Rock.seek")).unwrap();
        assert_eq!(s.below("Job/Old").1.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["ROCK"]);
        let from = dir.join("Job/Old/ROCK.seek");
        assert_eq!(s.bring(&from, "Job/Old").unwrap(), "Job/Old/ROCK 2.seek");
        assert!(s.undo() && s.get("Job/Old/ROCK 2.seek").is_none());
        s.set_filters(vec![Filter { filter: "Loud".into(), find: Some("#loud | #noise".into()), ..Default::default() }, Filter { filter: "New".into(), find: Some("dm:thisweek".into()), ..Default::default() }]);
        s.set_filters(vec![]);
        assert!(s.undo() && s.filters.len() == 2);
        let s = Shelf::load(Some(&dir), vec![], vec![]);
        let on: BTreeSet<String> = ["Loud".to_string(), "New".into()].into();
        assert_eq!(s.text(&on, false), "<#loud | #noise> dm:thisweek");
        assert_eq!(s.text(&on, true), "<#loud | #noise | dm:thisweek>");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
