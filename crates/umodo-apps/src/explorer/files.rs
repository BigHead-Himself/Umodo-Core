//! All files and everything else that Umodex knows, as a source of results; and Umodo's own things in front of them.

use super::things::{self, Things};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use umodex::live::Live;
use umodex::Umodex;
use umodex::results::Row;
use umodo_core::{core, index::split};
use umodo_explore::*;
use umodo_formats::arrange::{By, What};
use umodo_formats::query::{natural, words::kind_of_ext};
use umodo_formats::time::{Now, utc_text};
use umodo_host::{Waker, busy};

/// Kinds of files: name, title, icon and hue.
pub const FILES: &[(&str, &str, &str, f32)] = &[
    ("disk", "Files and folders", "hard-drive", -1.0),
    ("folder", "Folders", "folder", 45.0),
    ("file", "Files", "file", -1.0),
    ("image", "Pictures", "image", 160.0),
    ("audio", "Sound", "music", 330.0),
    ("video", "Videos", "film", 280.0),
    ("document", "Documents", "file-text", 210.0),
    ("note", "Notes", "notebook-pen", 190.0),
    ("code", "Code", "file-code", 120.0),
    ("compressed", "Archives", "file-archive", 30.0),
    ("executable", "Programs", "app-window", 5.0),
    ("font", "Fonts", "type", 260.0),
];

/// Infos themselves, as results.
const DATA: &[(&str, &str, &str)] = &[("tag", "Tags", "tag"), ("info", "Infos", "info"), ("kind", "Kinds of things", "shapes"), ("ext", "File endings", "file-type")];

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "draw"];

pub fn is_file_kind(k: &str) -> bool {
    FILES.iter().any(|f| f.0 == k)
}

/// What a file is, by its ending.
pub fn kind_of(name: &str, folder: bool) -> &'static str {
    if folder {
        return "folder";
    }
    let ext = name.rsplit_once('.').filter(|x| !x.0.is_empty()).map(|x| x.1.to_lowercase()).unwrap_or_default();
    kind_of_ext(&ext).filter(|k| is_file_kind(k)).unwrap_or("file")
}

/// What a file looks like among others: its kind, its icon, its hue (or less than 0) and its ending.
pub fn look_of(name: &str, folder: bool) -> (&'static str, &'static str, f32, String) {
    let kind = kind_of(name, folder);
    let look = FILES.iter().find(|k| k.0 == kind).unwrap_or(&FILES[2]);
    let ext = name.rsplit_once('.').filter(|x| !x.0.is_empty() && !folder).map(|x| x.1.to_lowercase()).unwrap_or_default();
    let icon = match ext.as_str() { "umenu" => "square-menu", "ulook" => "palette", "ukeys" => "keyboard", "uwhen" => "zap", "seek" => "search", "draw" => "pencil-ruler", "stak" => "layers", "boxy" => "box", "udoo" | "udoos" => "play", _ => look.2 };
    (kind, icon, look.3, ext)
}

/// Whether a file with this ending can be shown as a picture.
pub fn is_picture(ext: &str) -> bool {
    PICTURES.contains(&ext)
}

/// Where a path of the index has another one here: "C:/" is written without the slash.
fn at_of(s: &str) -> String {
    s.trim_end_matches('/').to_string()
}

fn whole(at: &str) -> String {
    if at.ends_with(':') || at.is_empty() { format!("{at}/") } else if cfg!(windows) || at.starts_with('/') { at.to_string() } else { format!("/{at}") }
}

/// A name of an info as the index has it.
fn inner(info: &str) -> &str {
    match info { "tags" => "tag", "folder" => "path", "title" => "name", i => i }
}

/// The same for sorting and grouping things of a kind. Files are divided by what they are by their ending, not by the items
/// that they are: some sounds are songs and others aren't, but all are sound. Within one kind, the ending is what divides them.
fn dividing<'a>(info: &'a str, kind: &str) -> &'a str {
    match (info, kind) { ("kind", "" | "disk" | "file") => "file-kind", ("kind", k) if is_file_kind(k) => "ext", (i, _) => inner(i) }
}

