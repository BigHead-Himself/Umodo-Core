//! What the index finds, as results of the Explorer: files and folders, items, infos, and the things of apps. The Explorer shows all
//! of it. An area of an app shows the things of some types, and whatever it shows can be found in the Explorer with the same search.

use crate::core::Core;
use crate::index::split;
use serde_json::{Value, json};
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use umodex::Umodex;
use umodex::brought;
use umodex::live::Live;
use umodex::results::Row;
use umodo_explore::*;
use umodo_formats::arrange::{By, What};
use umodo_formats::query::words::{closest, kind_of_ext};
use umodo_formats::query::{Query, natural, parse};
use umodo_formats::time::{Now, utc_text};
use umodo_host::{Waker, busy};
use umodo_sdk::explore::ItemType;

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
pub const DATA: &[(&str, &str, &str)] = &[("tag", "Tags", "tag"), ("info", "Infos", "info"), ("kind", "Kinds of things", "shapes"), ("ext", "File endings", "file-type")];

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

/// The id of a thing of an app for everybody but the app itself, which calls it by its key: "@mindoo/recodoo/O:/Mindoos/…".
pub fn thing_id(app: &str, kind: &str, key: &str) -> String {
    format!("@{app}/{kind}/{key}")
}

/// Whose thing it is, its type, and its key.
pub fn read_thing_id(id: &str) -> Option<(&str, &str, &str)> {
    let mut l = id.strip_prefix('@')?.splitn(3, '/');
    Some((l.next()?, l.next()?, l.next()?))
}

/// What things of apps look like, and how they are called where they are shown.
#[derive(Clone, Default)]
struct Looks {
    /// The app that shows them: it knows its own things by their keys.
    app: String,
    /// Their types: the app, the icon and the hue.
    types: HashMap<String, (String, String, Option<f32>)>,
    /// A file or folder that is such a thing is shown as one only where somebody asks for its type.
    asked: Vec<String>,
    /// The types that the area shows anyway. It can name those of other apps, and that one isn't there is nothing to be told.
    only: Vec<String>,
}

impl Looks {
    fn thing(&self, r: &Row) -> Option<Item> {
        let (app, t) = r.thing.as_ref().filter(|_| r.file.is_none() || self.asked.contains(&r.kind))?;
        let look = |k: &str| t.look[k].as_str().filter(|s| !s.is_empty());
        let usual = self.types.get(&t.kind);
        let id = if **app == *self.app { t.key.clone() } else { thing_id(app, &t.kind, &t.key) };
        let title = if r.title.is_empty() { "Unnamed" } else { &r.title };
        let mut i = Item::new(&t.kind, id, title, look("icon").or(usual.map(|u| &*u.1)).unwrap_or("circle-dot"));
        i.hue = t.look["hue"].as_f64().map(|h| h as f32).or(usual.and_then(|u| u.2));
        i.picture = look("picture").map(String::from);
        (i.dim, i.folder) = (t.look["dim"] == true, t.look["folder"] == true);
        i.at = look("at").unwrap_or("").into();
        Some(i)
    }
}

