//! Files as apps use them: read, changed and saved without losing what this version doesn't know.
//!
//! * What can't be read is left out of the app's data, is said in [`File::notes`], and stays in the file.
//! * A file of an older version is brought up to date in memory, and a copy of the old one is kept when it is saved.
//! * A file of a newer version, or one that `needs` something that this version doesn't know, is only shown.
//! * If somebody else saved the file meanwhile, both changes are joined.

use crate::json::{self, Broken};
use crate::merge::{self, Conflict, Prefer};
use crate::schema::{self, Grade, Problem};
use crate::types::common::Head;
use crate::types::metal;
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// What a type of file is made of. For JSONL files, this is the first line.
pub trait Format: Serialize + DeserializeOwned + JsonSchema + PartialEq + Default {
    /// "menu" in "menu/1".
    const TYPE: &'static str;
    /// What it was called before. A file that still says so is read, and says the new name when it is saved.
    const WAS: Option<&'static str> = None;
    /// Goes up when files of the version before would mean something else.
    const VERSION: u32 = 1;
    /// What a file can say in its `needs` that this version knows.
    const KNOWS: &'static [&'static str] = &[];
    fn head(&self) -> &Head;
    /// Brings a file from the version `from` to the next one.
    fn migrate(_from: u32, _file: &mut Value) {}
    /// What is wrong beyond what the schema sees.
    fn problems(&self, _out: &mut Vec<Problem>) {}
}

/// A type whose files are JSONL.
pub trait Lined: Format {
    type Line: Serialize + DeserializeOwned + JsonSchema + PartialEq + Clone;
    fn migrate_line(_from: u32, _line: &mut Value) {}
    fn line_problems(&self, _lines: &[(usize, Self::Line)], _out: &mut Vec<Problem>) {}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    Full,
    /// Only to look at, and why.
    Look(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum NotRead {
    /// Not JSON.
    Broken(Broken),
    /// JSON, but of another type.
    Other(String),
    Disk(String),
}

impl std::fmt::Display for NotRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotRead::Broken(b) => write!(f, "line {}, column {}: {}", b.line, b.column, b.what),
            NotRead::Other(s) | NotRead::Disk(s) => f.write_str(s),
        }
    }
}

/// What happened when a file was saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    /// Nothing had changed, so nothing was written.
    pub same: bool,
    /// Somebody else had changed the file meanwhile; both changes are in it now.
    pub joined: bool,
    /// Where both had changed the same place. The app's own change was kept.
    pub conflicts: Vec<Conflict>,
    /// Where the file of the older version was copied to.
    pub copy: Option<PathBuf>,
}

/// "menu/1" → ("menu", 1).
pub fn read_type(s: &str) -> Option<(&str, u32)> {
    let (n, v) = s.split_once('/')?;
    Some((n, v.parse().ok()?)).filter(|x| !x.0.is_empty() && x.1 > 0)
}

struct Opened {
    access: Access,
    notes: Vec<Problem>,
    old: Option<u32>,
}

/// Looks at the first keys: which type and version it is, and whether this version can change it.
fn open<T: Format>(v: &Value) -> Result<Opened, NotRead> {
    let mut o = Opened { access: Access::Full, notes: vec![], old: None };
    let said = v.get("umodo").and_then(Value::as_str);
    match said.map(read_type) {
        None => o.notes.push(Problem {
            grade: Grade::Odd,
            at: String::new(),
            say: format!("the first key should be \"umodo\": \"{}/{}\", which says what the file is", T::TYPE, T::VERSION),
        }),
        Some(None) => o.notes.push(Problem {
            grade: Grade::Wrong,
            at: "/umodo".into(),
            say: format!("should be a type and a version, like \"{}/{}\"", T::TYPE, T::VERSION),
        }),
        Some(Some((name, version))) => {
            if name != T::TYPE && T::WAS != Some(name) {
                let slip = crate::registry::by_name(name).is_none() && crate::query::words::closest(name, [T::TYPE]).is_some();
                if !slip {
                    return Err(NotRead::Other(format!("this is a file of the type {name}, not {}", T::TYPE)));
                }
                o.notes.push(Problem { grade: Grade::Odd, at: "/umodo".into(), say: format!("read {name} as {}", T::TYPE) });
            }
            if version > T::VERSION {
                o.access = Access::Look(format!("the file is {name}/{version}, but this Umodo only knows {name}/{}; update it to change the file", T::VERSION));
            } else if version < T::VERSION {
                o.old = Some(version);
            }
        }
    }
    let needs = v.get("needs").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let strange: Vec<&str> = needs.filter(|n| !T::KNOWS.contains(n)).collect();
    if !strange.is_empty() && o.access == Access::Full {
        o.access = Access::Look(format!("the file needs what this Umodo doesn't know: {}", strange.join(", ")));
    }
    Ok(o)
}