/// A row of the index as an item.
fn item(r: Row) -> Item {
    let mut i = if let Some(f) = &r.file {
        let path = at_of(&f.path);
        let (at, _) = split(&path);
        let (kind, icon, hue, ext) = look_of(&f.name, f.is_folder());
        let mut i = Item::new(kind, path.clone(), if f.name.is_empty() { path.clone() } else { f.name.clone() }, icon).at(if at.is_empty() { String::new() } else { at_of(at) }).info("size", f.size).info("ext", ext.clone());
        if hue >= 0.0 {
            i = i.hue(hue);
        }
        i.folder = f.is_folder();
        for (k, t) in [("modified", f.time), ("created", f.made)] {
            if t != 0 {
                i = i.info(k, utc_text(t as i64 * 1_000_000));
            }
        }
        if PICTURES.contains(&ext.as_str()) && f.size < 200 << 20 {
            i = i.picture(path);
        }
        i.info("is", r.kind.clone())
    } else if let Some(id) = r.id {
        let name = if r.title.is_empty() { r.path.as_deref().map_or("Unnamed", |p| split(p).1).to_string() } else { r.title.clone() };
        let mut i = Item::new(&r.kind, umodex::items::id_text(id), name, "circle-dot").dim(r.missing);
        if let Some(p) = &r.path {
            i = i.at(at_of(split(p).0)).info("part", r.part.clone().unwrap_or_default());
        }
        i
    } else {
        let icon = DATA.iter().find(|d| d.0 == r.kind).map_or("hash", |d| d.2);
        let mut i = Item::new(&r.kind, format!("value/{}/{}", r.kind, r.title), if r.title.is_empty() { "None".to_string() } else { r.title.clone() }, icon);
        if r.kind == "tag" {
            i = i.hue(views::hue_of(&r.title));
        }
        i
    };
    for (k, v) in r.infos {
        match k.as_str() {
            "title" => {}
            "tag" => i.infos = i.clone().info("tags", if v.is_array() { v } else { json!([v]) }).infos,
            _ => { i.infos.entry(k).or_insert(v); }
        }
    }
    i
}

/// The search as the index reads it. `kind`: "" for all.
pub fn text(a: &Ask, kind: &str) -> String {
    let quoted = |s: &str| format!("\"{}\"", s.replace('"', ""));
    let mut l = vec![];
    if !kind.is_empty() {
        l.push(format!("@{kind}"));
    }
    let find = a.find.trim();
    if !find.is_empty() {
        l.push(if find.contains('|') { format!("<{find}>") } else { find.into() });
    }
    if !a.at.is_empty() {
        l.push(match a.tree {
            // So many folders are above what lies right in it.
            Tree::Folders if a.levels.is_some() => format!("in:{} depth:..{}", quoted(&whole(&a.at)), whole(&a.at).trim_end_matches('/').matches('/').count() + 1 + a.levels.unwrap_or(0) as usize),
            Tree::Folders => format!("in:{}", quoted(&whole(&a.at))),
            // Otherwise, a tag holds those below it too.
            Tree::Tags if a.levels == Some(0) => format!("whole:tag:{}", quoted(&a.at)),
            Tree::Tags => format!("#{}", quoted(&a.at)),
            Tree::Contexts => format!("contexts:{}", quoted(&a.at)),
        });
    }
    let yes: Vec<String> = a.tags.iter().filter(|t| t.1).map(|t| format!("#{}", quoted(&t.0))).collect();
    if !yes.is_empty() {
        l.push(if a.any && yes.len() > 1 { format!("<{}>", yes.join(" | ")) } else { yes.join(" ") });
    }
    l.extend(a.tags.iter().filter(|t| !t.1).map(|t| format!("!#{}", quoted(&t.0))));
    for (k, w) in a.wants.iter().filter(|w| !w.1.is_nothing()) {
        match w.values().filter(|_| k == "kind") {
            Some((yes, no)) => {
                if !yes.is_empty() {
                    l.push(format!("<{}>", yes.iter().map(|v| format!("@{v}")).collect::<Vec<_>>().join(" | ")));
                }
                l.extend(no.iter().map(|v| format!("!@{v}")));
            }
            None => l.push(w.text(inner(k))),
        }
    }
    l.join(" ")
}

/// What the results are in order of, as the index reads it.
fn order(l: &[String], kind: &str) -> String {
    let one = |s: &String| {
        let (n, r) = s.split_once(' ').map_or((s.as_str(), String::new()), |x| (x.0, format!(" {}", x.1)));
        format!("{}{r}", dividing(n, kind))
    };
    l.iter().map(one).collect::<Vec<_>>().join("; ")
}

type Values = Vec<(Value, usize)>;

