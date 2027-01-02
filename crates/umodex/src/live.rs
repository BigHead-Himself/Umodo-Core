//! A search that stays open: it tells when something is different, and works out what it is then only when it is asked.

use crate::ask::Ask;
use crate::brought::{Lacks, Table, Wanted, in_wording};
use crate::bundle::Asked;
use crate::find::Say;
use crate::results::{Numbers, Page, Results, Row, index_sort, no_plan, plan};
use crate::bind::State;
use crate::see::{Ref, See};
use crate::{Core, lock};
use seekore::disk::Disk;
use seekore::found::Found;
use seekore::seeker::{self, Seeker};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use umodo_formats::arrange::What;
use umodo_formats::query::{Search, parse};
use umodo_formats::time::{DAY, Now};

pub(crate) type Tell = Box<dyn Fn(&Live) + Send + Sync>;

/// From which state of the files, the items and the disks something was made.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    /// What was searched, by its number.
    over: u64,
    files: u64,
    items: u64,
    disks: Vec<u64>,
}

/// What is searched: all items, or a table of its own, and the files that go with that.
#[derive(Clone)]
pub(crate) struct Over {
    /// Another one for each that is made.
    nr: u64,
    say: Say,
    /// What apps bring for it.
    pub(crate) needs: Vec<Wanted>,
    /// It is there as long as somebody holds it.
    table: Option<Arc<Table>>,
    /// Whether it is a search for infos, and what the disks are searched for then.
    asked: Option<Asked>,
    search: Arc<Search>,
    files: Arc<seeker::Live>,
}

pub struct Live {
    pub ask: Ask,
    search: Search,
    core: Weak<Core>,
    seeker: Weak<Seeker>,
    over: Mutex<Over>,
    made: Mutex<Option<(Mark, Results)>>,
    /// It isn't told of changes before this: what takes long isn't done all the time.
    pause: Mutex<Instant>,
    /// There was a change meanwhile.
    late: AtomicBool,
    /// It means something else as time goes on; when that was looked at.
    timely: bool,
    looked: Mutex<Instant>,
    me: Weak<Live>,
    tell: Tell,
}

impl Live {
    pub(crate) fn start(core: &Arc<Core>, seeker: &Arc<Seeker>, ask: Ask, tell: Tell) -> Arc<Live> {
        let search = parse(&ask.find);
        let timely = {
            let (s, now) = (core.read(), Now::here());
            let later = Now { at: now.at + 400 * DAY, ..now.clone() };
            let w = s.want(&search.query, &now);
            let formulas = ask.sort.iter().chain(&ask.group).any(|b| matches!(&b.what, What::Formula(f) if f.is_timely()));
            formulas || w.asks_time() || format!("{w:?}") != format!("{:?}", s.want(&search.query, &later)) || s.needs(&search.query, &now) != s.needs(&search.query, &later)
        };
        Arc::new_cyclic(|me: &Weak<Live>| Live {
            over: Mutex::new(open(core, seeker, &ask, &search, me.clone())),
            made: Default::default(),
            pause: Mutex::new(Instant::now()),
            late: Default::default(),
            timely,
            looked: Mutex::new(Instant::now()),
            core: Arc::downgrade(core),
            seeker: Arc::downgrade(seeker),
            me: me.clone(),
            ask,
            search,
            tell,
        })
    }

    pub(crate) fn over(&self) -> Over {
        lock(&self.over).clone()
    }

    /// Something is different, or may be. Tells it now, or as soon as it isn't too early.
    pub(crate) fn changed(&self) {
        if *lock(&self.pause) > Instant::now() {
            self.late.store(true, Relaxed);
            if let Some(c) = self.core.upgrade() {
                c.wake();
            }
        } else {
            self.late.store(false, Relaxed);
            (self.tell)(self);
        }
    }

    /// Something was said about items, or a file of one of them came or went.
    pub(crate) fn items_changed(&self) {
        self.look_again();
        self.changed();
    }

    /// The same words can mean something else by now: `@rating` finds infos until there are things of that kind, and an app that
    /// has things of a kind may have come.
    fn look_again(&self) {
        let (Some(core), Some(seeker)) = (self.core.upgrade(), self.seeker.upgrade()) else { return };
        let was = self.over();
        // (A table that is asked for is there as long as it is held here.)
        let (needs, table) = core.sought(&self.search.query, &Now::here());
        let same = needs == was.needs && table.is_some() == was.table.is_some();
        if same && was.say.state().infos_asked(&self.search.query) == was.asked {
            return;
        }
        let new = open(&core, &seeker, &self.ask, &self.search, self.me.clone());
        *lock(&self.over) = new;
        *lock(&self.made) = None;
    }

    /// Tells what had to wait. Returns how long the next one has to.
    pub(crate) fn time_goes_on(&self) -> Option<Duration> {
        if self.timely && lock(&self.looked).elapsed() > Duration::from_secs(60) {
            *lock(&self.looked) = Instant::now();
            self.look_again();
            *lock(&self.made) = None;
            self.over().files.again();
            self.changed();
        }
        if !self.late.load(Relaxed) {
            return None;
        }
        let wait = lock(&self.pause).saturating_duration_since(Instant::now());
        if wait.is_zero() {
            self.changed();
            return None;
        }
        Some(wait)
    }