/// The same for a whole file. One without some of its main keys is read as if there were nothing in them.
fn salvage_file<T: Format>(v: &Value, notes: &mut Vec<Problem>) -> Option<T> {
    if let Ok(t) = T::deserialize(v) {
        return Some(t);
    }
    let (schema, empty, mut all) = (schemars::schema_for!(T).to_value(), value(&T::default()), v.clone());
    let main = schema["$ref"].as_str().and_then(|r| schema.pointer(r.trim_start_matches('#'))).unwrap_or(&schema);
    let needs: Vec<&str> = main["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // Taking out what is wrong can take a main key along.
    for round in 0..=needs.len() {
        for k in &needs {
            if let Some(e) = empty.get(*k).filter(|_| all.get(*k).is_none()) {
                all[*k] = e.clone();
                if round == 0 {
                    notes.push(Problem { grade: Grade::Wrong, at: String::new(), say: format!("\"{k}\" is missing") });
                }
            }
        }
        let left = all.as_object().map_or(0, |m| m.len());
        if let Some(t) = salvage_from(&schema, &mut all, notes) {
            return Some(t);
        }
        if all.as_object().map_or(0, |m| m.len()) == left {
            break;
        }
    }
    None
}

/// Reads what can be read. What can't be is taken out one by one, the smallest part that is wrong each time.
fn salvage<T: DeserializeOwned + JsonSchema>(v: &Value, notes: &mut Vec<Problem>) -> Option<T> {
    if let Ok(t) = T::deserialize(v) {
        return Some(t);
    }
    salvage_from(&schemars::schema_for!(T).to_value(), &mut v.clone(), notes)
}

fn salvage_from<T: DeserializeOwned>(schema: &Value, left: &mut Value, notes: &mut Vec<Problem>) -> Option<T> {
    if let Ok(t) = T::deserialize(&*left) {
        return Some(t);
    }
    for _ in 0..1000 {
        let mut wrong: Vec<Problem> = schema::check(schema, left).into_iter().filter(|p| p.grade == Grade::Wrong && !p.at.is_empty()).collect();
        // From the back, so that the places of the others in a list stay right.
        wrong.sort_by(|a, b| b.at.cmp(&a.at));
        let Some(p) = wrong.first() else { break };
        let (parent, key) = p.at.rsplit_once('/')?;
        match left.pointer_mut(parent) {
            Some(Value::Object(m)) => {
                m.shift_remove(&key.replace("~1", "/").replace("~0", "~"));
            }
            Some(Value::Array(a)) => {
                let i: usize = key.parse().ok()?;
                if i < a.len() {
                    a.remove(i);
                }
            }
            _ => break,
        }
        notes.push(p.clone());
        if let Ok(t) = T::deserialize(&*left) {
            return Some(t);
        }
    }
    None
}

/// A JSON file.
pub struct File<T> {
    /// What the app works with.
    pub data: T,
    pub access: Access,
    /// What was put right, what couldn't be read, what looks odd.
    pub notes: Vec<Problem>,
    raw: Value,
    before: Value,
    seen: String,
    old: Option<u32>,
    /// The whole file as `put` was given it, and what `data` was then.
    put: Option<(Value, Value)>,
    /// What had to be guessed in it, or was left out.
    guessed: Vec<Problem>,
}

/// The JSON of a file or a line of this type. A bracket that is missing goes where the rest fits the type best.
pub(crate) fn read_json<T: JsonSchema>(text: &str) -> Result<(Value, Vec<json::Repair>), Broken> {
    let schema = std::cell::LazyCell::new(|| schemars::schema_for!(T).to_value());
    json::read_as(text, &|v| schema::check(&schema, v).iter().map(|p| if p.grade == Grade::Wrong { 3 } else { 1 }).sum())
}

/// The text of a JSON file, but not half of one that another program is writing.
fn whole_json(path: &Path) -> Result<String, String> {
    crate::disk::read_whole(path, |t, _| if json::read_strict(t).is_ok() { 0 } else { 4 })
}

fn whole_lines(path: &Path) -> Result<String, String> {
    crate::disk::read_whole(path, |t, new| match t.lines().last() {
        _ if t.ends_with('\n') => 0,
        // Written by hand a while ago, or the end of this line and all others are still to come.
        Some(l) if !new && json::read_strict(l).is_ok() => 0,
        _ => 4,
    })
}

fn value<T: Serialize>(t: &T) -> Value {
    serde_json::to_value(t).unwrap_or(Value::Null)
}

/// Reads what was written before a word changed, or in a way that can only be meant as another one. `text` is the file or the
/// line, `at` stands before the places in the notes.
pub(crate) fn as_meant<T: JsonSchema>(text: &str, raw: &mut Value, at: &str, notes: &mut Vec<Problem>) {
    if text.contains("\"idek\"") {
        older_links(raw);
    }
    if (text.contains("row") || text.contains("column")) && metal::odd_rows(raw) {
        lift::<T>(raw, at, notes);
    }
}

/// Spaces were called ideks before, and links to their files said `idek` instead of `space-id`.
fn older_links(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if let Some(i) = m.keys().position(|k| k == "idek")
                && m["idek"].is_string()
                && (m.contains_key("file") || m.contains_key("folder"))
                && !m.contains_key("space-id")
            {
                let id = m.shift_remove("idek").unwrap_or_default();
                m.shift_insert(i, "space-id".into(), id);
            }
            m.values_mut().for_each(older_links);
        }
        Value::Array(l) => l.iter_mut().for_each(older_links),
        _ => {}
    }
}