/// Several results, one behind the other.
struct Chain {
    parts: Vec<(usize, Arc<dyn Found>)>,
    total: usize,
    trouble: Option<String>,
    waits: bool,
}

impl Chain {
    fn new(l: Vec<Arc<dyn Found>>) -> Chain {
        let mut total = 0;
        let mut parts = vec![];
        for f in l {
            let n = f.total();
            parts.push((total, f));
            total += n;
        }
        Chain { parts, total, trouble: None, waits: false }
    }
}

impl Found for Chain {
    fn total(&self) -> usize {
        self.total
    }
    fn rows(&self, r: Range<usize>) -> Vec<Item> {
        let mut out = vec![];
        for (n, (from, f)) in self.parts.iter().enumerate() {
            let to = self.parts.get(n + 1).map_or(self.total, |p| p.0);
            let (a, b) = (r.start.max(*from), r.end.min(to));
            if a < b {
                out.extend(f.rows(a - from..b - from));
            }
        }
        out
    }
    fn groups(&self) -> Arc<Vec<Group>> {
        match &self.parts[..] { [one] => one.1.groups(), _ => Default::default() }
    }
    fn trouble(&self) -> Option<String> {
        self.trouble.clone().or_else(|| self.parts.iter().find_map(|p| p.1.trouble()))
    }
    fn waits(&self) -> bool {
        self.waits
    }
    fn numbers(&self, info: &str, sum: bool) -> (Vec<f64>, usize) {
        let l: Vec<_> = self.parts.iter().map(|p| p.1.numbers(info, sum)).collect();
        (l.iter().flat_map(|x| x.0.iter().copied()).collect(), l.iter().map(|x| x.1).sum())
    }
    fn place(&self, id: &str) -> Option<usize> {
        self.parts.iter().find_map(|(from, f)| f.place(id).map(|n| from + n))
    }
}

/// What a search of the index gives, as it was a moment ago.
struct Rows {
    live: Arc<Live>,
    total: usize,
    groups: Arc<Vec<Group>>,
}

fn group(g: &umodex::results::Group, by: &[By], infos: &[(String, InfoKind)], now: &Now) -> Group {
    let said = |b: &By| say_step(b, &umodo_formats::value::Value::read(&g.value, None), now).or_else(|| match &b.what {
        // A kind of files is called "Pictures", not "image".
        What::Info(p) if b.step.is_none() => infos.iter().find(|k| k.0 == p.to_string()).map(|k| k.1.say(&g.value, now)),
        _ => None,
    });
    let title = by.first().and_then(said).filter(|s| !s.is_empty()).unwrap_or_else(|| if g.title.is_empty() { "None".into() } else { g.title.clone() });
    Group { title, value: g.value.clone(), start: g.start, count: g.count, groups: g.groups.iter().map(|x| group(x, &by[1.min(by.len())..], infos, now)).collect() }
}

impl Rows {
    fn new(live: Arc<Live>, by: &[By], infos: &[(String, InfoKind)], now: &Now) -> Rows {
        let p = live.page(0..0);
        Rows { total: p.total, groups: Arc::new(p.groups.iter().map(|g| group(g, by, infos, now)).collect()), live }
    }
}

impl Found for Rows {
    fn total(&self) -> usize {
        self.total
    }
    fn rows(&self, r: Range<usize>) -> Vec<Item> {
        self.live.rows(r).into_iter().map(item).collect()
    }
    fn groups(&self) -> Arc<Vec<Group>> {
        self.groups.clone()
    }
    fn numbers(&self, info: &str, sum: bool) -> (Vec<f64>, usize) {
        What::read(inner(info)).map_or((vec![], 0), |w| { let n = self.live.numbers(&w, sum); (n.all, n.have) })
    }
    fn place(&self, id: &str) -> Option<usize> {
        self.live.place(id)
    }
}

/// What other threads work out for all areas.
#[derive(Default)]
struct Later {
    values: Mutex<HashMap<String, Known>>,
    done: AtomicU64,
}

/// The values of an info, as they were the last time.
#[derive(Clone)]
struct Known {
    /// The state of the index that they are from.
    mark: u64,
    at: Instant,
    /// Another thread is looking at them again.
    busy: bool,
    /// How often they changed again right after they were looked at.
    again: u32,
    values: Arc<Values>,
}

