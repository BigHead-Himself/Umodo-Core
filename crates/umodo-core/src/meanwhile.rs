//! What the core does for apps that don't run. It starts them at a time that they asked for, says which of their contexts hold,
//! and starts them when something changes that they worked these out from. Apps that nobody uses any more it ends.

use crate::core::Core;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use trakore::{MINUTE, SECOND, Tracks};
use umodo_formats::types::run::Context;
use umodo_host::{AppKind, Manifest, ToApp, pulse};
use umodo_sdk::meanwhile::{At, Fits, Limit, Meanwhile};

/// So long an app stays after the last thing of it was closed: who opens it again doesn't wait for it.
const STAYS: Duration = Duration::from_secs(300);
/// The same for one that nobody has opened: the core has started it.
const SOON: Duration = Duration::from_secs(20);

/// What an app has left to the core, and which version of it did.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    version: String,
    #[serde(flatten)]
    left: Meanwhile,
}

/// `local/settings/meanwhile.json`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    apps: BTreeMap<String, Kept>,
    /// What the logs of things were like when Umodo saw them last: any number that is another one once they are different.
    logs: u64,
}

#[derive(Default)]
struct State {
    book: Option<Book>,
    /// It is different from the file.
    changed: bool,
    rounds: u64,
    /// What the things of an app were like when it saw them last.
    things: BTreeMap<String, u64>,
    /// How much there is for each limit, and in which minute that was counted.
    counted: Vec<(Limit, i64, i64)>,
    /// Apps that were started once since Umodo runs, by their versions, because they were new or in the middle of something.
    begun: BTreeSet<(String, String)>,
    /// Those that nobody has opened since the core has started them.
    brief: BTreeSet<String>,
    /// Those that the core has started or told that it is time, and that haven't said yet what comes next.
    waits: BTreeSet<String>,
    /// Since when nobody uses those that run.
    idle: BTreeMap<String, Instant>,
    /// Those with contexts that only they know and that somebody asks for, and for which hotkeys, menus and triggers that was
    /// found out.
    asked: ([u64; 4], BTreeSet<String>),
}

#[derive(Default)]
pub struct Whiles {
    state: Mutex<State>,
    /// Held while it is found out what holds, until it is said.
    saying: Mutex<()>,
    /// Something was said about things.
    things: AtomicBool,
    /// Kinds of tracks that have something new.
    tracks: Mutex<BTreeSet<String>>,
    /// Apps that somebody else has changed a setting of.
    settings: Mutex<BTreeSet<String>>,
    /// For tests: how long apps stay, instead of what is usual.
    pub stays: Mutex<Option<Duration>>,
}

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Whiles {
    /// There is something new in a track of this kind. Without one: in all of them.
    pub(crate) fn heard_track(&self, kind: &str) {
        hold(&self.tracks).insert(kind.into());
    }

    /// Something in the past of a track is different now.
    pub(crate) fn changed_track(&self, kind: &str) {
        self.heard_track(kind);
        hold(&self.state).counted.retain(|c| !kind.is_empty() && c.0.track != kind && c.0.said.as_ref().is_none_or(|s| s.0 != kind));
    }

    pub(crate) fn heard_things(&self) {
        self.things.store(true, Relaxed);
    }

    /// An app is started that nobody has opened.
    pub(crate) fn begins(&self, app: &str) {
        hold(&self.state).brief.insert(app.into());
    }
}

/// A number for what some kinds of things are like. Another one: something about them is different.
fn like(u: &umodex::Umodex, kinds: &[String]) -> u64 {
    let mut n = 1u64;
    for k in kinds {
        // What apps have brought is no news for them.
        for r in &u.said(&[k]) {
            let mut h = DefaultHasher::new();
            crate::items::thing(r).to_string().hash(&mut h);
            n = n.wrapping_add(h.finish());
        }
    }
    n
}

/// The same for the files in a folder, by their sizes and times.
fn files(folder: &Path, n: &mut u64) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            files(&e.path(), n);
        } else {
            let mut h = DefaultHasher::new();
            (e.path(), m.len(), m.modified().ok()).hash(&mut h);
            *n = n.wrapping_add(h.finish());
        }
    }
}