/// Only slots lie in a row or a column. People and AIs also write panes into one, or lay the apps of a window or the boxes of a
/// page in one. That can only be meant in one way, so it is put right here: see [`metal::lift`].
fn lift<T: JsonSchema>(raw: &mut Value, at: &str, notes: &mut Vec<Problem>) {
    // The same words can stand elsewhere, as in an app's own state. The schema knows where they say how things lie.
    let schema = schemars::schema_for!(T).to_value();
    // Those further inside show once the outer ones are right.
    for _ in 0..1000 {
        let Some(p) = schema::check(&schema, raw).into_iter().find(|p| p.say == metal::ONLY_SLOTS || p.say == metal::NO_ROWS) else { return };
        // The layout, from the place of the word: `/layout` from `/layout/row/2/column`, or `/boxes` from `/boxes/row`.
        let (up, mend): (usize, fn(&mut Value) -> Option<&'static str>) = if p.say == metal::ONLY_SLOTS { (3, metal::lift) } else { (1, metal::reword) };
        let Some(pane) = p.at.rsplitn(up + 1, '/').nth(up) else { return };
        let Some(to) = raw.pointer_mut(pane).and_then(mend) else { return };
        let word = if to == "beside" { "row" } else { "column" };
        notes.push(Problem { grade: Grade::Odd, at: format!("{at}{pane}"), say: format!("only slots lie in a {word}, so what lies in it is `{to}` now") });
    }
}

impl<T: Format> File<T> {
    pub fn new(data: T) -> File<T> {
        File {
            data,
            access: Access::Full,
            notes: vec![],
            raw: Value::Object(Default::default()),
            before: Value::Object(Default::default()),
            seen: String::new(),
            old: None,
            put: None,
            guessed: vec![],
        }
    }

    pub fn read(text: &str) -> Result<File<T>, NotRead> {
        let (mut raw, repairs) = read_json::<T>(text).map_err(NotRead::Broken)?;
        if !raw.is_object() {
            return Err(NotRead::Other(format!("a {} file is one object {{ }}", T::TYPE)));
        }
        let o = open::<T>(&raw)?;
        let note = |r: &json::Repair| Problem { grade: Grade::Odd, at: format!("line {}", r.line), say: r.what.clone() };
        let mut notes: Vec<Problem> = repairs.iter().map(note).collect();
        let guessed = repairs.iter().filter(|r| r.unsure).map(note).collect();
        notes.extend(o.notes);
        for v in o.old.unwrap_or(T::VERSION)..T::VERSION {
            T::migrate(v, &mut raw);
        }
        as_meant::<T>(text, &mut raw, "", &mut notes);
        raw["umodo"] =
            raw.get("umodo").filter(|_| matches!(o.access, Access::Look(_))).cloned().unwrap_or_else(|| format!("{}/{}", T::TYPE, T::VERSION).into());
        let data: T = salvage_file(&raw, &mut notes).ok_or_else(|| NotRead::Other(format!("this can't be read as a {} file", T::TYPE)))?;
        let before = value(&data);
        Ok(File { data, access: o.access, notes, raw, before, seen: text.into(), old: o.old, put: None, guessed })
    }

    /// The whole file, with the changes in it and everything else as it was.
    pub fn json(&self) -> Value {
        let (raw, before) = self.put.as_ref().map_or((&self.raw, &self.before), |p| (&p.0, &p.1));
        let now = value(&self.data);
        let mut v = if now == *before && before.as_object().is_some_and(|m| !m.is_empty()) { raw.clone() } else { merge::patch(raw, before, &now) };
        // The type stands first, also in a file that was made without it.
        if let Value::Object(m) = &mut v
            && m.iter().next().is_none_or(|(k, t)| k != "umodo" || t == "")
        {
            let t = m.shift_remove("umodo").filter(|t| t != "").unwrap_or_else(|| format!("{}/{}", T::TYPE, T::VERSION).into());
            m.shift_insert(0, "umodo".into(), t);
        }
        v
    }

    pub fn text(&self) -> String {
        json::print(&self.json())
    }

    /// The whole file as it was read or saved last.
    pub fn on_disk(&self) -> &Value {
        &self.raw
    }

    /// Takes this for the whole file, as it is to be saved. For programs that work on its JSON, so that nothing in it gets
    /// lost that `T` doesn't know. False: it isn't such a file, and nothing was done.
    pub fn put(&mut self, v: Value) -> bool {
        let Some(data) = salvage_file(&v, &mut vec![]) else { return false };
        self.data = data;
        self.put = Some((v, value(&self.data)));
        true
    }

    pub fn changed(&self) -> bool {
        self.seen.is_empty() || self.put.is_some() || value(&self.data) != self.before
    }

    /// Everything that is wrong or odd in it.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = self.notes.clone();
        self.data.problems(&mut out);
        out
    }

    /// A mistake because of which something in it had to be guessed or left out: somebody is still writing it, or meant
    /// something else. Those who would rather go on with what they had ask for this.
    pub fn mistake(&self) -> Option<Problem> {
        // (A comment gets lost when the file is saved, but what is meant is clear.)
        self.guessed.iter().find(|g| !g.say.starts_with("dropped a /")).cloned().or_else(|| {
            let mut p = self.notes.iter().find(|n| n.grade == Grade::Wrong)?.clone();
            if let Some(n) = schema::line_of(&self.seen, &p.at) {
                p.at = format!("line {n}");
            }
            Some(p)
        })
    }

    pub fn load(path: &Path) -> Result<File<T>, NotRead> {
        Self::read(&whole_json(path).map_err(NotRead::Disk)?)
    }

    /// Whether somebody else has saved it since it was read or saved here. None: it can't be read now.
    pub fn is_other(&self, path: &Path) -> Option<bool> {
        if self.seen.is_empty() { Some(false) } else { whole_json(path).ok().map(|d| d != self.seen) }
    }

    /// Reads what somebody else has saved since. None: nobody has, or it can't be read. Then the good one replaces it.
    fn theirs(&self, disk: Option<&str>) -> Result<Option<(Value, Option<u32>)>, String> {
        let Some(text) = disk.filter(|d| *d != self.seen && !self.seen.is_empty()) else { return Ok(None) };
        let Ok((mut v, _)) = read_json::<T>(text) else { return Ok(None) };
        // One of another type isn't replaced.
        let o = open::<T>(&v).map_err(|e| e.to_string())?;
        if let Access::Look(why) = o.access {
            return Err(why);
        }
        for n in o.old.unwrap_or(T::VERSION)..T::VERSION {
            T::migrate(n, &mut v);
        }
        Ok(Some((v, o.old)))
    }

    /// For programs that know better than `save` how to bring both together: if somebody else has saved the file since, it is
    /// `on_disk` now, and what that was before is returned. What is to be saved then comes with `put`.
    pub fn reread(&mut self, path: &Path) -> Result<Option<Value>, String> {
        let disk = path.exists().then(|| whole_json(path)).transpose()?;
        let theirs = self.theirs(disk.as_deref())?;
        if let Some(disk) = disk.filter(|_| !self.seen.is_empty()) {
            self.seen = disk;
        }
        Ok(theirs.map(|(v, old)| {
            self.old = old;
            std::mem::replace(&mut self.raw, v)
        }))
    }

    /// Saves it, but not if somebody else has done so since. Then it returns None.
    pub fn save_alone(&mut self, path: &Path) -> Result<Option<Saved>, String> {
        let disk = path.exists().then(|| whole_json(path)).transpose()?;
        if !self.seen.is_empty() && disk.as_ref().is_some_and(|d| *d != self.seen) {
            return Ok(None);
        }
        self.write(path, disk, Saved::default()).map(Some)
    }

    /// Saves it. If somebody else has done so since, both changes are in it then.
    pub fn save(&mut self, path: &Path) -> Result<Saved, String> {
        let mut done = Saved::default();
        let disk = path.exists().then(|| whole_json(path)).transpose()?;
        if let Some((theirs, _)) = self.theirs(disk.as_deref())? {
            let (v, conflicts) = merge::merge(&self.raw, &self.json(), &theirs, Prefer::Ours);
            if !self.put(v) {
                return Err(format!("{}: somebody else has changed it, and both can't be put together", path.display()));
            }
            (done.conflicts, done.joined) = (conflicts, true);
        }
        self.write(path, disk, done)
    }

    fn write(&mut self, path: &Path, disk: Option<String>, mut done: Saved) -> Result<Saved, String> {
        if let Access::Look(why) = &self.access {
            return Err(why.clone());
        }
        let v = self.json();
        let text = json::print(&v);
        if disk.as_deref() == Some(text.as_str()) || (!self.changed() && self.old.is_none() && disk.is_some()) {
            done.same = true;
            return Ok(done);
        }
        done.copy = keep_old(path, T::TYPE, self.old, !self.guessed.is_empty(), &self.seen)?;
        crate::disk::write(path, &text)?;
        self.before = value(&self.data);
        (self.raw, self.seen, self.old, self.put, self.guessed) = (v, text, None, None, vec![]);
        Ok(done)
    }
}