#[derive(Default)]
pub struct Everything {
    pub things: Things,
    waker: Option<Waker>,
    /// The searches that are open, the last one at the end, and the index that they are in.
    lives: Vec<(umodex::ask::Ask, Arc<Live>)>,
    of: Weak<Umodex>,
    told: Arc<AtomicU64>,
    later: Arc<Later>,
    pub hidden: bool,
}

impl Everything {
    pub fn start(&mut self, w: Waker) {
        self.waker = Some(w.clone());
        self.things.start(w);
    }

    fn live(&mut self, u: &Arc<Umodex>, ask: umodex::ask::Ask) -> Arc<Live> {
        if self.of.as_ptr() != Arc::as_ptr(u) {
            self.lives.clear();
            self.of = Arc::downgrade(u);
        }
        if let Some(n) = self.lives.iter().position(|l| l.0 == ask) {
            let l = self.lives.remove(n);
            self.lives.push(l.clone());
            return l.1;
        }
        let (told, waker) = (self.told.clone(), self.waker.clone());
        let l = u.live(ask.clone(), move |_| {
            told.fetch_add(1, Relaxed);
            if let Some(w) = &waker {
                w.wake();
            }
        });
        // Somebody may come back to the last ones.
        self.end(6);
        self.lives.push((ask, l.clone()));
        l
    }

    /// Ends the searches that nobody shows any more, but for so many: each goes on with every change on the disks.
    pub fn end(&mut self, but: usize) {
        let is_spare = |l: &Arc<Live>| Arc::strong_count(l) == 1;
        let mut over = self.lives.iter().filter(|l| is_spare(&l.1)).count().saturating_sub(but);
        self.lives.retain(|l| {
            let ends = over > 0 && is_spare(&l.1);
            over -= usize::from(ends);
            !ends
        });
    }

    /// Hidden files aren't shown, unless somebody asks for them.
    fn hides(&self, ask: &Ask) -> &'static str {
        if self.hidden || ask.find.contains("is:") || !(ask.kind.is_empty() || is_file_kind(&ask.kind)) { "" } else { " !is:hidden !is:system" }
    }

    /// The values of an info with how many things of a search have each: worked out by another thread, and the last ones until
    /// then.
    fn later(&mut self, info: &str, base: &str) -> Arc<Values> {
        let Some(u) = core().index() else { return Default::default() };
        let key = format!("{info}\n{base}");
        let mark = self.told.load(Relaxed) + core().index.mark();
        let mut m = self.later.values.lock().unwrap();
        if m.len() > 200 {
            m.clear();
        }
        let old = m.get(&key).cloned();
        let known = old.as_ref().map(|o| o.values.clone()).unwrap_or_default();
        if !old.as_ref().is_some_and(|o| o.busy || o.mark == mark) {
            // A change after a quiet time shows at once. If changes go on, as while a program writes to the disk, they are looked at
            // less and less often.
            let (again, wait) = old.map_or((0, Duration::ZERO), |o| {
                let since = o.at.elapsed();
                let again = if since < Duration::from_secs(6) { (o.again + 1).min(5) } else { 0 };
                (again, Duration::from_millis(125 << again).saturating_sub(since))
            });
            m.insert(key.clone(), Known { mark, at: Instant::now(), busy: true, again, values: known.clone() });
            let (later, waker, told, info, base) = (self.later.clone(), self.waker.clone(), self.told.clone(), info.to_string(), base.to_string());
            std::thread::spawn(move || {
                std::thread::sleep(wait);
                let mark = told.load(Relaxed) + core().index.mark();
                let mut l: Values = vec![];
                if info == "kind" {
                    for (k, ..) in &FILES[1..] {
                        let n = if *k == "file" { 0 } else { u.search(format!("@{k} {base}").as_str(), 0..0).total };
                        if n > 0 {
                            l.push((json!(k), n));
                        }
                    }
                } else {
                    let p = u.search(format!("@{} {base}", inner(&info)).as_str(), 0..300);
                    l.extend(p.rows.into_iter().map(|r| (r.infos.get("value").cloned().unwrap_or(json!(r.title)), r.infos.get("count").and_then(Value::as_u64).unwrap_or(0) as usize)));
                }
                l.sort_by_key(|x| std::cmp::Reverse(x.1));
                later.values.lock().unwrap().insert(key, Known { mark, at: Instant::now(), busy: false, again, values: Arc::new(l) });
                later.done.fetch_add(1, Relaxed);
                if let Some(w) = waker {
                    w.wake();
                }
            });
        }
        known
    }
}

