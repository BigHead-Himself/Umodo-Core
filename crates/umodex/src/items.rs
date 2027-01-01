//! Items, and what was said about them: the logs of all devices put together.
//!
//! Each device only writes its own logs, and gets those of the others by whatever keeps the folders in step. They come in
//! any order, late or twice. So nothing here depends on the order in which acts are taken in: each value remembers when it
//! was said and when it was taken away, and the later of the two counts. All devices that have the same logs have the
//! same items.

use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{Map, Value as Json};
use umodo_formats::query::words::{key_stem, kind_stem};
use umodo_formats::time::{Micros, read_utc};
use umodo_formats::types::common::Target;
use umodo_formats::types::info::Act;

/// Items are known by an ID that no two devices can both give: a UUID of version 7, so newer ones are larger.
pub type Id = u128;

/// A new one.
pub fn new_id(at: Micros) -> Id {
    let mut r = [0u8; 10];
    // Without chance from the system, the time alone has to do.
    let _ = getrandom::fill(&mut r);
    let chance = r.iter().fold(0u128, |a, b| a << 8 | *b as u128) & ((1 << 74) - 1);
    ((at / 1000) as u128) << 80 | 7 << 76 | (chance >> 62) << 64 | 0b10 << 62 | chance & ((1 << 62) - 1)
}

pub fn id_text(id: Id) -> String {
    let h = format!("{id:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

pub fn read_id(text: &str) -> Option<Id> {
    let h: String = text.chars().filter(|c| *c != '-').collect();
    (h.len() == 32).then(|| u128::from_str_radix(&h, 16).ok()).flatten()
}

/// When something was said, and on which device: this puts all acts of all devices in one order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stamp {
    pub time: Micros,
    pub device: u32,
}

/// The same number for the same name on every device.
pub fn code(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Numbers instead of names that occur again and again: keys, kinds, who said something.
#[derive(Debug, Default)]
pub struct Names {
    list: Vec<String>,
    of: FxHashMap<String, u32>,
}

impl Names {
    pub fn add(&mut self, name: &str) -> u32 {
        if let Some(n) = self.of.get(name) {
            return *n;
        }
        self.list.push(name.into());
        self.of.insert(name.into(), self.list.len() as u32 - 1);
        self.list.len() as u32 - 1
    }

    pub fn find(&self, name: &str) -> Option<u32> {
        self.of.get(name).copied()
    }

    pub fn name(&self, n: u32) -> &str {
        &self.list[n as usize]
    }
}

/// A value in little room: there can be millions of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Text(Box<str>),
    Number(f64),
    Flag(bool),
    Json(Box<Json>),
}

impl Val {
    pub fn new(v: &Json) -> Val {
        match v {
            Json::String(s) => Val::Text(s.as_str().into()),
            Json::Bool(b) => Val::Flag(*b),
            Json::Number(n) if n.as_f64().is_some_and(|f| umodo_formats::value::number(f) == *v) => Val::Number(n.as_f64().unwrap()),
            v => Val::Json(Box::new(v.clone())),
        }
    }

    pub fn json(&self) -> Json {
        match self {
            Val::Text(s) => Json::String(s.to_string()),
            Val::Number(n) => umodo_formats::value::number(*n),
            Val::Flag(b) => Json::Bool(*b),
            Val::Json(v) => (**v).clone(),
        }
    }

    /// `{"value": 4, "by": "me"}` is the same value as `4`.
    pub(crate) fn core(&self) -> std::borrow::Cow<'_, Val> {
        match self {
            Val::Json(v) => match v.get("value") {
                Some(v) => std::borrow::Cow::Owned(Val::new(v)),
                None => std::borrow::Cow::Borrowed(self),
            },
            v => std::borrow::Cow::Borrowed(v),
        }
    }
}

/// One value of a key.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub value: Val,
    /// When it was last said; never, if it was only taken away so far.
    pub on: Stamp,
    /// Its place among those that were said together.
    pub nr: u32,
    /// When it was last taken away.
    pub off: Stamp,
    pub by: u32,
}

/// All that was ever said for one key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// When all values were replaced for the last time. What was said before doesn't count any more.
    pub set: Stamp,
    pub said: Vec<Said>,
}

impl Info {
    fn is_on(&self, s: &Said) -> bool {
        s.on > s.off && s.on >= self.set
    }

    /// The values that hold now, in the order in which they were said.
    pub fn values(&self) -> impl Iterator<Item = &Said> {
        self.said.iter().filter(|s| self.is_on(s))
    }

