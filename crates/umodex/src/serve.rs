//! Umodex for other programs: one JSON object per line in, and out.
//!
//! A question has an `id` of its own, which stands in the answer too. The word that says what is wanted has the main thing
//! as its value:
//!
//! ```json
//! {"id": 1, "find": "@song rating:>4", "sort": "rating desc; title", "group": "genre", "show": "rating; p.album.year", "rows": [0, 50]}
//! {"id": 2, "watch": "#work", "rows": [0, 50]}
//! {"id": 3, "say": [{"file": "C:/Music/a.flac", "set": {"rating": 5}, "add": {"tag": "live"}}, {"file": "C:/a.pdf", "part": "page=3", "add": {"tag": "important"}}]}
//! {"id": 4, "about": "C:/Music/a.flac"}
//! {"id": 5, "follow": {"file": "../a.flac", "size": 1234}, "from": "C:/Links"}
//! {"id": 6, "explain": "size:>1gb !ext:iso"}
//! {"id": 7, "end": 2}
//! {"id": 8, "find": {"file": "C:/Searches/Best songs.seek"}}
//! ```
//!
//! `find` and `watch` also take what a `.seek` file has in it, or the path of one. `sort`, `group` and `show` count more
//! than what stands there.
//!
//! `"ready": false` in an answer means that a disk is still being read, so that there may be more. `"to-read": 1200`: so many
//! files are still to be looked into for what stands in them.
//!
//! The answer to `say` has the IDs of the items, in the same order. What can't be said is left out, for example about a file
//! that isn't there any more: `{"id": 3, "said": ["01a2b478-7852-75c7-bf6d-26746106b25a", null], "failed": [{"act": 1, "why":
//! "there is nothing at C:/a.pdf"}]}`. If nothing at all can be said, there is an `error` instead.
//!
//! An open search (`watch`) answers again under its `id` whenever its rows change, until `end` names it.

use crate::Umodex;
use crate::ask::Ask;
use crate::export::{page, row};
use crate::items::{id_text, read_id};
use crate::link::To;
use crate::live::Live;
use crate::results::Row;
use crate::see::{Ref, See};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{Map, Value as Json, json};
use std::ops::Range;
use std::path::Path;
use umodo_formats::fold::fold;
use std::sync::{Arc, Mutex};
use umodo_formats::query::Relation;
use umodo_formats::time::Now;
use umodo_formats::types::common::Target;
use umodo_formats::types::info::{Act, Seek};

/// What is said, with `file` or `folder` instead of an item for things that may not be items yet.
pub fn read_act(u: &Umodex, v: &Json) -> Result<Act, String> {
    read_acts(u, std::slice::from_ref(v)).remove(0)
}

pub fn read_acts(u: &Umodex, l: &[Json]) -> Vec<Result<Act, String>> {
    let read = |v: &Json| {
        let mut o = v.as_object().cloned().ok_or("an act is an object")?;
        let path = o.shift_remove("file").or_else(|| o.shift_remove("folder"));
        let part = o.shift_remove("part");
        o.entry("time").or_insert("".into());
        let a: Act = serde_json::from_value(Json::Object(o)).map_err(|e| e.to_string())?;
        let text = |v: Option<Json>| v.as_ref().and_then(Json::as_str).map(str::to_string);
        Ok((a, text(path).map(|p| (p, text(part).unwrap_or_default()))))
    };
    let acts: Vec<Result<_, String>> = l.iter().map(read).collect();
    let at: Vec<(&str, &str)> = acts.iter().flatten().filter_map(|a| a.1.as_ref()).map(|(p, part)| (&p[..], &part[..])).collect();
    let mut about = u.about_all(&at).into_iter();
    let whole = |a: Result<(Act, Option<_>), String>| {
        let (mut a, at) = a?;
        if at.is_some() {
            let b = about.next().unwrap()?;
            (a.item, a.of) = (b.item, a.of.or(b.of));
        }
        if a.item.is_none() && a.moved.is_none() {
            // Something new that isn't a file.
            a.item = Some(id_text(crate::items::new_id(umodo_formats::time::now())));
        }
        Ok(a)
    };
    acts.into_iter().map(whole).collect()
}