impl Source for Everything {
    fn kinds(&self) -> Vec<Kind> {
        let mut l: Vec<Kind> = FILES.iter().map(|f| Kind::new(f.0, f.1, f.2, "Files")).collect();
        l.extend(things::KINDS.iter().map(|k| Kind::new(k.0, k.1, k.2, "Umodo")));
        if let Some(u) = core().index() {
            let s = u.state();
            // Kinds that somebody gave to things: albums, plants, people.
            let mut own: Vec<String> = s.items.list.iter().filter(|i| i.is_there() && !i.kind.1.is_empty()).map(|i| i.kind.1.clone()).filter(|k| !l.iter().any(|x| x.name == *k)).collect();
            own.sort();
            own.dedup();
            l.extend(own.iter().take(60).map(|k| Kind::new(k, &explorer::pretty(k), "circle-dot", "Yours")));
        }
        l.extend(DATA.iter().map(|d| Kind::new(d.0, d.1, d.2, "Infos")));
        l
    }

    fn infos(&self, kind: &str) -> Vec<InfoKind> {
        if things::app_of(kind).is_some() {
            return self.things.infos(kind);
        }
        if DATA.iter().any(|d| d.0 == kind) {
            return vec![InfoKind::new("count", "How many", "hash", Shown::Number(String::new())), InfoKind::text("value", "Value", "text").unseen()];
        }
        let time = |n: &str, t: &str| InfoKind::new(n, t, "clock", Shown::Time);
        let number = |n: &str, t: &str, i: &str, u: &str| InfoKind::new(n, t, i, Shown::Number(u.into()));
        let kinds: Vec<(&str, &str, &str, f32)> = FILES[1..].iter().map(|k| (k.0, k.1, k.2, k.3)).collect();
        let mut l = vec![];
        match kind {
            "image" => l.extend([number("width", "Width", "move-horizontal", "px"), number("height", "Height", "move-vertical", "px"), time("taken", "Taken").unseen(), InfoKind::text("camera", "Camera", "camera").unseen().filter()]),
            "audio" => l.extend([InfoKind::text("artist", "Artist", "mic-vocal").filter().wide(130.0), InfoKind::text("album", "Album", "disc-3").wide(130.0), InfoKind::new("length", "Length", "timer", Shown::Duration), InfoKind::text("genre", "Genre", "guitar").filter().unseen(), number("year", "Year", "calendar", "").unseen(), number("track", "Track", "hash", "").unseen()]),
            "video" => l.extend([InfoKind::new("length", "Length", "timer", Shown::Duration), number("width", "Width", "move-horizontal", "px"), number("height", "Height", "move-vertical", "px")]),
            _ => {}
        }
        let has_file = kind.is_empty() || is_file_kind(kind);
        if has_file {
            l.extend([
                InfoKind::new("size", "Size", "weight", Shown::Size),
                time("modified", "Changed"),
                InfoKind::text("folder", "Folder", "folder").wide(260.0),
                InfoKind { edit: false, ..InfoKind::choice("kind", "Kind", "shapes", &kinds) }.unseen(),
                InfoKind::text("ext", "Ending", "file-type").wide(70.0).filter().unseen(),
                time("created", "Made").unseen(),
            ]);
        }
        l.extend([InfoKind::stars(), InfoKind::tags().filter()]);
        if let Some(u) = core().index() {
            // Infos that somebody gave, for all kinds that have them.
            let s = u.state();
            let mut n = 0;
            for (k, name) in s.items.written.iter().enumerate() {
                let known = l.iter().any(|x| inner(&x.name) == name.as_str()) || ["title", "titles", "links-to", "name", "tag", "about", "comment"].contains(&name.as_str());
                if !known && !s.items.having.get(k).is_none_or(Vec::is_empty) && n < 60 {
                    l.push(InfoKind { edit: true, ..InfoKind::text(name, &explorer::pretty(name), "dot").unseen() });
                    n += 1;
                }
            }
        }
        l.push(InfoKind::text("comment", "Comment", "message-square").edit().unseen());
        l
    }