    fn say(&mut self, value: Val, at: Stamp, nr: u32, by: u32) {
        match self.said.iter_mut().find(|s| s.value.core() == value.core()) {
            Some(s) if at > s.on => (s.value, s.on, s.nr, s.by) = (value, at, nr, by),
            Some(_) => {}
            None => tight(&mut self.said, Said { value, on: at, nr, off: Stamp::default(), by }),
        }
    }

    fn unsay(&mut self, value: Val, at: Stamp, by: u32) {
        match self.said.iter_mut().find(|s| s.value.core() == value.core()) {
            Some(s) => s.off = s.off.max(at),
            None => tight(&mut self.said, Said { value, on: Stamp::default(), nr: 0, off: at, by }),
        }
    }

    fn replace(&mut self, at: Stamp) {
        self.set = self.set.max(at);
    }

    /// Puts it in an order that doesn't depend on when something was taken in, and forgets what can't matter any more.
    fn tidy(&mut self) {
        let set = self.set;
        // What was said and taken away before everything was replaced.
        self.said.retain(|s| s.on.max(s.off) >= set);
        if self.said.len() > 1 {
            self.said.sort_by(|a, b| (a.on, a.nr).cmp(&(b.on, b.nr)).then_with(|| a.value.core().json().to_string().cmp(&b.value.core().json().to_string())));
        }
    }
}

/// Mostly there is only one, so no room is kept for more.
pub(crate) fn tight<T>(v: &mut Vec<T>, x: T) {
    if v.len() == v.capacity() {
        v.reserve_exact(1.max(v.len() / 2));
    }
    v.push(x);
}

/// A value that only the last act counts for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last<T>(pub Stamp, pub T);

impl<T: Clone> Last<T> {
    fn put(&mut self, at: Stamp, v: &T) {
        if at > self.0 {
            *self = Last(at, v.clone());
        }
    }
}

/// Where an item is on one device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct At {
    pub device: u32,
    pub path: Last<String>,
    /// Since when. That is later than when somebody said so if a folder above it was moved.
    pub since: Stamp,
}

/// What an item is a file, folder or page of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Of {
    /// The last place that anybody named, and whether it is a folder.
    pub file: Last<Option<(String, bool)>>,
    /// The place on each device.
    pub paths: Vec<At>,
    pub size: Last<Option<u64>>,
    pub changed: Last<Option<Micros>>,
    pub created: Last<Option<Micros>>,
    pub quick: Last<Option<String>>,
    pub hash: Last<Option<String>>,
    pub part: Last<Option<String>>,
    /// The newest numbers from disks; those of other disks stay.
    pub ids: Vec<(Stamp, String)>,
    pub names: Vec<String>,
    pub web: Vec<String>,
}

impl Of {
    /// Where it is on this device, as far as anybody has said.
    pub fn path(&self, device: u32) -> Option<&str> {
        self.at(device).map(|p| p.path.1.as_str())
    }

    pub fn at(&self, device: u32) -> Option<&At> {
        self.paths.iter().find(|p| p.device == device)
    }

    /// Notes where something is that nobody has said anything about.
    pub(crate) fn put_here(&mut self, device: u32, at: Stamp, path: &str, folder: bool) {
        self.put(&At { device, path: Last(at, path.into()), since: at });
        self.file.put(at, &Some((path.into(), folder)));
    }

    fn put(&mut self, new: &At) {
        match self.paths.iter_mut().find(|p| p.device == new.device) {
            Some(p) if new.path.0 > p.path.0 => *p = new.clone(),
            Some(_) => {}
            None => tight(&mut self.paths, new.clone()),
        }
    }

    /// A folder was moved on this device. Returns whether this was in it.
    fn moved(&mut self, m: &Move, device: u32) -> bool {
        let Some(p) = self.paths.iter_mut().find(|p| p.device == device && p.path.0 < m.at) else { return false };
        let Some(to) = m.of(&p.path.1) else { return false };
        // It is still as old as it was: what somebody said about the file itself since then counts more.
        p.path.1 = to;
        p.since = p.since.max(m.at);
        true
    }
}

/// A folder has another place.
#[derive(Clone, Debug)]
struct Move {
    at: Stamp,
    from: String,
    to: String,
}

impl Move {
    /// Where something is now that was here.
    fn of(&self, path: &str) -> Option<String> {
        below(path, &self.from).map(|rest| format!("{}{rest}", self.to))
    }
}