/// What `find` or `watch` asks for.
fn ask(u: &Umodex, what: &Json, q: &Json) -> Result<Ask, String> {
    let mut a = match what {
        Json::String(s) => Ask::from(s.as_str()),
        Json::Object(o) => match o.get("file").and_then(Json::as_str) {
            Some(p) => u.saved(p)?,
            None => {
                let mut o = o.clone();
                o.entry("umodo").or_insert("seek/1".into());
                let s: Seek = serde_json::from_value(Json::Object(o)).map_err(|e| e.to_string())?;
                u.ask_of(&s, Path::new(q.get("from").and_then(Json::as_str).unwrap_or("")))?
            }
        },
        _ => return Err("a search is a text, or an object like in a .seek file".into()),
    };
    let list = |k: &str| match q.get(k)? {
        Json::String(s) => Some(s.clone()),
        Json::Array(l) => Some(l.iter().filter_map(Json::as_str).collect::<Vec<_>>().join("; ")),
        _ => None,
    };
    if let Some(s) = list("sort") {
        a = a.sort(&s)?;
    }
    if let Some(s) = list("group") {
        a = a.group(&s)?;
    }
    if let Some(s) = list("show") {
        a = a.show(&s)?;
    }
    Ok(a)
}

fn range(v: Option<&Json>) -> Range<usize> {
    let n = |i: usize| v.and_then(|v| v.get(i)).and_then(Json::as_u64).map(|n| n as usize);
    n(0).unwrap_or(0)..n(1).unwrap_or(100)
}

type Out = Arc<dyn Fn(Json) + Send + Sync>;

/// Answers questions as long as it is held.
pub struct Server {
    u: Arc<Umodex>,
    open: FxHashMap<String, Arc<Live>>,
    out: Out,
}

impl Server {
    pub fn new(u: Arc<Umodex>, out: impl Fn(Json) + Send + Sync + 'static) -> Server {
        Server { u, open: Default::default(), out: Arc::new(out) }
    }

    /// Takes one line, and answers it.
    pub fn line(&mut self, line: &str) {
        let q: Json = match serde_json::from_str(line) {
            Ok(q) => q,
            Err(e) => return (self.out)(json!({"error": format!("not JSON: {e}")})),
        };
        let id = q.get("id").cloned().unwrap_or(Json::Null);
        let answer = self.answer(&q, &id);
        let mut m = Map::new();
        m.insert("id".into(), id);
        match answer {
            Ok(Some(Json::Object(o))) => m.extend(o),
            Ok(Some(v)) => drop(m.insert("answer".into(), v)),
            Ok(None) => return,
            Err(e) => drop(m.insert("error".into(), e.into())),
        }
        (self.out)(Json::Object(m));
    }

    fn answer(&mut self, q: &Json, id: &Json) -> Result<Option<Json>, String> {
        let u = &self.u;
        let text = |k: &str| q.get(k).and_then(Json::as_str);
        if let Some(t) = q.get("find") {
            let ask = ask(u, t, q)?;
            // Right after the start, the disks may still be read.
            let ready = u.wait(std::time::Duration::from_millis(500));
            let start = std::time::Instant::now();
            let hints = umodo_formats::query::parse(&ask.find).hints;
            let mut o = page(&u.search(ask, range(q.get("rows"))));
            o.insert("ms".into(), json!(start.elapsed().as_micros() as f64 / 1000.0));
            if !ready {
                o.insert("ready".into(), false.into());
            }
            if let n @ 1.. = u.to_read() {
                o.insert("to-read".into(), n.into());
            }
            if !hints.is_empty() {
                o.insert("hints".into(), hints.into_iter().map(|h| h.say).collect());
            }
            return Ok(Some(o.into()));
        }
        if let Some(t) = q.get("watch") {
            let (out, i, r) = (self.out.clone(), id.clone(), range(q.get("rows")));
            let last = Mutex::new(None);
            let say = Arc::new(move |l: &Live| {
                // It is told that something may be different: only what is gets out, and in its order.
                let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
                let p = page(&l.page(r.clone()));
                if last.as_ref() != Some(&p) {
                    let mut m = Map::from_iter([("id".to_string(), i.clone())]);
                    m.extend(p.clone());
                    *last = Some(p);
                    out(Json::Object(m));
                }
            });
            let tell = say.clone();
            let l = u.live(ask(u, t, q)?, move |l| tell(l));
            say(&l);
            self.open.insert(id.to_string(), l);
            return Ok(None);
        }
        if let Some(e) = q.get("end") {
            return match self.open.remove(&e.to_string()) {
                Some(_) => Ok(Some(json!({"ended": e}))),
                None => Err(format!("nothing is open under {e}")),
            };
        }
        if let Some(l) = q.get("say") {
            let acts = read_acts(u, l.as_array().map_or(std::slice::from_ref(l), Vec::as_slice));
            let good: Vec<usize> = acts.iter().enumerate().filter(|a| a.1.is_ok()).map(|a| a.0).collect();
            let mut said = vec![Json::Null; acts.len()];
            let mut o = Map::new();
            let failed: Vec<Json> = acts.iter().enumerate().filter_map(|(i, a)| Some(json!({"act": i, "why": a.as_ref().err()?}))).collect();
            if !failed.is_empty() {
                if failed.len() == acts.len() {
                    acts.into_iter().next().unwrap()?;
                    unreachable!();
                }
                o.insert("failed".into(), failed.into());
            }
            for (i, id) in good.into_iter().zip(u.say(acts.into_iter().flatten().collect())?) {
                said[i] = id.into();
            }
            o.insert("said".into(), said.into());
            return Ok(Some(o.into()));
        }
        if let Some(p) = text("about") {
            return u.row_of(p).map(|r| Some(row(&r))).ok_or_else(|| format!("nothing is known about {p}"));
        }
        if let Some(t) = q.get("follow") {
            let t: Target = serde_json::from_value(t.clone()).map_err(|e| e.to_string())?;
            return Ok(Some(match u.follow(&t, text("from").unwrap_or("")) {
                Some(To::File { path, folder, sure, way }) => {
                    json!({if folder { "folder" } else { "file" }: path, "sure": format!("{sure:?}").to_lowercase(), "way": format!("{way:?}").to_lowercase()})
                }
                Some(To::Web(w)) => json!({"web": w}),
                Some(To::Item(i)) => json!({"item": id_text(i)}),
                None => return Err("it isn't found any more".into()),
            }));
        }
        if let Some(t) = text("explain") {
            let s = umodo_formats::query::parse(t);
            return Ok(Some(
                json!({"means": umodo_formats::query::explain(&s, &Now::here()), "hints": s.hints.into_iter().map(|h| h.say).collect::<Vec<_>>()}),
            ));
        }
        Err("one of these is needed: find, watch, end, say, about, follow, explain".into())
    }
}