/// Before a file of an older version is replaced, or one in which something had to be guessed, a copy of it goes to `_saves`
/// beside it.
fn keep_old(path: &Path, kind: &str, old: Option<u32>, guessed: bool, seen: &str) -> Result<Option<PathBuf>, String> {
    let why = match old {
        Some(v) => format!("{kind} {v}"),
        None if guessed => "as it was".into(),
        None => return Ok(None),
    };
    if !path.exists() {
        return Ok(None);
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(kind);
    let (stem, ext) = name.split_once('.').unwrap_or((name, kind));
    for n in 1.. {
        let number = if n > 1 { format!(" {n}") } else { String::new() };
        let copy = path.with_file_name("_saves").join(format!("{stem} ({why}{number}).{ext}"));
        match crate::disk::read(&copy) {
            Err(_) if !copy.exists() => crate::disk::write(&copy, seen)?,
            // One of an older version that is there already is the one to go back to.
            Ok(t) if t == seen || old.is_some() => {}
            _ => continue,
        }
        return Ok(Some(copy));
    }
    Ok(None)
}

/// A line of a JSONL file.
#[derive(Clone, Debug)]
pub struct Row<L> {
    /// None: the line can't be read, and stays as it is.
    pub data: Option<L>,
    /// Which line of the file it was, from 1. 0 for a new one.
    line: usize,
    /// The line as it was in the file.
    text: String,
    raw: Value,
    before: Value,
    /// Something in it had to be guessed.
    guessed: bool,
}

impl<L: Serialize + DeserializeOwned + JsonSchema + PartialEq> Row<L> {
    pub fn new(data: L) -> Row<L> {
        let nothing = || Value::Object(Default::default());
        Row { data: Some(data), line: 0, text: String::new(), raw: nothing(), before: nothing(), guessed: false }
    }

    /// `mend`: also look for a bracket or a quote that is missing.
    fn read(line: &str, n: usize, mend: bool, notes: &mut Vec<Problem>, bring_up: impl Fn(&mut Value)) -> Row<L> {
        let at = |say: String, grade| Problem { grade, at: format!("line {n}"), say };
        let mut guessed = false;
        let (mut raw, repaired) = match if mend { read_json::<L>(line) } else { json::slips(line) } {
            Ok((v, r)) if v.is_object() => {
                notes.extend(r.iter().map(|r| at(r.what.clone(), Grade::Odd)));
                guessed = r.iter().any(|r| r.unsure);
                (v, !r.is_empty())
            }
            Ok(_) => {
                notes.push(at("a line is one object { }; this one is kept as it is".into(), Grade::Wrong));
                return Row { data: None, line: n, text: line.into(), raw: Value::Null, before: Value::Null, guessed };
            }
            Err(e) => {
                notes.push(at(format!("can't be read, and is kept as it is: {}", e.what), Grade::Wrong));
                return Row { data: None, line: n, text: line.into(), raw: Value::Null, before: Value::Null, guessed };
            }
        };
        let was = raw.clone();
        bring_up(&mut raw);
        as_meant::<L>(line, &mut raw, &format!("line {n}"), notes);
        let mut inner = vec![];
        let data: Option<L> = salvage(&raw, &mut inner);
        notes.extend(inner.into_iter().map(|p| Problem { at: format!("line {n}{}", p.at), ..p }));
        if data.is_none() {
            notes.push(at("can't be read as what it should be, and is kept as it is".into(), Grade::Wrong));
        }
        let before = data.as_ref().map(value).unwrap_or(Value::Null);
        // A line that was put right is written anew. One that can't be used stays letter by letter.
        let text = if data.is_some() && (repaired || raw != was) { String::new() } else { line.to_string() };
        Row { data, line: n, text, raw, before, guessed }
    }

    pub fn json(&self) -> Value {
        match &self.data {
            Some(d) => merge::patch(&self.raw, &self.before, &value(d)),
            None => self.raw.clone(),
        }
    }

    /// The line as it is written. One that wasn't changed stays as it was, letter by letter.
    pub fn text(&self) -> String {
        match &self.data {
            Some(d) if self.text.is_empty() || value(d) != self.before => json::line(&self.json()),
            _ => self.text.clone(),
        }
    }
}

/// A JSONL file.
pub struct Lines<H: Lined> {
    pub head: Row<H>,
    pub rows: Vec<Row<H::Line>>,
    pub access: Access,
    pub notes: Vec<Problem>,
    seen: String,
    old: Option<u32>,
}

impl<H: Lined> Lines<H> {
    pub fn new(head: H, lines: Vec<H::Line>) -> Lines<H> {
        let mut v = value(&head);
        let head = match v["umodo"].as_str() {
            Some("") | None => {
                v["umodo"] = format!("{}/{}", H::TYPE, H::VERSION).into();
                serde_json::from_value(v).unwrap_or(head)
            }
            _ => head,
        };
        Lines { head: Row::new(head), rows: lines.into_iter().map(Row::new).collect(), access: Access::Full, notes: vec![], seen: String::new(), old: None }
    }

    pub fn read(text: &str) -> Result<Lines<H>, NotRead> {
        let text_ = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines: Vec<(usize, &str)> = (1..).zip(text_.lines()).filter(|l| !l.1.trim().is_empty()).collect();
        let mut notes = vec![];
        // The first line says what the file is. Without it, the file is still read.
        let mut first = lines.first().and_then(|l| json::glance(l.1).ok());
        // Somebody printed the whole file over many lines, or as one list.
        if first.is_none()
            && let Ok(v) = json::glance(text_)
            && v.is_array()
        {
            let again: String = v.as_array().into_iter().flatten().map(|l| json::line(l) + "\n").collect();
            let mut l = Self::read(&again)?;
            l.notes.insert(0, Problem { grade: Grade::Odd, at: String::new(), say: "the file is one list, but should have one object per line".into() });
            l.seen = text.into();
            return Ok(l);
        }
        // An AI has answered with a block of Markdown.
        if lines.first().is_some_and(|l| l.1.trim_start().starts_with("```")) {
            let (n, _) = lines.remove(0);
            notes.push(Problem { grade: Grade::Odd, at: format!("line {n}"), say: "took off the Markdown fence (```) around the lines".into() });
            lines.pop_if(|l| l.1.trim() == "```");
        }
        // It can have slipped a little further down.
        let is_head = |v: &Value| v.get("umodo").and_then(Value::as_str).and_then(read_type).is_some_and(|t| t.0 == H::TYPE);
        if !first.as_ref().is_some_and(|v| v.get("umodo").is_some()) {
            let found = lines.iter().take(10).enumerate().find_map(|(i, l)| Some((i, json::glance(l.1).ok()?)).filter(|x| is_head(&x.1)));
            first = found.map(|(i, v)| {
                let l = lines.remove(i);
                if i > 0 {
                    notes.push(Problem {
                        grade: Grade::Odd,
                        at: format!("line {}", l.0),
                        say: "says what the file is, so it is the first line from now on".into(),
                    });
                }
                lines.insert(0, l);
                v
            });
        }
        let headed = first.is_some();
        let mut o = open::<H>(first.as_ref().unwrap_or(&Value::Null))?;
        notes.append(&mut o.notes);
        let version = o.old.unwrap_or(H::VERSION);
        let head = if headed {
            let (n, l) = lines.remove(0);
            let look = matches!(o.access, Access::Look(_));
            Row::read(l, n, true, &mut notes, |v| {
                (version..H::VERSION).for_each(|f| H::migrate(f, v));
                if !look {
                    v["umodo"] = format!("{}/{}", H::TYPE, H::VERSION).into();
                }
            })
        } else {
            let v = serde_json::json!({"umodo": format!("{}/{}", H::TYPE, H::VERSION)});
            Row { data: salvage(&v, &mut vec![]), line: 0, text: String::new(), before: Value::Object(Default::default()), raw: v, guessed: false }
        };
        if head.data.is_none() {
            return Err(NotRead::Other(format!("the first line can't be read as that of a {} file", H::TYPE)));
        }
        // Something else than such a file has nothing but faults. Looking for each of them would take long.
        let mut faults = 0;
        let row = |(n, l)| {
            let r = Row::read(l, n, faults < 100, &mut notes, |v| (version..H::VERSION).for_each(|f| H::migrate_line(f, v)));
            faults += usize::from(r.guessed || r.raw.is_null());
            r
        };
        let rows = lines.into_iter().map(row).collect();
        Ok(Lines { head, rows, access: o.access, notes, seen: text.into(), old: o.old })
    }

    pub fn head(&self) -> &H {
        self.head.data.as_ref().expect("a file is only open with its first line")
    }

    /// The lines that can be read, with their numbers in the file, from 1.
    pub fn good(&self) -> Vec<(usize, H::Line)> {
        self.rows.iter().enumerate().filter_map(|(i, r)| r.data.clone().map(|d| (if r.line > 0 { r.line } else { i + 2 }, d))).collect()
    }

    pub fn text(&self) -> String {
        let mut out = self.head.text() + "\n";
        for r in &self.rows {
            out.push_str(&r.text());
            out.push('\n');
        }
        out
    }

    pub fn changed(&self) -> bool {
        self.seen.is_empty() || self.text() != self.seen
    }

    pub fn problems(&self) -> Vec<Problem> {
        let mut out = self.notes.clone();
        self.head().problems(&mut out);
        self.head().line_problems(&self.good(), &mut out);
        out
    }

    pub fn load(path: &Path) -> Result<Lines<H>, NotRead> {
        Self::read(&whole_lines(path).map_err(NotRead::Disk)?)
    }

    pub fn save(&mut self, path: &Path) -> Result<Saved, String> {
        if let Access::Look(why) = &self.access {
            return Err(why.clone());
        }
        let mut done = Saved::default();
        let disk = path.exists().then(|| whole_lines(path)).transpose()?;
        let mut text = self.text();
        if let Some(theirs) = disk.as_deref().filter(|d| *d != self.seen && !self.seen.is_empty()) {
            let t = Lines::<H>::read(theirs).map_err(|e| e.to_string())?;
            if let Access::Look(why) = t.access {
                return Err(why);
            }
            let all = |s: &str| -> Vec<Value> {
                s.lines().filter(|l| !l.trim().is_empty()).map(|l| json::read(l).map_or_else(|_| Value::String(l.into()), |r| r.0)).collect()
            };
            let (joined, conflicts) = merge::merge_lines(&all(&self.seen), &all(&text), &all(&t.text()), Prefer::Ours);
            // Lines that nobody changed keep their very letters.
            let known: std::collections::HashMap<String, &str> =
                text.lines().chain(theirs.lines()).filter_map(|l| json::read(l).ok().map(|v| (json::line(&v.0), l))).collect();
            let joined: String = joined
                .iter()
                .map(|v| match v {
                    // One that can't be read.
                    Value::String(s) => s.clone() + "\n",
                    v => {
                        let l = json::line(v);
                        known.get(&l).map_or(l.clone(), |k| k.to_string()) + "\n"
                    }
                })
                .collect();
            (text, done.conflicts, done.joined) = (joined, conflicts, true);
        }
        if disk.as_deref() == Some(text.as_str()) {
            done.same = true;
            return Ok(done);
        }
        done.copy = keep_old(path, H::TYPE, self.old, self.head.guessed || self.rows.iter().any(|r| r.guessed), &self.seen)?;
        crate::disk::write(path, &text)?;
        let notes = std::mem::take(&mut self.notes);
        *self = Self::read(&text).map_err(|e| e.to_string())?;
        self.notes = notes;
        Ok(done)
    }
}