/// Something that has infos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// 0: it was only found in a file so far, and nobody has said anything about it.
    pub id: Id,
    pub kind: Last<String>,
    /// By the number of the key, sorted.
    pub infos: Vec<(u32, Info)>,
    /// The relation, the other item, and when that was said or taken back.
    pub ties: Vec<(u32, Id, Stamp, Stamp)>,
    pub of: Option<Box<Of>>,
    pub gone: Stamp,
    /// When something was last said about it, other than that it is gone.
    pub last: Stamp,
    /// The other item that it is the same as.
    pub same: Last<Option<Id>>,
    /// The file in which its infos stand, if they don't come from the logs.
    pub from: Option<String>,
}

impl Item {
    pub fn is_there(&self) -> bool {
        self.last > self.gone && self.same.1.is_none()
    }

    pub fn info(&self, key: u32) -> Option<&Info> {
        self.infos.binary_search_by_key(&key, |i| i.0).ok().map(|i| &self.infos[i].1)
    }

    pub fn info_mut(&mut self, key: u32) -> &mut Info {
        let i = match self.infos.binary_search_by_key(&key, |i| i.0) {
            Ok(i) => i,
            Err(i) => {
                if self.infos.len() == self.infos.capacity() {
                    self.infos.reserve_exact(2);
                }
                self.infos.insert(i, (key, Info::default()));
                i
            }
        };
        &mut self.infos[i].1
    }

    /// Items that it is connected with in this way.
    pub fn tied(&self) -> impl Iterator<Item = (u32, Id)> {
        self.ties.iter().filter(|t| t.2 > t.3).map(|t| (t.0, t.1))
    }

    fn tie(&mut self, relation: u32, to: Id, at: Stamp, on: bool) {
        let i = self.ties.iter().position(|t| t.0 == relation && t.1 == to).unwrap_or_else(|| {
            self.ties.push((relation, to, Stamp::default(), Stamp::default()));
            self.ties.len() - 1
        });
        let t = if on { &mut self.ties[i].2 } else { &mut self.ties[i].3 };
        *t = (*t).max(at);
    }
}

/// All items, and by which words they are found.
#[derive(Debug, Default)]
pub struct Items {
    pub list: Vec<Item>,
    pub by_id: FxHashMap<Id, u32>,
    pub keys: Names,
    /// How each key was written first, for showing it.
    pub written: Vec<String>,
    pub kinds: Names,
    pub people: Names,
    /// For each key, the items that ever had it.
    pub having: Vec<Vec<u32>>,
    /// For each kind, the items that ever were one.
    pub being: Vec<Vec<u32>>,
    been: FxHashSet<(u32, u32)>,
    pub devices: Names,
    quiet: bool,
    /// Folders that were moved on each device, in that order.
    moves: FxHashMap<u32, Vec<Move>>,
    /// What stands in the file of each.
    pub(crate) facts: Vec<Option<Box<crate::facts::Facts>>>,
    /// For items that others were found to be the same as: those, and what was said about the item itself. The item in the
    /// list has all of it.
    same: FxHashMap<u32, Vec<u32>>,
    own: FxHashMap<u32, Box<Item>>,
}

/// What an act has changed.
#[derive(Debug, Default)]
pub struct Told {
    pub items: Vec<u32>,
    /// Folders that moved on a device.
    pub moved: Vec<(u32, String, String)>,
}

/// Whether an act can be taken in, whatever its time is.
pub fn check(a: &Act) -> Result<(), String> {
    let is_id = |id: &str| read_id(id).map(|_| ()).ok_or_else(|| format!("{id:?} is not the ID of an item"));
    match &a.item {
        Some(id) => is_id(id)?,
        None if a.moved.is_some() => {}
        None => return Err("the item is missing".into()),
    }
    a.same_as.as_deref().filter(|o| !o.is_empty()).map_or(Ok(()), is_id)
}

impl Items {
    pub fn key(&mut self, name: &str) -> u32 {
        let n = self.keys.add(&key_stem(name));
        if n as usize == self.having.len() {
            self.having.push(vec![]);
            self.written.push(name.trim().into());
        }
        n
    }

    fn kind(&mut self, name: &str) -> u32 {
        let n = self.kinds.add(&kind_stem(name));
        if n as usize == self.being.len() {
            self.being.push(vec![]);
        }
        n
    }