/// How much time of a track counts for a limit, from a moment on until now.
fn count(t: &Tracks, l: &Limit, from: i64, now: i64) -> i64 {
    let mut said: Vec<(i64, i64)> = vec![];
    if let Some((kind, info)) = &l.said {
        said = t.meant(kind).iter().flat_map(|n| t.read(n, from, now, now)).filter(|r| r.v[info].is_string()).map(|r| (r.t, r.end())).collect();
        said.sort();
    }
    let main = trakore::known(&l.track).map_or("", |k| k.main);
    let least = (l.shortest * SECOND as f64) as i64;
    // There can be many of them, for thousands of records.
    let plain = |l: &[Fits]| -> Vec<(At, String)> { l.iter().map(|f| (f.at, At::plain(&f.has))).collect() };
    let (only, without) = (plain(&l.only), plain(&l.without));
    let asks = !only.is_empty() || !without.is_empty();
    let mut all = 0;
    for name in t.meant(&l.track) {
        // What the stretch is that goes on, until when, and how much of it there is.
        let mut piece: Option<(String, i64, i64)> = None;
        let mut end = |p: &mut Option<(String, i64, i64)>| all += p.take().map_or(0, |p| if p.2 >= least { p.2 } else { 0 });
        for r in t.read(&name, from, now, now) {
            let (mut at, to) = (r.t.max(from), r.end().min(now));
            let low = if asks { At::ALL.map(|a| r.v[a.info()].as_str().unwrap_or("").to_lowercase()) } else { Default::default() };
            let any = |l: &[(At, String)]| l.iter().any(|f| f.0.fits(&f.1, &low[f.0 as usize]));
            let counts = (only.is_empty() || any(&only)) && !any(&without);
            let what = r.what(main).to_string();
            if what.is_empty() && !main.is_empty() {
                continue;
            }
            let first = said.partition_point(|s| s.0 < at).saturating_sub(4);
            let mut over = said[first..].iter().filter(|s| s.1 > r.t).take_while(|s| s.0 < to);
            while at < to {
                let next = over.next();
                let until = next.map_or(to, |s| s.0.clamp(at, to));
                if until > at && counts {
                    match &mut piece {
                        Some(p) if p.0 == what && at - p.1 < MINUTE => (p.1, p.2) = (until, p.2 + until - at),
                        _ => {
                            end(&mut piece);
                            piece = Some((what.clone(), until, until - at));
                        }
                    }
                }
                if until > at && !counts || next.is_some() {
                    end(&mut piece);
                }
                at = next.map_or(to, |s| s.1.clamp(until, to));
            }
        }
        end(&mut piece);
    }
    all
}

/// Whether a context asks for one of these.
fn asks(c: &Context, names: &[&str]) -> bool {
    match c {
        Context::Name(n) => is_one(n.trim_start_matches('!'), names),
        Context::Is(h) => h.not.as_ref().is_some_and(|c| asks(c, names)),
    }
}

fn is_one(n: &str, names: &[&str]) -> bool {
    names.iter().any(|x| n.strip_prefix(x).is_some_and(|r| r.is_empty() || r.starts_with('/')))
}

impl Core {
    fn book(&self) -> std::path::PathBuf {
        self.home.local("settings").join("meanwhile.json")
    }

    fn whiles(&self) -> MutexGuard<'_, State> {
        let mut s = hold(&self.whiles.state);
        if s.book.is_none() {
            s.book = Some(std::fs::read_to_string(self.book()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default());
        }
        s
    }

    fn logs(&self) -> u64 {
        let mut n = 1;
        files(&self.home.stuff().join("umodex"), &mut n);
        n
    }

    fn version_of(&self, app: &str) -> String {
        self.versions.read().unwrap().get(app).map_or_else(|| crate::home::VERSION.into(), |v| v.now.clone())
    }

    /// What an app wants to be done for it from now on.
    pub fn leave(self: &Arc<Core>, app: &str, mut left: Meanwhile) {
        let own = |c: &mut String| if !c.contains(':') { *c = format!("{app}:{c}") };
        left.holds.iter_mut().for_each(|h| own(&mut h.context));
        left.limits.iter_mut().for_each(|l| own(&mut l.context));
        let new = Kept { version: self.version_of(app), left };
        {
            let mut s = self.whiles();
            let b = s.book.as_mut().unwrap();
            if b.apps.get(app) != Some(&new) {
                b.apps.insert(app.into(), new);
                s.changed = true;
            }
            // It has seen its things as they are now.
            s.things.remove(app);
            s.waits.remove(app);
        }
        self.whiles.heard_things();
        self.say_what_holds();
    }

    /// The same for all apps, for whoever wants to see it.
    pub fn left(&self) -> Value {
        json!(self.whiles().book.as_ref().unwrap().apps)
    }