    /// Why there may be more than it shows. None: this is all.
    pub fn lacks(&self) -> Option<Lacks> {
        let o = self.over();
        let l = o.say.state().lacks(&o.needs);
        let unknown = || {
            let l = self.core.upgrade()?.read().unknown_kinds(&self.search.query);
            (!l.is_empty()).then_some(Lacks::Unknown(l))
        };
        l.or_else(unknown)
    }

    /// These rows, and what else belongs to them. A list that takes long to make is the last one for a moment, and it is
    /// told when there is a new one.
    pub fn page(&self, rows: Range<usize>) -> Page {
        self.with(|r, say, disks, found| r.page(&say.state(), disks, Some(found), rows.clone())).unwrap_or_default()
    }

    /// The numbers that an info has in all rows, to be added up or compared: see [`Results::numbers`].
    pub fn numbers(&self, what: &What, sum: bool) -> Numbers {
        self.with(|r, say, disks, found| r.numbers(&say.state(), disks, found, what, sum)).unwrap_or_default()
    }

    /// Asks the list as it is now, after making it if it has to be. It answers None if a disk was tidied since it was made.
    fn with<T>(&self, ask: impl Fn(&Results, &Say, &[&Disk], &Found) -> Option<T>) -> Option<T> {
        for _ in 0..4 {
            let o = self.over();
            let said = o.files.with(|found, version, disks| {
                let mark = Mark { over: o.nr, files: version, items: o.say.state().version, disks: disks.iter().map(|d| d.stamp).collect() };
                let mut made = lock(&self.made);
                let early = *lock(&self.pause) > Instant::now();
                let fits = made.as_ref().is_some_and(|m| m.0 == mark || early && m.0.over == mark.over && m.0.disks == mark.disks);
                if !fits {
                    let start = Instant::now();
                    let r = Results::make(&self.ask, &o.search, &o.say, disks, found, &Now::here());
                    let took = start.elapsed();
                    // Something changes on a disk all the time, and all processors work on a long list: making it again takes no
                    // more than a thirtieth of the time.
                    let pause = if took > Duration::from_millis(10) { (took * 30).min(Duration::from_secs(10)) } else { Duration::ZERO };
                    *lock(&self.pause) = Instant::now() + pause;
                    *made = Some((mark, r));
                } else if made.as_ref().is_some_and(|m| m.0 != mark) {
                    self.late.store(true, Relaxed);
                }
                ask(&made.as_ref().unwrap().1, &o.say, disks, found)
            });
            if let Some(Some(x)) = said {
                return Some(x);
            }
            *lock(&self.made) = None;
        }
        None
    }

    /// In which row a file (by its path) or another item (by its ID) is.
    pub fn place(&self, what: &str) -> Option<usize> {
        self.place_at(|state, disks| {
            let at = crate::bind::disk_of(disks, what).and_then(|d| Some((disks.iter().position(|x| x.stamp == d.stamp)?, d.at_path(what)?)));
            match at {
                Some((disk, entry)) => Some(Ref::file(seekore::found::Hit { disk, entry })),
                None => {
                    let n = state.items.by_id.get(&crate::items::read_id(what)?).map(|n| state.items.real(*n))?;
                    Some(See { state, disks, now: &Now::here(), bundles: &[] }.of(n))
                }
            }
        })
    }

    pub(crate) fn place_at(&self, one: impl Fn(&State, &[&Disk]) -> Option<Ref>) -> Option<usize> {
        self.with(|r, say, disks, found| Some(one(&say.state(), disks).and_then(|x| r.place(disks, found, x))))?
    }

    pub fn total(&self) -> usize {
        self.page(0..0).total
    }

    pub fn rows(&self, rows: Range<usize>) -> Vec<Row> {
        self.page(rows).rows
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // Apps needn't bring any more what was only looked for here.
        if !lock(&self.over).needs.is_empty()
            && let Some(c) = self.core.upgrade()
        {
            c.wake();
        }
    }
}

fn open(core: &Arc<Core>, seeker: &Arc<Seeker>, ask: &Ask, search: &Search, me: Weak<Live>) -> Over {
    static NR: AtomicU64 = AtomicU64::new(0);
    let (needs, table) = core.sought(&search.query, &Now::here());
    let say = table.as_ref().map_or_else(|| Say(core.state.clone()), |t| t.say.clone());
    let asked = say.state().infos_asked(&search.query);
    let search = Arc::new(worded(search, &needs));
    let (s, a, own) = (search.clone(), asked.clone(), table.is_some());
    let make = move |now: &Now| if own { no_plan() } else { plan(&s, a.as_ref(), now) };
    let files = seeker.live(make, index_sort(ask), Arc::new(say.clone()), move |_| {
        if let Some(l) = me.upgrade() {
            l.changed();
        }
    });
    Over { nr: NR.fetch_add(1, Relaxed), say, needs, table, asked, search, files }
}

/// A search as it is tried on things, if it is for things that apps bring.
pub(crate) fn worded(s: &Search, needs: &[Wanted]) -> Search {
    Search { query: if needs.is_empty() { s.query.clone() } else { in_wording(&s.query) }, ..s.clone() }
}