    fn mark(&self) -> u64 {
        self.told.load(Relaxed) + self.things.mark() + core().index.mark() + self.later.done.load(Relaxed)
    }

    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        // Only Umodo's own things are in contexts.
        if things::app_of(&ask.kind).is_some() || ask.kind.is_empty() && ask.tree == Tree::Contexts && !ask.at.is_empty() {
            return self.things.find(ask, now);
        }
        let mut parts: Vec<Arc<dyn Found>> = vec![];
        let words = ask.find.trim();
        // Umodo's own things come first, but only for words: nobody who looks at a folder asks for them.
        if ask.kind.is_empty() && !words.is_empty() && ask.at.is_empty() && !words.contains(['@', ':']) && ask.group.is_empty() {
            let few = Ask { sort: vec![], ..ask.clone() };
            parts.push(self.things.find(&few, now));
        }
        let Some(u) = core().index() else {
            let t = core().index.trouble();
            let mut c = Chain::new(parts);
            c.waits = t.is_empty() && c.total == 0;
            c.trouble = Some(t).filter(|t| !t.is_empty());
            return Arc::new(c);
        };
        let hide = self.hides(ask);
        let mut trouble = None;
        let infos: Vec<(String, InfoKind)> = if ask.group.is_empty() { vec![] } else { self.infos(&ask.kind).into_iter().map(|k| (dividing(&k.name, &ask.kind).to_string(), k)).collect() };
        let mut open = |s: &mut Everything, find: String| {
            let mut a = umodex::ask::Ask { find, ..Default::default() };
            for (l, sort) in [(order(&ask.sort, &ask.kind), true), (order(&ask.group, &ask.kind), false)] {
                if !l.is_empty() {
                    match if sort { a.clone().sort(&l) } else { a.clone().group(&l) } { Ok(x) => a = x, Err(e) => trouble = Some(e) }
                }
            }
            let by = a.group.clone();
            Arc::new(Rows::new(s.live(&u, a), &by, &infos, now)) as Arc<dyn Found>
        };
        let all = text(ask, &ask.kind);
        // In a folder, the folders come first.
        let browses = !ask.at.is_empty() && ask.tree == Tree::Folders && ask.group.is_empty() && matches!(ask.kind.as_str(), "" | "disk") && !words.contains('@');
        if browses {
            let rest = text(ask, "");
            for k in ["folder", "file"] {
                parts.push(open(self, format!("@{k} {rest}{hide}")));
            }
        } else {
            parts.push(open(self, format!("{all}{hide}")));
        }
        let mut c = Chain::new(parts);
        c.trouble = trouble;
        c.waits = c.total == 0 && u.files().with(|d| d.is_empty()) && !u.files().disks().is_empty();
        Arc::new(c)
    }

    fn trees(&self) -> Vec<Tree> {
        vec![Tree::Folders, Tree::Tags, Tree::Contexts]
    }

    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        match tree {
            Tree::Contexts => self.things.below(tree, path),
            Tree::Tags => {
                // "work/taxes" is below "work".
                let all = self.later("tag", self.hides(&Ask::default()));
                let mut l: Vec<Fold> = vec![];
                for (v, n) in all.iter() {
                    let t = v.as_str().unwrap_or("").trim_start_matches('#');
                    let Some(rest) = (if path.is_empty() { Some(t) } else { t.strip_prefix(path).and_then(|r| r.strip_prefix('/')) }).filter(|r| !r.is_empty()) else { continue };
                    let (first, deeper) = rest.split_once('/').map_or((rest, false), |x| (x.0, true));
                    let p = if path.is_empty() { first.to_string() } else { format!("{path}/{first}") };
                    match l.iter_mut().find(|f| f.path == p) {
                        Some(f) => { f.count = Some(f.count.unwrap_or(0) + n); f.deeper |= deeper }
                        None => l.push(Fold { title: first.into(), hue: Some(views::hue_of(&p)), icon: "tag".into(), count: Some(*n), deeper, path: p }),
                    }
                }
                l.sort_by_key(|f| f.title.to_lowercase());
                l
            }
            Tree::Folders => {
                let Some(u) = core().index() else { return vec![] };
                let hidden = self.hidden;
                u.files().with(|disks| {
                    use seekore::disk::attr;
                    let seen = |d: &seekore::disk::Disk, e: u32| d.is_folder(e) && (hidden || d.attr(e) & (attr::HIDDEN | attr::SYSTEM) == 0);
                    let deeper = |d: &seekore::disk::Disk, e: u32| d.kids(e).into_iter().any(|k| seen(d, k));
                    if path.is_empty() {
                        let mut l = vec![];
                        // The folders that everybody has, above the disks.
                        if let Some(h) = std::env::home_dir().map(|h| at_of(&h.to_string_lossy().replace('\\', "/"))) {
                            for (name, icon) in [("", "house"), ("Desktop", "monitor"), ("Documents", "file-text"), ("Downloads", "download"), ("Pictures", "image"), ("Music", "music"), ("Videos", "film")] {
                                let p = if name.is_empty() { h.clone() } else { format!("{h}/{name}") };
                                if let Some((d, e)) = disks.iter().find_map(|d| Some((d, d.at_path(&p)?))) {
                                    l.push(Fold { title: if name.is_empty() { split(&p).1.to_string() } else { name.into() }, path: p, icon: icon.into(), hue: None, count: None, deeper: deeper(d, e) });
                                }
                            }
                        }
                        for d in disks {
                            let r = at_of(&d.about.root);
                            let is_disk = r.ends_with(':') || r.is_empty();
                            l.push(Fold { title: if r.is_empty() { "/".into() } else if is_disk { r.clone() } else { split(&r).1.into() }, icon: if is_disk { "hard-drive" } else { "folder" }.into(), hue: None, count: Some(d.count()), deeper: true, path: if r.is_empty() { "/".into() } else { r } });
                        }
                        return l;
                    }
                    let p = whole(path);
                    let Some((d, e)) = disks.iter().filter_map(|d| Some((*d, d.at_path(&p)?))).max_by_key(|x| x.0.about.root.len()) else { return vec![] };
                    let mut l: Vec<(String, Fold)> = d.kids(e).into_iter().filter(|k| seen(d, *k)).map(|k| {
                        let title = d.name(k).into_owned();
                        (title.to_lowercase(), Fold { path: at_of(&d.path(k)), title, icon: "folder".into(), hue: None, count: None, deeper: deeper(d, k) })
                    }).collect();
                    // The index has those that came since the disk was read behind the others.
                    l.sort_by(|a, b| natural(&a.0, &b.0));
                    l.into_iter().map(|x| x.1).collect()
                })
            }
        }
    }

    fn right_in(&mut self, ask: &Ask, most: usize, now: &Now) -> (Vec<Item>, usize) {
        let a = Ask { levels: Some(0), group: vec![], ..ask.clone() };
        if things::app_of(&a.kind).is_some() || a.kind.is_empty() && a.tree == Tree::Contexts {
            return self.things.right_in(&a, most, now);
        }
        let (files, folders) = (a.kind.is_empty() || is_file_kind(&a.kind), a.tree == Tree::Folders);
        // At the top there are disks, and no files beside them.
        if files && a.at.is_empty() || folders && a.kind == "folder" {
            return (vec![], 0);
        }
        let Some(u) = core().index() else { return (vec![], 0) };
        // A search that is done once: the folder is read from its own list.
        let find = text(&a, if folders && matches!(a.kind.as_str(), "" | "disk") { "file" } else { &a.kind }) + self.hides(&a);
        let q = umodex::ask::Ask { find, ..Default::default() };
        let p = u.search_until(q.clone().sort(&order(&a.sort, &a.kind)).unwrap_or(q), 0..most, &busy::mark());
        let rest = p.total.saturating_sub(most);
        // Albums and people can be in no folder, and then they are at the top.
        (p.rows.into_iter().map(item).filter(|i| !a.at.is_empty() || !folders || i.at.is_empty()).collect(), rest)
    }

    fn follow(&mut self, tree: Tree, places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        let l: Vec<String> = places.iter().filter(|p| !p.is_empty()).map(|p| whole(p)).collect();
        if tree != Tree::Folders || l.is_empty() {
            return None;
        }
        let u = core().index()?;
        let (told, waker) = (self.told.clone(), self.waker.clone());
        let w = u.files().watch(l, move || {
            told.fetch_add(1, Relaxed);
            if let Some(w) = &waker {
                w.wake();
            }
        });
        // It can be opened anew with other settings.
        let of = Arc::downgrade(&u);
        Some(Box::new(move || Arc::strong_count(&w) > 0 && of.strong_count() > 0))
    }

    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Value, usize)> {
        if things::app_of(&ask.kind).is_some() {
            return self.things.values(ask, info);
        }
        let kind = if DATA.iter().any(|d| d.0 == ask.kind) { "" } else { &ask.kind };
        let of = |a: &Ask| text(&Ask { kind: String::new(), ..a.clone() }, kind) + self.hides(ask);
        let (all, some) = (Ask { kind: ask.kind.clone(), ..Default::default() }, ask.clone());
        let (all, some) = (of(&all), of(&some));
        if all == some {
            return (*self.later(info, &all)).clone();
        }
        // Those that there are at all stay in their places, also when nothing that is found has them.
        let (all, some) = (self.later(info, &all), self.later(info, &some));
        let mut l: Values = all.iter().map(|(v, _)| (v.clone(), some.iter().find(|s| s.0 == *v).map_or(0, |s| s.1))).collect();
        l.extend(some.iter().filter(|s| !all.iter().any(|a| a.0 == s.0)).cloned());
        l
    }

    fn get(&self, id: &str) -> Option<Item> {
        if let Some(i) = self.things.get(id) {
            return Some(i);
        }
        if let Some(v) = id.strip_prefix("value/") {
            let (k, t) = v.split_once('/')?;
            return Some(item(Row { kind: k.into(), title: t.into(), ..Default::default() }));
        }
        core().index()?.row_of(&if umodex::id(id).is_some() { id.to_string() } else { whole(id) }).map(item)
    }

    fn linked(&self, id: &str) -> Vec<(Relation, Item)> {
        if id.starts_with("value/") || self.things.get(id).is_some() {
            return vec![];
        }
        let Some(u) = core().index() else { return vec![] };
        u.linked(&if umodex::id(id).is_some() { id.to_string() } else { whole(id) }, 200).into_iter().map(|(r, x)| (r, item(x))).collect()
    }

    fn links(&self, l: &[Item]) -> Vec<Link> {
        let mut out = said_links(l);
        if let Some(u) = core().index() {
            // Nobody could tell more of them apart.
            let ids: Vec<String> = l.iter().take(20_000).map(|i| if umodex::id(&i.id).is_some() { i.id.clone() } else { whole(&i.id) }).collect();
            out.extend(u.between(&ids).into_iter().map(|(a, b, r, text)| match r {
                Relation::Parent => Link { from: b, to: a, how: Bond::Child },
                Relation::Child => Link { from: a, to: b, how: Bond::Child },
                Relation::Sibling => Link { from: a, to: b, how: Bond::Sibling },
                _ => Link { from: a, to: b, how: if text { Bond::Text } else { Bond::Other } },
            }));
        }
        out
    }

    fn takes_infos(&self, kind: &str) -> bool {
        things::app_of(kind).is_none() && !DATA.iter().any(|d| d.0 == kind)
    }

    fn ties(&self, kind: &str) -> Vec<(Relation, String)> {
        // A folder has a folder above it, and things in it.
        let mut l = if is_file_kind(kind) { vec![(Relation::Parent, "folder".to_string())] } else { vec![] };
        if kind == "folder" {
            l.push((Relation::Child, "disk".into()));
        }
        l
    }
}