    /// Says which contexts hold now of those that were left to the core.
    pub(crate) fn say_what_holds(&self) {
        let _one = hold(&self.whiles.saying);
        let now = self.now();
        let (minute, day) = (now.at / MINUTE, umodo_sdk::kit::day_start(umodo_sdk::kit::day_of(now.at, &now), &now));
        let (apps, mut counted) = {
            let s = self.whiles();
            (s.book.as_ref().unwrap().apps.clone(), s.counted.clone())
        };
        let there = self.apps.read().unwrap().clone();
        let mut next = vec![];
        for (app, k) in apps {
            let mut l = vec![];
            if there.iter().any(|m| m.name == app) {
                l.extend(k.left.holds.iter().filter(|h| h.from <= now.at && now.at < h.to).map(|h| h.context.clone()));
                for limit in &k.left.limits {
                    let n = match counted.iter().position(|c| c.0 == *limit && c.1 == minute) {
                        Some(n) => counted.swap_remove(n).2,
                        None => count(&self.tracks, limit, day, now.at),
                    };
                    next.push((limit.clone(), minute, n));
                    if n as f64 >= limit.minutes * MINUTE as f64 {
                        l.push(format!("{}/{}", limit.context, n / MINUTE));
                    }
                }
            }
            l.sort();
            l.dedup();
            self.say(&format!("{app}, meanwhile"), l);
        }
        hold(&self.whiles.state).counted = next;
        self.say("trakore", if self.tracking_paused().is_some() { vec!["tracker:paused".into()] } else { vec![] });
    }

    /// A setting of an app was changed.
    pub(crate) fn heard_setting(&self, app: &str) {
        if self.app(app).is_none_or(|m| m.kind == AppKind::Core) {
            return;
        }
        hold(&self.whiles.settings).insert(app.into());
        let app = app.to_string();
        self.window(move |s| if s.apps.running.contains_key(&app) { s.apps.say(&app, ToApp::Event { name: "settings".into(), with: Value::Null }) });
    }

    /// Whether a hotkey, a menu or a trigger that is on asks for a context that only the app itself knows.
    fn is_asked_for(&self, m: &Manifest) -> bool {
        let names: Vec<&str> = m.contexts.iter().filter(|c| c.awake).map(|c| &*c.name).collect();
        !names.is_empty()
            && (self.keys.all().all.iter().any(|b| !b.off && b.when.iter().any(|c| asks(c, &names)))
                || self.triggers.all.read().unwrap().iter().map(|t| &t.doc).filter(|d| !d.off).any(|d| d.when.iter().chain(d.cases.iter().flat_map(|c| &c.when)).any(|c| asks(c, &names)) || d.on.track.as_ref().is_some_and(|t| is_one(t, &names)))
                || self.menus.all.read().unwrap().iter().any(|m| serde_json::to_string(&*m.doc).is_ok_and(|t| names.iter().any(|n| t.contains(&format!("\"{n}")) || t.contains(&format!("\"!{n}"))))))
    }