    /// The item with this ID, which is made if nobody has spoken of it yet.
    pub fn item(&mut self, id: Id) -> u32 {
        if let Some(n) = self.by_id.get(&id) {
            return *n;
        }
        self.list.push(Item { id, ..Default::default() });
        let n = self.list.len() as u32 - 1;
        self.by_id.insert(id, n);
        n
    }

    /// The item that counts for this one, if some were found to be the same.
    pub fn real(&self, mut n: u32) -> u32 {
        for _ in 0..16 {
            match self.list[n as usize].same.1.and_then(|id| self.by_id.get(&id)) {
                Some(o) if *o != n => n = *o,
                _ => break,
            }
        }
        n
    }

    /// Takes in one act. It doesn't matter if it was taken in before.
    pub fn act(&mut self, a: &Act, device: &str, told: &mut Told) -> Result<(), String> {
        let time = read_utc(&a.time).ok_or_else(|| format!("{:?} is not a time", a.time))?;
        let at = Stamp { time, device: code(device) };
        let dev = self.devices.add(device);
        if let Some(m) = &a.moved {
            self.moved(dev, at, &m.from, &m.to, told);
        }
        let Some(id) = &a.item else { return if a.moved.is_some() { Ok(()) } else { Err("the item is missing".into()) } };
        let id = read_id(id).ok_or_else(|| format!("{id:?} is not the ID of an item"))?;
        let n = self.item(id);
        if let Some(mut o) = self.own.remove(&n) {
            std::mem::swap(&mut *o, &mut self.list[n as usize]);
            self.say(n, a, at, dev);
            std::mem::swap(&mut *o, &mut self.list[n as usize]);
            self.own.insert(n, o);
        }
        self.say(n, a, at, dev);
        told.items.push(n);
        // What was said about the other one holds for this one too.
        let to = self.real(n);
        if to != n {
            self.say(to, a, at, dev);
            told.items.push(to);
        }
        match a.same_as.as_deref() {
            None => {}
            Some("") => self.same_as(n, None, at, told),
            Some(o) => {
                let o = read_id(o).ok_or_else(|| format!("{o:?} is not the ID of an item"))?;
                // Whoever says it: the older one of the two stays.
                if o != id {
                    let large = self.item(o.max(id));
                    self.item(o.min(id));
                    self.same_as(large, Some(o.min(id)), at, told);
                }
            }
        }
        Ok(())
    }

    /// This item is the same as an older one, or is a thing of its own again.
    fn same_as(&mut self, n: u32, to: Option<Id>, at: Stamp, told: &mut Told) {
        let (was, before) = (self.list[n as usize].same.1, self.real(n));
        self.list[n as usize].same.put(at, &to);
        if let Some(o) = self.own.get_mut(&n) {
            o.same.put(at, &to);
        }
        let now = self.list[n as usize].same.1;
        if now == was {
            return;
        }
        if let Some(l) = was.and_then(|w| self.same.get_mut(self.by_id.get(&w)?)) {
            l.retain(|o| *o != n);
        }
        if let Some(o) = now.map(|id| self.item(id)) {
            self.same.entry(o).or_default().push(n);
        }
        for x in [n, before, self.real(n)] {
            self.put_together(x);
            told.items.push(x);
        }
    }

    /// What was said about an item, and about all others that are the same.
    fn put_together(&mut self, n: u32) {
        let mut others: Vec<u32> = vec![];
        let mut open = vec![n];
        while let Some(x) = open.pop() {
            for o in self.same.get(&x).into_iter().flatten() {
                if !others.contains(o) {
                    others.push(*o);
                    open.push(*o);
                }
            }
        }
        let own =
            if others.is_empty() { self.own.remove(&n) } else { Some(self.own.entry(n).or_insert_with(|| Box::new(self.list[n as usize].clone())).clone()) };
        let Some(own) = own else { return };
        let was = std::mem::replace(&mut self.list[n as usize], *own);
        for o in others {
            let x = self.own.get(&o).map_or_else(|| self.list[o as usize].clone(), |o| (**o).clone());
            self.join(&x, n);
        }
        self.had(n, &was);
    }