/// One source for all areas of the app.
#[derive(Clone, Default)]
pub struct All(pub std::rc::Rc<std::cell::RefCell<Everything>>);

impl Source for All {
    fn kinds(&self) -> Vec<Kind> {
        self.0.borrow().kinds()
    }
    fn infos(&self, kind: &str) -> Vec<InfoKind> {
        self.0.borrow().infos(kind)
    }
    fn mark(&self) -> u64 {
        self.0.borrow().mark()
    }
    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        self.0.borrow_mut().find(ask, now)
    }
    fn trees(&self) -> Vec<Tree> {
        self.0.borrow().trees()
    }
    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        self.0.borrow_mut().below(tree, path)
    }
    fn right_in(&mut self, ask: &Ask, most: usize, now: &Now) -> (Vec<Item>, usize) {
        self.0.borrow_mut().right_in(ask, most, now)
    }
    fn follow(&mut self, tree: Tree, places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        self.0.borrow_mut().follow(tree, places)
    }
    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Value, usize)> {
        self.0.borrow_mut().values(ask, info)
    }
    fn twin(&self) -> Option<Box<dyn Source>> {
        Some(Box::new(self.clone()))
    }
    fn get(&self, id: &str) -> Option<Item> {
        self.0.borrow().get(id)
    }
    fn linked(&self, id: &str) -> Vec<(Relation, Item)> {
        self.0.borrow().linked(id)
    }
    fn links(&self, l: &[Item]) -> Vec<Link> {
        self.0.borrow().links(l)
    }
    fn takes_infos(&self, kind: &str) -> bool {
        self.0.borrow().takes_infos(kind)
    }
    fn ties(&self, kind: &str) -> Vec<(Relation, String)> {
        self.0.borrow().ties(kind)
    }
}