    /// Once a second: gives apps what they have asked for while they don't run, and ends those that nobody uses any more.
    pub fn look_after_apps(self: &Arc<Core>) {
        self.say_what_holds();
        let now = self.now().at;
        let apps: Vec<Arc<Manifest>> = self.apps.read().unwrap().iter().filter(|m| m.kind != AppKind::Core).cloned().collect();
        // Those that run, and whether they are at something right now.
        let runs: BTreeMap<String, bool> = pulse::all().iter().filter(|p| !p.is_over()).fold(BTreeMap::new(), |mut m, p| {
            *m.entry(p.app.clone()).or_default() |= p.at().is_some();
            m
        });
        let tracks = std::mem::take(&mut *hold(&self.whiles.tracks));
        let settings = std::mem::take(&mut *hold(&self.whiles.settings));
        let open = self.opened.read().unwrap().clone();
        self.look_after_brings(|app| runs.contains_key(app));
        let wanted = self.brings.apps();
        for m in apps.iter().filter(|m| !runs.contains_key(&m.name)) {
            self.say(&m.name, vec![]);
        }
        let versions: BTreeMap<&str, String> = apps.iter().map(|m| (&*m.name, self.version_of(&m.name))).collect();
        // Looking through all menus takes a moment: only when something about them is different.
        let marks = [self.keys.mark(), self.triggers.mark(), self.menus.mark(), versions.values().fold(DefaultHasher::new(), |mut h, v| { v.hash(&mut h); h }).finish()];
        let (round, known) = { let s = self.whiles(); (s.rounds, s.asked.0 == marks) };
        let asked = (!known).then(|| apps.iter().filter(|m| self.is_asked_for(m)).map(|m| m.name.clone()).collect());
        // What was said about things: while nobody has the index open, other devices can have written something.
        let index = self.index.if_open();
        let logs = (round % 30 == 0).then(|| self.logs());
        let heard = self.whiles.things.swap(false, Relaxed);
        let like: Option<BTreeMap<&str, u64>> = match &index {
            Some(u) if heard => {
                let wants: Vec<(&str, Vec<String>)> = {
                    let s = self.whiles();
                    let b = s.book.as_ref().unwrap();
                    apps.iter().filter_map(|m| Some((&*m.name, b.apps.get(&m.name)?.left.things.clone()))).filter(|x| !x.1.is_empty()).collect()
                };
                Some(wants.into_iter().map(|(app, kinds)| (app, like(u, &kinds))).collect())
            }
            _ => None,
        };

        let stays = *hold(&self.whiles.stays);
        let (mut start, mut end) = (vec![], vec![]);
        let mut s = self.whiles();
        let s = &mut *s;
        if let Some(l) = asked {
            s.asked = (marks, l);
        }
        let b = s.book.as_mut().unwrap();
        let elsewhere = logs.is_some_and(|l| l != b.logs) && (round == 0 || index.is_none());
        for m in &apps {
            let (app, runs) = (&m.name, runs.contains_key(&m.name));
            let id = (app.clone(), versions[&**app].clone());
            let mut k = b.apps.get_mut(app);
            // What a setting means is only known to the app, also whether it wants to run from now on.
            let news = settings.contains(app) || k.as_ref().is_some_and(|k| k.left.tracks.iter().any(|t| tracks.contains(t) || tracks.contains("")));
            if let Some(at) = k.as_ref().and_then(|k| k.left.at).filter(|at| *at <= now) {
                k.as_mut().unwrap().left.at = None;
                s.changed = true;
                start.push((app.clone(), Some(at)));
            } else if !runs {
                let left = k.as_ref().map(|k| &k.left);
                // One that is new says what it wants; one that was in the middle of something goes on with it.
                let begins = (k.as_ref().is_none_or(|k| k.version != id.1) || left.is_some_and(|l| l.busy)) && s.begun.insert(id);
                let things = left.is_some_and(|l| !l.things.is_empty()) && elsewhere || like.as_ref().and_then(|l| l.get(&**app)).is_some_and(|n| s.things.get(app).is_some_and(|had| had != n));
                if begins || news || things || s.asked.1.contains(app) {
                    start.push((app.clone(), None));
                }
            } else {
                s.begun.insert(id);
                // It hears of this by itself, and isn't ended before it has.
                if news || heard && k.is_some_and(|k| !k.left.things.is_empty()) {
                    s.idle.remove(app);
                }
            }
        }
        for (app, n) in like.into_iter().flatten() {
            s.things.insert(app.into(), n);
        }
        if let Some(l) = logs && l != b.logs {
            b.logs = l;
            s.changed = true;
        }
        for (app, _) in &start {
            s.waits.insert(app.clone());
            if !runs.contains_key(app) {
                s.brief.insert(app.clone());
            }
        }

        s.idle.retain(|a, _| runs.contains_key(a));
        for (app, at_work) in &runs {
            let Some(m) = apps.iter().find(|m| m.name == *app) else { continue };
            if open.contains(app) {
                s.brief.remove(app);
            }
            if m.awake || open.contains(app) || wanted.contains(app) || s.asked.1.contains(app) || b.apps.get(app).is_some_and(|k| k.left.busy) {
                s.idle.remove(app);
                continue;
            }
            let Some(since) = s.idle.get(app).map(Instant::elapsed) else {
                s.idle.insert(app.clone(), Instant::now());
                continue;
            };
            let long = if s.waits.contains(app) { STAYS } else { stays.unwrap_or(if s.brief.contains(app) { SOON } else { STAYS }) };
            if since >= long && !at_work && !start.iter().any(|x| x.0 == *app) {
                end.push((app.clone(), long));
                s.idle.remove(app);
                s.brief.remove(app);
                s.waits.remove(app);
            }
        }
        let helpers = apps.iter().filter_map(|m| Some((m.name.clone(), b.apps.get(&m.name)?.left.helper.clone()))).filter(|x| !x.1.is_empty()).collect();
        self.look_after_helpers(helpers);
        s.rounds += 1;
        let write = s.changed && s.rounds % 3 == 0;
        if !start.is_empty() || !end.is_empty() {
            self.window(move |s| {
                for (app, at) in start {
                    match at {
                        Some(at) => s.apps.say(&app, ToApp::Event { name: "due".into(), with: json!({"at": at}) }),
                        None => drop(s.apps.run(&app)),
                    }
                }
                for (app, long) in end {
                    s.end_unused(&app, long);
                }
            });
        }
        if write {
            self.write_book(s);
        }
    }

    fn write_book(&self, s: &mut State) {
        s.changed = false;
        let t = serde_json::to_string_pretty(&s.book).unwrap_or_default();
        if let Err(e) = umodo_formats::disk::write(&self.book(), &t) {
            eprintln!("{e}");
        }
    }

    /// Umodo ends: what was said about things until now has been seen.
    pub(crate) fn leave_apps(&self) {
        let logs = self.logs();
        let mut s = self.whiles();
        let b = s.book.as_mut().unwrap();
        let other = std::mem::replace(&mut b.logs, logs) != logs;
        if (s.changed || other) && !s.book.as_ref().unwrap().apps.is_empty() {
            self.write_book(&mut s);
        }
    }
}
