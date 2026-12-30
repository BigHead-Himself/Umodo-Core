//! Saved searches (`.seek` files) and quick filters. All areas of an app share them.

use crate::source::{Ask, Tree};
use std::path::{Path, PathBuf};
use umodo_formats::doc::File;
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
}

impl Saved {
    /// One that comes with the app. `find`: the search; `show`: infos, with `;` between them.
    pub fn new(name: &str, icon: &str, view: ViewKind, find: &str, show: &str) -> Saved {
        let mut seek = Seek { head: umodo_formats::types::common::Head::new("seek", 1), ..Default::default() };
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
}

#[derive(Default)]
pub struct Shelf {
    pub folder: Option<PathBuf>,
    pub seeks: Vec<Saved>,
    pub filters: Vec<Filter>,
    /// All filters that are on must fit, or one of them.
    pub any: bool,
}

/// A name as a file may be called.
pub fn file_name(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    let t = t.trim_end_matches(['.', ' ']).to_string();
    if t.is_empty() { "Unnamed".into() } else { t }
}

impl Shelf {
    /// Those that an app brings, and those in its folder.
    pub fn load(folder: Option<&Path>, mut seeks: Vec<Saved>, filters: Vec<Filter>) -> Shelf {
        let mut s = Shelf { folder: folder.map(Path::to_path_buf), filters, ..Default::default() };
        let mut files: Vec<PathBuf> = folder.and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "seek")).collect();
        files.sort();
        for p in files {
            if let Ok(f) = File::<Seek>::load(&p) {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                if name == "_filters" {
                    s.filters = f.data.search.map(|x| x.filters).unwrap_or_default();
                    continue;
                }
                let icon = f.data.head.icon.clone().unwrap_or("search".into());
                seeks.push(Saved { name, icon, seek: f.data, path: Some(p), ..Default::default() });
            }
        }
        s.seeks = seeks;
        s
    }

    pub fn save(&mut self, name: &str, mut seek: Seek) -> Result<(), String> {
        let folder = self.folder.clone().ok_or("There is no folder for saved searches here")?;
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let path = folder.join(format!("{}.seek", file_name(name)));
        seek.head = umodo_formats::types::common::Head::new("seek", 1);
        let mut f = File::new(seek.clone());
        f.save(&path).map_err(|e| e.to_string())?;
        self.seeks.retain(|s| s.path.as_ref() != Some(&path));
        self.seeks.push(Saved { name: name.into(), icon: "search".into(), seek, path: Some(path), ..Default::default() });
        Ok(())
    }

    pub fn delete(&mut self, n: usize) {
        if let Some(p) = self.seeks.get(n).and_then(|s| s.path.clone()) {
            let _ = std::fs::remove_file(p);
            self.seeks.remove(n);
        }
    }

    pub fn save_filters(&self) {
        let Some(folder) = &self.folder else { return };
        let _ = std::fs::create_dir_all(folder);
        let seek = Seek { head: umodo_formats::types::common::Head::new("seek", 1), search: Some(Search { filters: self.filters.clone(), ..Default::default() }), ..Default::default() };
        let _ = File::new(seek).save(&folder.join("_filters.seek"));
    }

    /// The text that the filters that are on add to a search.
    pub fn text(&self) -> String {
        let l: Vec<String> = self.filters.iter().filter(|f| f.on).filter_map(|f| f.find.clone()).collect();
        match l.len() {
            0 => String::new(),
            1 => l[0].clone(),
            _ if self.any => format!("({})", l.iter().map(|s| format!("({s})")).collect::<Vec<_>>().join(" | ")),
            _ => l.join(" "),
        }
    }
}

/// What a saved search asks for.
pub fn ask_of(s: &Seek) -> Ask {
    let v = s.view.clone().unwrap_or_default();
    let q = s.search.clone().unwrap_or_default();
    let mut a = Ask { find: q.find.unwrap_or_default(), sort: v.sort, group: v.group, ..Default::default() };
    if let Some(at) = q.r#in.first() {
        (a.tree, a.at) = match at.split_once(':') {
            Some(("tags", t)) => (Tree::Tags, t.into()),
            Some(("contexts", t)) => (Tree::Contexts, t.into()),
            _ => (Tree::Folders, at.clone()),
        };
    }
    a
}