/// A row of the index as an item.
fn item(r: Row, looks: &Looks) -> Item {
    let mut i = if let Some(i) = looks.thing(&r) {
        i
    } else if let Some(f) = &r.file {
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
            // Which thing of an app it is, is for the index alone.
            "title" | "thing" => {}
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
    /// The disks are being read.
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
    fn lacks(&self) -> Option<Lacks> {
        if self.waits { Some(Lacks::Disks) } else { self.parts.iter().find_map(|p| p.1.lacks()) }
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
    looks: Arc<Looks>,
    core: Arc<Core>,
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
    fn new(core: &Arc<Core>, live: Arc<Live>, by: &[By], infos: &[(String, InfoKind)], looks: Arc<Looks>, now: &Now) -> Rows {
        let p = live.page(0..0);
        Rows { total: p.total, groups: Arc::new(p.groups.iter().map(|g| group(g, by, infos, now)).collect()), live, looks, core: core.clone() }
    }
}

impl Found for Rows {
    fn total(&self) -> usize {
        self.total
    }
    fn rows(&self, r: Range<usize>) -> Vec<Item> {
        self.live.rows(r).into_iter().map(|r| item(r, &self.looks)).collect()
    }
    fn groups(&self) -> Arc<Vec<Group>> {
        self.groups.clone()
    }
    fn numbers(&self, info: &str, sum: bool) -> (Vec<f64>, usize) {
        What::read(inner(info)).map_or((vec![], 0), |w| { let n = self.live.numbers(&w, sum); (n.all, n.have) })
    }
    fn place(&self, id: &str) -> Option<usize> {
        if let Some((app, kind, key)) = read_thing_id(id) {
            return self.live.place_of(app, kind, key);
        }
        let own = || self.looks.asked.iter().find_map(|k| self.live.place_of(&self.looks.app, k, id));
        if self.looks.app.is_empty() { self.live.place(id) } else { own().or_else(|| self.live.place(id)) }
    }
    fn lacks(&self) -> Option<Lacks> {
        Some(match self.live.lacks()? {
            brought::Lacks::Waits(l) => Lacks::Apps(l.iter().map(|a| self.core.of(a, |m| m.title.clone()).unwrap_or_else(|| a.clone())).collect()),
            brought::Lacks::Trouble(t) => Lacks::Trouble(t),
            brought::Lacks::Unknown(l) => {
                let types = self.core.types();
                let unknown = l.into_iter().find(|k| !self.looks.only.contains(k))?;
                let near = closest(&unknown, types.iter().map(|t| t.1.name.as_str()).chain(FILES.iter().map(|f| f.0))).map(String::from);
                Lacks::Unknown(unknown, near)
            }
        })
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

/// Which kinds and infos there are. Every frame asks for them, and they are the same until something changes.
#[derive(Default)]
struct Kept {
    mark: u64,
    types: crate::brings::Types,
    kinds: Option<Vec<Kind>>,
    infos: HashMap<String, Vec<InfoKind>>,
}

/// What the index has, as a source of results: everything, or only the things of some types.
pub struct Finds {
    core: Arc<Core>,
    /// Only these types, and whose area it is that shows them.
    only: Vec<String>,
    app: String,
    waker: Option<Waker>,
    /// The searches that are open, the last one at the end, and the index that they are in.
    lives: Vec<(umodex::ask::Ask, Arc<Live>)>,
    of: Weak<Umodex>,
    told: Arc<AtomicU64>,
    later: Arc<Later>,
    kept: RefCell<Kept>,
    /// Hidden files are shown too.
    pub hidden: bool,
}

impl Finds {
    /// The order of things where nobody says another one: those that belong to a time go by it.
    fn usual_order(&self, kind: &str) -> String {
        let names: Vec<String> = kind.split(';').map(String::from).collect();
        match self.types(&names).iter().find(|t| !t.1.when.is_empty()) {
            Some((_, t)) if t.timed => WHEN.into(),
            Some(_) => format!("{WHEN} desc"),
            None => String::new(),
        }
    }

    /// Everything that the index has.
    pub fn all(core: Arc<Core>, waker: Option<Waker>) -> Finds {
        Finds { core, only: vec![], app: String::new(), waker, lives: vec![], of: Weak::new(), told: Default::default(), later: Default::default(), kept: Default::default(), hidden: false }
    }

    /// Things of these types, for an area of an app.
    pub fn of_types(core: Arc<Core>, app: &str, only: &[String], waker: Option<Waker>) -> Finds {
        Finds { only: only.to_vec(), app: app.into(), ..Finds::all(core, waker) }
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
        let Some(u) = self.core.index() else { return Default::default() };
        let key = format!("{info}\n{base}");
        let mark = self.told.load(Relaxed) + self.core.index.mark();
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
            let (later, waker, told, info, base, core) = (self.later.clone(), self.waker.clone(), self.told.clone(), info.to_string(), base.to_string(), self.core.clone());
            let kinds: Vec<String> = if self.only.is_empty() { FILES[2..].iter().filter(|k| k.0 != "file").map(|k| k.0.to_string()).chain(["folder".to_string()]).collect() } else { self.only.clone() };
            std::thread::spawn(move || {
                std::thread::sleep(wait);
                let mark = told.load(Relaxed) + core.index.mark();
                let mut l: Values = if info == "kind" {
                    kinds.iter().map(|k| (json!(k), u.search(format!("@{k} {base}").as_str(), 0..0).total)).filter(|x| x.1 > 0).collect()
                } else {
                    u.values(&base, inner(&info))
                };
                l.sort_by_key(|x| std::cmp::Reverse(x.1));
                l.truncate(300);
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

/// A value that takes the info away.
pub fn is_none(info: &str, v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::String(s) => s.trim().is_empty(),
        Value::Number(n) => info == "rating" && n.as_f64() == Some(0.0),
        _ => false,
    }
}

/// Infos that all things can have, whoever says them.
fn usual(l: &mut Vec<InfoKind>) {
    for k in [InfoKind::stars(), InfoKind::tags().filter()] {
        if !l.iter().any(|x| inner(&x.name) == inner(&k.name)) {
            l.push(k);
        }
    }
}

impl Finds {
    /// The types of these names: the app of each, and what it says of it.
    fn types(&self, names: &[String]) -> Vec<(String, ItemType)> {
        self.core.types().iter().filter(|t| names.contains(&t.1.name)).cloned().collect()
    }

    /// The types that are meant by a kind. Those that an app shows, if it is none.
    fn names(&self, kind: &str) -> Vec<String> {
        if kind.is_empty() { self.only.clone() } else { kind.split(';').map(String::from).collect() }
    }

    /// The types that a search asks for.
    fn named(&self, ask: &Ask) -> Vec<String> {
        if !ask.kind.is_empty() {
            return vec![ask.kind.clone()];
        }
        let mut l = self.only.clone();
        fn go(q: &Query, out: &mut Vec<String>) {
            match q {
                Query::All(l) | Query::One(l) => l.iter().for_each(|q| go(q, out)),
                Query::Kind(l) => out.extend(l.iter().cloned()),
                _ => (),
            }
        }
        if ask.find.contains('@') {
            go(&parse(&ask.find).query, &mut l);
        }
        l
    }

    /// The kind that is asked for, as the index reads it. What an app shows is always of its types.
    fn kind(&self, ask: &Ask) -> String {
        if ask.kind.is_empty() { self.only.join(";") } else { ask.kind.clone() }
    }

    fn looks(&self, asked: Vec<String>) -> Arc<Looks> {
        let types = self.core.types().iter().map(|(app, t)| (t.name.clone(), (app.clone(), t.icon.clone(), t.hue))).collect();
        Arc::new(Looks { app: self.app.clone(), types, asked, only: self.only.clone() })
    }

    fn row(&self, id: &str) -> Option<(Row, Vec<String>)> {
        let u = self.core.index()?;
        if let Some((app, kind, key)) = read_thing_id(id) {
            return Some((u.thing(app, kind, key)?, vec![kind.into()]));
        }
        let own = || self.only.iter().find_map(|k| Some((u.thing(&self.app, k, id)?, vec![k.clone()])));
        own().or_else(|| Some((u.row_of(&if umodex::id(id).is_some() { id.to_string() } else { whole(id) })?, vec![])))
    }

    /// Whose thing it is, what it calls it, and its type.
    fn owner(&self, kind: &str, id: &str) -> Option<(String, String, ItemType)> {
        let (app, kind, key) = read_thing_id(id).map_or((&*self.app, kind, id), |x| x);
        self.core.type_of(kind).filter(|t| t.0 == app).map(|(app, t)| (app, key.to_string(), t))
    }

    /// Somebody did something with things that are shown. What another app has to do goes there, and what is said about things
    /// beside what their app keeps of them is written down here. What is left comes back.
    pub fn did(&self, what: Did) -> Result<Option<Did>, String> {
        let theirs = |kind: &str, id: &str| self.owner(kind, id).filter(|o| o.0 != self.app);
        Ok(match what {
            Did::Open(i, how) => match theirs(&i.kind, &i.id) {
                Some((app, key, _)) => {
                    self.core.did(&app, vec![Did::Open(Item { id: key, ..i }, how)]);
                    None
                }
                None => Some(Did::Open(i, how)),
            },
            Did::Act(name, l) if !l.is_empty() => {
                let usual = ["cut", "copy", "duplicate", "delete"].contains(&name.as_str());
                let (mut rest, mut others) = (vec![], BTreeMap::<String, Vec<Item>>::new());
                for i in l {
                    match theirs(&i.kind, &i.id) {
                        Some((app, key, t)) if t.actions.iter().any(|a| a.name == name) || usual && !t.files => others.entry(app).or_default().push(Item { id: key, ..i }),
                        _ => rest.push(i),
                    }
                }
                others.into_iter().for_each(|(app, l)| self.core.did(&app, vec![Did::Act(name.clone(), l)]));
                (!rest.is_empty()).then_some(Did::Act(name, rest))
            }
            Did::Set(ids, info, v) => {
                let (mut rest, mut said, mut others) = (vec![], vec![], BTreeMap::<String, Vec<String>>::new());
                for id in ids {
                    let kind = self.get(&id).map(|i| i.kind).unwrap_or_default();
                    match self.owner(&kind, &id) {
                        Some((app, key, t)) if t.infos.iter().any(|i| i.edit && inner(&i.name) == inner(&info)) || info == "title" && !t.files => match app == self.app {
                            true => rest.push(id),
                            false => others.entry(app).or_default().push(key),
                        },
                        Some(_) if info != "title" => said.extend(self.name_of(&id)),
                        _ => rest.push(id),
                    }
                }
                if !said.is_empty() {
                    self.core.say_about(&said, inner(&info), (!is_none(&info, &v)).then(|| v.clone()))?;
                }
                others.into_iter().for_each(|(app, l)| self.core.did(&app, vec![Did::Set(l, info.clone(), v.clone())]));
                (!rest.is_empty()).then_some(Did::Set(rest, info, v))
            }
            what => Some(what),
        })
    }

    /// The file or folder that a thing is.
    pub fn file_of(&self, id: &str) -> Option<String> {
        self.row(id)?.0.file.map(|f| f.path)
    }

    fn kept(&self) -> RefMut<'_, Kept> {
        let (mark, types) = (self.core.index.mark(), self.core.types());
        let mut k = self.kept.borrow_mut();
        if k.mark != mark || !Arc::ptr_eq(&k.types, &types) {
            *k = Kept { mark, types, ..Default::default() };
        }
        k
    }

    fn all_kinds(&self) -> Vec<Kind> {
        let of = |t: &ItemType| Kind::new(&t.name, &t.title, &t.icon, if t.group.is_empty() { "Umodo" } else { &t.group });
        if !self.only.is_empty() {
            let all = self.types(&self.only);
            let file = |n: &String| FILES.iter().find(|f| f.0 == n).map(|f| Kind::new(f.0, f.1, f.2, "Files"));
            return self.only.iter().filter_map(|n| all.iter().find(|t| t.1.name == *n).map(|t| of(&t.1)).or_else(|| file(n))).collect();
        }
        let mut l: Vec<Kind> = FILES.iter().map(|f| Kind::new(f.0, f.1, f.2, "Files")).collect();
        for (_, t) in self.core.types().iter() {
            if !l.iter().any(|x| x.name == t.name) {
                l.push(of(t));
            }
        }
        if let Some(u) = self.core.index() {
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

    fn all_infos(&self, kind: &str) -> Vec<InfoKind> {
        if DATA.iter().any(|d| d.0 == kind) {
            return vec![InfoKind::new("count", "How many", "hash", Shown::Number(String::new())), InfoKind::text("value", "Value", "text").unseen()];
        }
        let time = |n: &str, t: &str| InfoKind::new(n, t, "clock", Shown::Time);
        let names = self.names(kind);
        let types = self.types(&names);
        let mut l = vec![];
        for (_, t) in &types {
            for i in &t.infos {
                if !l.iter().any(|x: &InfoKind| x.name == i.name) {
                    l.push(i.clone());
                }
            }
        }
        if types.iter().any(|t| !t.1.when.is_empty()) && !l.iter().any(|i| i.name == WHEN) {
            l.push(time(WHEN, "When").unseen());
        }
        if names.len() > 1 {
            let all: Vec<(&str, &str, &str, f32)> = types.iter().map(|(_, t)| (&*t.name, &*t.title, &*t.icon, t.hue.unwrap_or(-1.0))).collect();
            l.push(InfoKind { edit: false, ..InfoKind::choice("kind", "Kind", "shapes", &all) }.unseen());
        }
        let has_file = types.is_empty() && (kind.is_empty() || is_file_kind(kind));
        if has_file {
            let number = |n: &str, t: &str, i: &str, u: &str| InfoKind::new(n, t, i, Shown::Number(u.into()));
            let kinds: Vec<(&str, &str, &str, f32)> = FILES[1..].iter().map(|k| (k.0, k.1, k.2, k.3)).collect();
            match kind {
                "image" => l.extend([number("width", "Width", "move-horizontal", "px"), number("height", "Height", "move-vertical", "px"), time("taken", "Taken").unseen(), InfoKind::text("camera", "Camera", "camera").unseen().filter()]),
                "audio" => l.extend([InfoKind::text("artist", "Artist", "mic-vocal").filter().wide(130.0), InfoKind::text("album", "Album", "disc-3").wide(130.0), InfoKind::new("length", "Length", "timer", Shown::Duration), InfoKind::text("genre", "Genre", "guitar").filter().unseen(), number("year", "Year", "calendar", "").unseen(), number("track", "Track", "hash", "").unseen()]),
                "video" => l.extend([InfoKind::new("length", "Length", "timer", Shown::Duration), number("width", "Width", "move-horizontal", "px"), number("height", "Height", "move-vertical", "px")]),
                _ => {}
            }
            l.extend([
                InfoKind::new("size", "Size", "weight", Shown::Size),
                time("modified", "Changed"),
                InfoKind::text("folder", "Folder", "folder").wide(260.0),
                InfoKind { edit: false, ..InfoKind::choice("kind", "Kind", "shapes", &kinds) }.unseen(),
                InfoKind::text("ext", "Ending", "file-type").wide(70.0).filter().unseen(),
                time("created", "Made").unseen(),
            ]);
        }
        usual(&mut l);
        if let Some(u) = self.core.index() {
            // Infos that somebody gave, for all kinds that have them.
            let s = u.state();
            let mut n = 0;
            for (k, name) in s.items.written.iter().enumerate() {
                let known = l.iter().any(|x| inner(&x.name) == name.as_str()) || ["title", "titles", "links-to", "name", "tag", "about", "comment", "thing"].contains(&name.as_str());
                let has = || s.items.having.get(k).is_some_and(|l| if types.is_empty() { !l.is_empty() } else { l.iter().any(|n| names.iter().any(|k| k == s.items.kind_of(*n))) });
                if !known && n < 60 && has() {
                    l.push(InfoKind { edit: true, ..InfoKind::text(name, &explorer::pretty(name), "dot").unseen() });
                    n += 1;
                }
            }
        }
        if !l.iter().any(|i| i.name == "comment") {
            l.push(InfoKind::text("comment", "Comment", "message-square").edit().unseen());
        }
        l
    }

    /// What people call it in the logs: its path, or its ID.
    pub fn name_of(&self, id: &str) -> Option<String> {
        let (r, _) = self.row(id)?;
        r.file.map(|f| f.path).or_else(|| r.id.map(umodex::items::id_text))
    }
}

impl Source for Finds {
    fn kinds(&self) -> Vec<Kind> {
        if let Some(l) = &self.kept().kinds {
            return l.clone();
        }
        let l = self.all_kinds();
        self.kept().kinds = Some(l.clone());
        l
    }

    fn infos(&self, kind: &str) -> Vec<InfoKind> {
        if let Some(l) = self.kept().infos.get(kind) {
            return l.clone();
        }
        let l = self.all_infos(kind);
        self.kept().infos.insert(kind.into(), l.clone());
        l
    }

    fn mark(&self) -> u64 {
        self.told.load(Relaxed) + self.core.index.mark() + self.later.done.load(Relaxed)
    }

    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        let mut parts: Vec<Arc<dyn Found>> = vec![];
        let words = ask.find.trim();
        let Some(u) = self.core.index() else {
            let t = self.core.index.trouble();
            let mut c = Chain::new(parts);
            c.waits = t.is_empty();
            c.trouble = Some(t).filter(|t| !t.is_empty());
            return Arc::new(c);
        };
        let kind = self.kind(ask);
        let looks = self.looks(self.named(ask));
        let hide = self.hides(ask);
        let mut trouble = None;
        let infos: Vec<(String, InfoKind)> = if ask.group.is_empty() { vec![] } else { self.infos(&ask.kind).into_iter().map(|k| (dividing(&k.name, &ask.kind).to_string(), k)).collect() };
        let sorted = |l: Vec<String>| if l.is_empty() { self.usual_order(&kind) } else { order(&l, &ask.kind) };
        let (sort, sorted_by) = (sorted(ask.sort.clone()), order(&ask.group, &ask.kind));
        let mut open = |s: &mut Finds, find: String| {
            let mut a = umodex::ask::Ask { find, ..Default::default() };
            for (l, sort) in [(&sort, true), (&sorted_by, false)] {
                if !l.is_empty() {
                    match if sort { a.clone().sort(l) } else { a.clone().group(l) } { Ok(x) => a = x, Err(e) => trouble = Some(e) }
                }
            }
            let by = a.group.clone();
            Arc::new(Rows::new(&s.core.clone(), s.live(&u, a), &by, &infos, looks.clone(), now)) as Arc<dyn Found>
        };
        let all = text(ask, &kind);
        // In a folder, the folders come first.
        let browses = !ask.at.is_empty() && ask.tree == Tree::Folders && ask.group.is_empty() && matches!(kind.as_str(), "" | "disk") && !words.contains('@');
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
        if self.only.is_empty() { vec![Tree::Folders, Tree::Tags, Tree::Contexts] } else { vec![] }
    }

    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        match tree {
            Tree::Contexts => vec![],
            Tree::Tags => {
                // "work/taxes" is below "work".
                let all = self.later("tag", &(text(&Ask::default(), &self.only.join(";")) + self.hides(&Ask::default())));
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
                let Some(u) = self.core.index() else { return vec![] };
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

    fn right_in(&mut self, ask: &Ask, most: usize, _now: &Now) -> (Vec<Item>, usize) {
        let a = Ask { levels: Some(0), group: vec![], ..ask.clone() };
        let kind = self.kind(&a);
        let (files, folders) = (kind.is_empty() || is_file_kind(&kind), a.tree == Tree::Folders);
        // At the top there are disks, and no files beside them.
        if files && a.at.is_empty() || folders && a.kind == "folder" {
            return (vec![], 0);
        }
        let Some(u) = self.core.index() else { return (vec![], 0) };
        // A search that is done once: the folder is read from its own list.
        let find = text(&a, if folders && matches!(kind.as_str(), "" | "disk") { "file" } else { &kind }) + self.hides(&a);
        let q = umodex::ask::Ask { find, ..Default::default() };
        let p = u.search_until(q.clone().sort(&order(&a.sort, &a.kind)).unwrap_or(q), 0..most, &busy::mark());
        let (rest, looks) = (p.total.saturating_sub(most), self.looks(self.named(&a)));
        // Albums and people can be in no folder, and then they are at the top.
        (p.rows.into_iter().map(|r| item(r, &looks)).filter(|i| !a.at.is_empty() || !folders || i.at.is_empty()).collect(), rest)
    }

    fn follow(&mut self, tree: Tree, places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        let l: Vec<String> = places.iter().filter(|p| !p.is_empty()).map(|p| whole(p)).collect();
        if tree != Tree::Folders || l.is_empty() {
            return None;
        }
        let u = self.core.index()?;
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
        let kind = if DATA.iter().any(|d| d.0 == ask.kind) { String::new() } else { self.kind(ask) };
        let of = |a: &Ask| text(&Ask { kind: String::new(), ..a.clone() }, &kind) + self.hides(ask);
        // Of things that come for a stretch of time there are only those.
        let when = ask.wants.iter().filter(|w| w.0 == WHEN).cloned().collect();
        let (all, some) = (Ask { kind: ask.kind.clone(), wants: when, ..Default::default() }, ask.clone());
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
        if let Some(v) = id.strip_prefix("value/") {
            let (k, t) = v.split_once('/')?;
            return Some(item(Row { kind: k.into(), title: t.into(), ..Default::default() }, &Looks::default()));
        }
        let (r, asked) = self.row(id)?;
        Some(item(r, &self.looks(asked)))
    }

    fn linked(&self, id: &str) -> Vec<(Relation, Item)> {
        if id.starts_with("value/") {
            return vec![];
        }
        let (Some(u), Some(name)) = (self.core.index(), self.name_of(id)) else { return vec![] };
        let looks = self.looks(vec![]);
        u.linked(&name, 200).into_iter().map(|(r, x)| (r, item(x, &looks))).collect()
    }

    fn links(&self, l: &[Item]) -> Vec<Link> {
        let mut out = said_links(l);
        if let Some(u) = self.core.index() {
            // Nobody could tell more of them apart.
            let ids: Vec<String> = l.iter().take(20_000).map(|i| if umodex::id(&i.id).is_some() || i.id.starts_with('@') || !self.app.is_empty() { i.id.clone() } else { whole(&i.id) }).collect();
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
        !DATA.iter().any(|d| d.0 == kind)
    }

    fn period(&self, kind: &str) -> Option<String> {
        let names = self.names(kind);
        let timed = self.types(&names).iter().any(|t| !t.1.when.is_empty());
        timed.then(|| WHEN.into())
    }

    fn usual(&self, kind: &str) -> Option<String> {
        let names = self.names(kind);
        self.types(&names).into_iter().find(|t| t.1.timed && !t.1.usual.is_empty()).map(|t| t.1.usual)
    }

    fn acts(&self, kind: &str) -> (Vec<Action>, Vec<String>) {
        self.core.type_of(kind).map(|(_, t)| (t.actions.into_iter().map(|a| a.only(&[kind])).collect(), t.lacks)).unwrap_or_default()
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