    fn say(&mut self, n: u32, a: &Act, at: Stamp, dev: u32) {
        let by = self.people.add(a.by.as_deref().unwrap_or("user"));
        if let Some(k) = &a.r#is {
            self.be(n, k);
            self.list[n as usize].kind.put(at, k);
        }
        for (list, how) in [(&a.set, 0), (&a.add, 1), (&a.drop, 2)] {
            for (key, v) in &list.0 {
                let k = self.key(key);
                let i = &mut self.list[n as usize];
                let new = i.info(k).is_none();
                let info = i.info_mut(k);
                if how == 0 || how == 2 && *v == Json::Bool(true) {
                    info.replace(at);
                }
                match (how, v) {
                    (2, Json::Bool(true)) => {}
                    (2, Json::Array(l)) => l.iter().for_each(|v| info.unsay(Val::new(v), at, by)),
                    (2, v) => info.unsay(Val::new(v), at, by),
                    (_, Json::Array(l)) => l.iter().enumerate().for_each(|(k, v)| info.say(Val::new(v), at, k as u32, by)),
                    (_, v) => info.say(Val::new(v), at, 0, by),
                }
                info.tidy();
                if new && !self.quiet {
                    self.having[k as usize].push(n);
                }
            }
        }
        for (list, on) in [(&a.ties, true), (&a.unties, false)] {
            for (r, v) in list {
                let r = self.keys.add(&key_stem(r));
                while self.having.len() <= r as usize {
                    self.having.push(vec![]);
                    self.written.push(self.keys.name(self.having.len() as u32 - 1).to_string());
                }
                let ids: Vec<Id> = match v {
                    Json::Array(l) => l.iter().filter_map(|v| v.as_str().and_then(read_id)).collect(),
                    v => v.as_str().and_then(read_id).into_iter().collect(),
                };
                ids.into_iter().for_each(|to| self.list[n as usize].tie(r, to, at, on));
            }
        }
        if let Some(t) = &a.of {
            let i = &mut self.list[n as usize];
            of(i.of.get_or_insert_default(), t, at, dev, &mut self.devices, &self.moves);
        }
        let i = &mut self.list[n as usize];
        if a.gone {
            i.gone = i.gone.max(at);
        } else {
            i.last = i.last.max(at);
        }
    }

    /// What a file says about it, above what stands in the logs.
    pub(crate) fn lay(&mut self, n: u32, a: &Act, at: Stamp) {
        self.quiet = true;
        self.say(n, a, at, 0);
        self.quiet = false;
    }

    /// Notes the infos that it didn't have before.
    pub(crate) fn had(&mut self, n: u32, was: &Item) {
        let new: Vec<u32> = self.list[n as usize].infos.iter().map(|i| i.0).filter(|k| was.info(*k).is_none()).collect();
        new.into_iter().for_each(|k| self.having[k as usize].push(n));
    }

    pub(crate) fn be(&mut self, n: u32, kind: &str) {
        let k = self.kind(kind);
        if self.been.insert((k, n)) {
            self.being[k as usize].push(n);
        }
    }

    fn moved(&mut self, dev: u32, at: Stamp, from: &str, to: &str, told: &mut Told) {
        let l = self.moves.entry(dev).or_default();
        if l.iter().any(|m| m.at == at) {
            return;
        }
        let m = Move { at, from: from.into(), to: to.into() };
        l.insert(l.partition_point(|x| x.at < at), m.clone());
        for (n, i) in self.list.iter_mut().enumerate() {
            if i.of.as_mut().is_some_and(|o| o.moved(&m, dev)) {
                told.items.push(n as u32);
            }
        }
        for o in self.own.values_mut().filter_map(|i| i.of.as_mut()) {
            o.moved(&m, dev);
        }
        told.moved.push((dev, m.from, m.to));
    }

    /// The same move for an item that isn't in the list just now.
    pub(crate) fn move_too(&self, i: &mut Item, a: &Act, device: &str) {
        let (Some(m), Some(time), Some(dev), Some(o)) = (&a.moved, read_utc(&a.time), self.devices.find(device), &mut i.of) else { return };
        o.moved(&Move { at: Stamp { time, device: code(device) }, from: m.from.clone(), to: m.to.clone() }, dev);
    }

    /// All that was said about `x` is said about `b` too.
    fn join(&mut self, x: &Item, b: u32) {
        for (k, info) in &x.infos {
            let to = self.list[b as usize].info_mut(*k);
            to.replace(info.set);
            for s in &info.said {
                if s.on > Stamp::default() {
                    to.say(s.value.clone(), s.on, s.nr, s.by);
                }
                if s.off > Stamp::default() {
                    to.unsay(s.value.clone(), s.off, s.by);
                }
            }
            to.tidy();
        }
        if !x.kind.1.is_empty() {
            self.be(b, &x.kind.1);
        }
        let y = &mut self.list[b as usize];
        y.kind.put(x.kind.0, &x.kind.1);
        for (r, to, on, off) in &x.ties {
            y.tie(*r, *to, *on, true);
            y.tie(*r, *to, *off, false);
        }
        if let Some(x) = &x.of {
            let y = y.of.get_or_insert_default();
            y.file.put(x.file.0, &x.file.1);
            y.size.put(x.size.0, &x.size.1);
            y.changed.put(x.changed.0, &x.changed.1);
            y.created.put(x.created.0, &x.created.1);
            y.quick.put(x.quick.0, &x.quick.1);
            y.hash.put(x.hash.0, &x.hash.1);
            y.part.put(x.part.0, &x.part.1);
            x.paths.iter().for_each(|p| y.put(p));
            x.ids.iter().for_each(|(at, id)| number(&mut y.ids, *at, id));
            add(&mut y.names, &x.names);
            add(&mut y.web, &x.web);
        }
        y.last = y.last.max(x.last);
        y.gone = y.gone.max(x.gone);
    }
}