impl Umodex {
    /// Something by its path or its ID.
    fn seen<T>(&self, what: &str, f: impl FnOnce(&See, Ref) -> T) -> Option<T> {
        let path = if read_id(what).is_some() { what.to_string() } else { self.files().real_path(what) };
        self.files().with(|disks| {
            let place = crate::bind::disk_of(disks, &path).and_then(|d| Some((disks.iter().position(|x| x.stamp == d.stamp)?, d.at_path(&path)?)));
            let (state, now) = (self.state(), Now::here());
            let see = See { state: &state, disks, now: &now, bundles: &[] };
            let r = match (place, state.resting_at(&path)) {
                // Without the lists, only what is known about it can be told.
                (_, Some(n)) => Ref::item(n),
                (Some((disk, entry)), _) => Ref::file(seekore::found::Hit { disk, entry }),
                _ => see.of(state.items.by_id.get(&read_id(what)?).map(|n| state.items.real(*n))?),
            };
            Some(f(&see, r))
        })
    }

    /// What is known about a file, or about an item by its ID.
    pub fn row_of(&self, what: &str) -> Option<Row> {
        let table = || self.in_tables(read_id(what)?, |state, n| See { state, disks: &[], now: &Now::here(), bundles: &[] }.whole_row(Ref::item(n), &[]));
        // What apps have brought for a stretch of time is only there.
        self.seen(what, |see, r| see.whole_row(r, &[])).filter(|r| r.thing.is_some() || r.file.is_some()).or_else(table).or_else(|| self.seen(what, |see, r| see.whole_row(r, &[])))
    }