/// What is left of a path below this folder: `/a/b.txt`, or nothing for the folder itself.
pub fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let f = folder.trim_end_matches('/');
    path.strip_prefix(f).filter(|r| r.is_empty() || r.starts_with('/'))
}

fn add(to: &mut Vec<String>, more: &[String]) {
    for m in more {
        if !to.contains(m) {
            to.push(m.clone());
        }
    }
    // The same on all devices, in whatever order it came.
    to.sort();
}

/// A file has one number per disk: the last that was said for it.
fn number(ids: &mut Vec<(Stamp, String)>, at: Stamp, id: &str) {
    let disk = |s: &str| s.rfind(':').unwrap_or(0);
    match ids.iter_mut().find(|x| x.1[..disk(&x.1)] == id[..disk(id)]) {
        Some(x) => {
            if at > x.0 {
                *x = (at, id.into());
            }
        }
        None => tight(ids, (at, id.into())),
    }
    ids.sort_by(|a, b| a.1.cmp(&b.1));
}

fn of(o: &mut Of, t: &Target, at: Stamp, dev: u32, devices: &mut Names, moves: &FxHashMap<u32, Vec<Move>>) {
    // Where a file is by now that was here at that time.
    let now = |device: u32, p: &str| {
        moves.get(&device).into_iter().flatten().filter(|m| m.at > at).fold(At { device, path: Last(at, p.into()), since: at }, |p, m| match m.of(&p.path.1) {
            Some(to) => At { device, path: Last(at, to), since: m.at },
            None => p,
        })
    };
    if let Some(p) = t.file.as_ref().map(|p| (p.clone(), false)).or_else(|| t.folder.as_ref().map(|p| (p.clone(), true))) {
        // A whole path is a place on the device that says it.
        if p.0.starts_with('/') || p.0.get(1..2) == Some(":") {
            o.put(&now(dev, &p.0));
        }
        o.file.put(at, &Some(p));
    }
    for (d, p) in &t.paths {
        if let Some(p) = p.as_str() {
            o.put(&now(devices.add(d), p));
        }
    }
    let put = |to: &mut Last<Option<String>>, v: &Option<String>| {
        if v.is_some() {
            to.put(at, v);
        }
    };
    if t.size.is_some() {
        o.size.put(at, &t.size);
    }
    for (to, t) in [(&mut o.changed, &t.changed), (&mut o.created, &t.created)] {
        if let Some(t) = t.as_deref().and_then(read_utc) {
            to.put(at, &Some(t));
        }
    }
    put(&mut o.quick, &t.quick);
    put(&mut o.hash, &t.hash);
    put(&mut o.part, &t.part);
    t.ids.iter().for_each(|id| number(&mut o.ids, at, id));
    add(&mut o.names, &t.names);
    add(&mut o.web, &t.web);
}

/// The infos as they are written: one value, or a list of them.
pub fn infos_json(items: &Items, n: u32) -> Map<String, Json> {
    let mut m = Map::new();
    for k in items.keys_of(n) {
        let mut l: Vec<Json> = items.values(n, k).map(Val::json).collect();
        if !l.is_empty() {
            m.insert(items.written[k as usize].clone(), if l.len() == 1 { l.pop().unwrap() } else { Json::Array(l) });
        }
    }
    m
}