    /// What something is connected with, and how: the folder that it is in, what is in it, and what somebody has said. At most
    /// so many of each, folders first and then by title. Other files of the same folder are only its siblings if somebody
    /// said so.
    pub fn linked(&self, what: &str, most: usize) -> Vec<(Relation, Row)> {
        self.seen(what, |see, r| {
            let mut seen = vec![r];
            let mut out = vec![];
            for relation in [Relation::Parent, Relation::Child, Relation::Sibling, Relation::Relative] {
                let said = || see.item(r).map_or(vec![], |n| see.state.tied(n, relation).into_iter().map(|o| see.of(o)).collect());
                let mut l: Vec<Ref> = if matches!(relation, Relation::Parent | Relation::Child) { see.next(r, relation, None) } else { said() };
                l.retain(|x| !seen.contains(x));
                let mut l: Vec<(bool, String, Ref)> = l.into_iter().map(|x| (!x.hit().is_some_and(|h| see.disks[h.disk].is_folder(h.entry)), see.title(x).to_lowercase(), x)).collect();
                l.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| umodo_formats::query::natural(&a.1, &b.1)));
                l.dedup_by_key(|x| x.2);
                l.truncate(most);
                seen.extend(l.iter().map(|x| x.2));
                out.extend(l.into_iter().map(|x| (relation, see.whole_row(x.2, &[]))));
            }
            out
        })
        .unwrap_or_default()
    }

    /// How some things are linked with each other: from which one to which one, what the second one is for the first, and
    /// whether that is only so because the text of the first one names the second one. They are given by their paths, as the
    /// index writes them, or by their IDs. What folders they are in isn't told.
    pub fn between(&self, l: &[String]) -> Vec<(usize, usize, Relation, bool)> {
        self.files().with(|disks| {
            let (state, now) = (self.state(), Now::here());
            let see = See { state: &state, disks, now: &now, bundles: &[] };
            let found = |what: &String| match read_id(what) {
                Some(id) => see.of(state.items.real(*state.items.by_id.get(&id)?)).into(),
                None => {
                    let d = crate::bind::disk_of(disks, what)?;
                    Some(Ref::file(seekore::found::Hit { disk: disks.iter().position(|x| x.stamp == d.stamp)?, entry: d.at_path(what)? }))
                }
            };
            let refs: Vec<Option<Ref>> = l.iter().map(found).collect();
            let at: FxHashMap<Ref, usize> = refs.iter().enumerate().filter_map(|(n, r)| Some(((*r)?, n))).collect();
            // Only of those that are items something is known besides their folders.
            let items: Vec<(usize, Ref, u32)> = refs.iter().enumerate().filter_map(|(n, r)| Some((n, (*r)?, see.item((*r)?)?))).collect();
            let mut out = vec![];
            let mut seen: FxHashSet<(usize, usize)> = FxHashSet::default();
            for relation in [Relation::Parent, Relation::Child, Relation::Sibling, Relation::Relative] {
                for (a, _, n) in &items {
                    for b in state.tied(*n, relation).into_iter().filter_map(|o| at.get(&see.of(o)).copied()) {
                        if *a != b && seen.insert((*a.min(&b), *a.max(&b))) {
                            out.push((*a, b, relation, false));
                        }
                    }
                }
            }
            let Ok(links) = umodo_formats::arrange::What::read("links-to").map(|w| see.get(&w)) else { return out };
            let texts: Vec<(usize, Vec<String>)> = items.iter().map(|(a, r, _)| (*a, see.values(*r, &links).iter().map(|v| v.say()).collect::<Vec<_>>())).filter(|x| !x.1.is_empty()).collect();
            if texts.is_empty() {
                return out;
            }
            // Texts name others by their paths or only by their names, notes also without their extension.
            let paths: Vec<String> = refs.iter().map(|r| r.and_then(|r| r.hit()).map_or(String::new(), |h| fold(&disks[h.disk].path(h.entry)))).collect();
            let mut names: FxHashMap<String, Vec<usize>> = FxHashMap::default();
            for (n, r) in refs.iter().enumerate() {
                let Some(r) = r else { continue };
                let name = if paths[n].is_empty() { fold(&see.title(*r)) } else { paths[n].rsplit('/').next().unwrap_or("").to_string() };
                if let Some(short) = [".md", ".markdown"].iter().find_map(|e| name.strip_suffix(e)) {
                    names.entry(short.to_string()).or_default().push(n);
                }
                names.entry(name).or_default().push(n);
            }
            for (a, l) in texts {
                let folder = paths[a].rsplit_once('/').map_or("", |x| x.0);
                for to in l {
                    let to = fold(&to);
                    let tail = to.trim_start_matches(['.', '/']);
                    let Some(of) = names.get(tail.rsplit('/').next().unwrap_or(tail)) else { continue };
                    // Of several with this name: the one whose path is meant, then one in the same folder.
                    let near = |n: &&usize| {
                        let p = paths[**n].trim_end_matches(".md").trim_end_matches(".markdown");
                        let t = tail.trim_end_matches(".md").trim_end_matches(".markdown");
                        (p.ends_with(&format!("/{t}")), paths[**n].rsplit_once('/').is_some_and(|x| x.0 == folder), std::cmp::Reverse(**n))
                    };
                    let Some(b) = of.iter().filter(|b| **b != a).max_by_key(near).copied() else { continue };
                    if seen.insert((a.min(b), a.max(b))) {
                        out.push((a, b, Relation::Relative, true));
                    }
                }
            }
            out
        })
    }
}
