//! A search that stays open: it tells when something is different, and works out what it is then only when it is asked.
//!
//! Or a thread of its own does that, for whoever shows lists and can't wait: what was found last stays there until he is told that there
//! is something new.

use crate::ask::Ask;
use crate::bind::State;
use crate::brought::{Lacks, Table, Wanted, in_wording};
use crate::bundle::Asked;
use crate::find::Say;
use crate::results::{Group, Numbers, Page, Results, Row, index_sort, no_plan, plan};
use crate::see::{Ref, See};
use crate::{A_LONG_WHILE, Core, lock};
use seekore::disk::Disk;
use seekore::found::Found;
use seekore::hurry::{hurry, quietly};
use seekore::seeker::{self, Seeker};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, Weak};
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
    /// How often something else was different: the time, for example.
    turn: u64,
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

/// A list, and what it was made from. It stays as it is.
struct Made {
    mark: Mark,
    over: Over,
    found: Arc<Found>,
    list: Results,
}

/// What its own thread does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Own {
    /// There is none.
    Never,
    Rests,
    Works,
    /// Something is different since it has begun.
    Again,
}

struct Shown {
    made: Option<Arc<Made>>,
    own: Own,
}

/// So many rows are in their order as soon as a list is there.
const FIRST: usize = 1000;

pub struct Live {
    pub ask: Ask,
    search: Search,
    core: Weak<Core>,
    seeker: Weak<Seeker>,
    /// None: nobody has begun with it.
    over: Mutex<Option<Over>>,
    shown: Mutex<Shown>,
    /// There is another list, or its thread is done.
    news: Condvar,
    /// Only one makes a list at a time.
    making: Mutex<()>,
    /// It isn't told of changes before this: what takes long isn't done all the time.
    pause: Mutex<Instant>,
    /// There was a change meanwhile.
    late: AtomicBool,
    turn: AtomicU64,
    /// The same words may mean something else by now.
    look: AtomicBool,
    /// It means something else as time goes on; when that was looked at.
    timely: AtomicBool,
    looked: Mutex<Instant>,
    /// Nobody looks at it for now, and whether something was different since.
    away: AtomicBool,
    missed: AtomicBool,
    /// Nobody waits for it any more.
    given_up: AtomicBool,
    me: Weak<Live>,
    tell: Tell,
}

impl Live {
    /// Nothing is searched before somebody begins. `own`: its own thread does that.
    pub(crate) fn new(core: &Arc<Core>, seeker: &Arc<Seeker>, ask: Ask, own: bool, tell: Tell) -> Arc<Live> {
        Arc::new_cyclic(|me: &Weak<Live>| Live {
            over: Default::default(),
            shown: Mutex::new(Shown { made: None, own: if own { Own::Rests } else { Own::Never } }),
            news: Default::default(),
            making: Default::default(),
            pause: Mutex::new(Instant::now()),
            late: Default::default(),
            turn: Default::default(),
            look: Default::default(),
            timely: Default::default(),
            looked: Mutex::new(Instant::now()),
            away: Default::default(),
            missed: Default::default(),
            given_up: Default::default(),
            core: Arc::downgrade(core),
            seeker: Arc::downgrade(seeker),
            me: me.clone(),
            search: parse(&ask.find),
            ask,
            tell,
        })
    }

    /// Finds out what it means, and searches.
    pub(crate) fn begin(&self) {
        let (Some(core), Some(seeker)) = (self.core.upgrade(), self.seeker.upgrade()) else { return };
        let (q, now) = (&self.search.query, Now::here());
        let later = Now { at: now.at + 400 * DAY, ..now.clone() };
        let timely = {
            let s = core.read();
            let w = s.want(q, &now);
            let formulas = self.ask.sort.iter().chain(&self.ask.group).any(|b| matches!(&b.what, What::Formula(f) if f.is_timely()));
            formulas || w.asks_time() || format!("{w:?}") != format!("{:?}", s.want(q, &later)) || s.needs(q, &now) != s.needs(q, &later)
        };
        self.timely.store(timely, Relaxed);
        self.open(&core, &seeker);
    }

    fn open(&self, core: &Arc<Core>, seeker: &Arc<Seeker>) {
        let o = open(core, seeker, &self.ask, &self.search, self.me.clone());
        let files = o.files.clone();
        *lock(&self.over) = Some(o);
        if self.given_up.load(Relaxed) {
            files.give_up();
        }
        files.begin();
    }

    /// None: nobody has begun with it.
    pub(crate) fn over(&self) -> Option<Over> {
        lock(&self.over).clone()
    }

    /// Something is different, or may be. Tells it now, or as soon as it isn't too early.
    pub(crate) fn changed(&self) {
        if self.away.load(Relaxed) {
            return self.missed.store(true, Relaxed);
        }
        if *lock(&self.pause) > Instant::now() {
            return self.is_late();
        }
        self.late.store(false, Relaxed);
        if !self.work_on() {
            (self.tell)(self);
        }
    }

    fn is_late(&self) {
        self.late.store(true, Relaxed);
        if let Some(c) = self.core.upgrade() {
            c.wake();
        }
    }

    /// Something was said about items, or a file of one of them came or went.
    pub(crate) fn items_changed(&self) {
        if !self.has_own() {
            self.look_again();
            return self.changed();
        }
        self.look.store(true, Relaxed);
        self.changed();
        // What stands in the rows is as it is now, whatever the list is.
        if !self.away.load(Relaxed) {
            (self.tell)(self);
        }
    }

    /// The same words can mean something else by now: `@rating` finds infos until there are things of that kind, and an app that
    /// has things of a kind may have come.
    fn look_again(&self) {
        let (Some(core), Some(seeker), Some(was)) = (self.core.upgrade(), self.seeker.upgrade(), self.over()) else { return };
        // (A table that is asked for is there as long as it is held here.)
        let (needs, table) = core.sought(&self.search.query, &Now::here());
        let same = needs == was.needs && table.is_some() == was.table.is_some();
        if same && was.say.state().infos_asked(&self.search.query) == was.asked {
            return;
        }
        self.open(&core, &seeker);
    }

    /// Tells what had to wait. Returns how long the next one has to.
    pub(crate) fn time_goes_on(&self) -> Option<Duration> {
        if self.timely.load(Relaxed) && lock(&self.looked).elapsed() > Duration::from_secs(60) {
            *lock(&self.looked) = Instant::now();
            if self.has_own() {
                self.look.store(true, Relaxed)
            } else {
                self.look_again()
            }
            self.turn.fetch_add(1, Relaxed);
            if let Some(o) = self.over() {
                o.files.again();
            }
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
        let o = self.over()?;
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
        self.with(|m, disks| m.page(disks, rows.clone())).unwrap_or_default()
    }

    /// The numbers that an info has in all rows, to be added up or compared: see [`Results::numbers`].
    pub fn numbers(&self, what: &What, sum: bool) -> Numbers {
        self.with(|m, disks| m.numbers(disks, what, sum)).unwrap_or_default()
    }

    /// Asks the list as it is now, after making it if it has to be. It answers None if a disk was tidied since it was made.
    fn with<T>(&self, ask: impl Fn(&Made, &[&Disk]) -> Option<T>) -> Option<T> {
        for _ in 0..4 {
            let o = self.over()?;
            let said = o.files.with(|found, version, disks| {
                let mark = Mark {
                    over: o.nr,
                    turn: self.turn.load(Relaxed),
                    files: version,
                    items: o.say.state().version,
                    disks: disks.iter().map(|d| d.stamp).collect(),
                };
                let one = lock(&self.making);
                let was = lock(&self.shown).made.clone();
                let early = *lock(&self.pause) > Instant::now();
                let fits = |m: &Mark| *m == mark || early && (m.over, m.turn) == (mark.over, mark.turn) && m.disks == mark.disks;
                let made = match was.filter(|m| fits(&m.mark)) {
                    Some(m) => {
                        if m.mark != mark {
                            self.late.store(true, Relaxed);
                        }
                        m
                    }
                    None => {
                        let start = Instant::now();
                        let list = Results::make(&self.ask, &o.search, &o.say, disks, found, &Now::here());
                        let took = start.elapsed();
                        // Something changes on a disk all the time, and all processors work on a long list: making it again takes no
                        // more than a thirtieth of the time.
                        let pause = if took > Duration::from_millis(10) { (took * 30).min(Duration::from_secs(10)) } else { Duration::ZERO };
                        *lock(&self.pause) = Instant::now() + pause;
                        let m = Arc::new(Made { mark, over: o.clone(), found: found.clone(), list });
                        if self.has_own() {
                            m.list.begin(disks, found, FIRST);
                        }
                        lock(&self.shown).made = Some(m.clone());
                        self.news.notify_all();
                        m
                    }
                };
                drop(one);
                ask(&made, disks)
            });
            if let Some(Some(x)) = said {
                return Some(x);
            }
            if self.given_up.load(Relaxed) {
                break;
            }
            self.turn.fetch_add(1, Relaxed);
        }
        None
    }

    /// In which row a file (by its path) or another item (by its ID) is.
    pub fn place(&self, what: &str) -> Option<usize> {
        self.place_at(|state, disks| ref_of(what, state, disks))
    }

    pub(crate) fn place_at(&self, one: impl Fn(&State, &[&Disk]) -> Option<Ref>) -> Option<usize> {
        self.with(|m, disks| Some(m.place(disks, &one)))?
    }

    pub fn total(&self) -> usize {
        self.page(0..0).total
    }

    pub fn rows(&self, rows: Range<usize>) -> Vec<Row> {
        self.page(rows).rows
    }
}

/// With a thread of its own.
impl Live {
    fn has_own(&self) -> bool {
        lock(&self.shown).own != Own::Never
    }

    /// Lets its own thread make the list. Returns whether there is one.
    pub(crate) fn work_on(&self) -> bool {
        let Some(me) = self.me.upgrade() else { return true };
        {
            let mut s = lock(&self.shown);
            match s.own {
                Own::Never => return false,
                Own::Rests => s.own = Own::Works,
                Own::Works | Own::Again => {
                    s.own = Own::Again;
                    return true;
                }
            }
        }
        // (There is only one at a time, and only while there is something to do.)
        let t = std::thread::Builder::new().name("umodex-list".into()).spawn(move || me.work());
        if t.is_err() {
            lock(&self.shown).own = Own::Rests;
            self.is_late();
        }
        true
    }

    fn work(&self) {
        loop {
            // For the first one somebody waits. Later he has the last one until there is another.
            let first = lock(&self.shown).made.is_none();
            let make = || {
                if self.over().is_none() {
                    let (Some(core), Some(seeker)) = (self.core.upgrade(), self.seeker.upgrade()) else { return };
                    core.wake_up(&seeker, A_LONG_WHILE);
                    self.begin();
                    core.see_wanted(&seeker, crate::brought::A_BREAK);
                } else if self.look.swap(false, Relaxed) {
                    self.look_again();
                    if let (Some(core), Some(seeker)) = (self.core.upgrade(), self.seeker.upgrade()) {
                        core.see_wanted(&seeker, crate::brought::A_BREAK);
                    }
                }
                self.with(|_, _| Some(()));
            };
            // (If something goes wrong, the last list stays. It has been written to the error output by then.)
            let went = catch_unwind(AssertUnwindSafe(|| if first { hurry(make) } else { quietly(make) })).is_ok();
            if went && !self.given_up.load(Relaxed) {
                (self.tell)(self);
                // What comes behind the first rows, for whoever goes on to the end.
                let made = lock(&self.shown).made.clone();
                if let (Some(m), Some(s)) = (made, self.seeker.upgrade())
                    && !m.list.is_ready(&m.found, 0..usize::MAX)
                {
                    quietly(|| s.with(|disks| m.list.order_all(disks, &m.found)));
                    (self.tell)(self);
                }
            }
            let early = *lock(&self.pause) > Instant::now();
            let mut s = lock(&self.shown);
            let goes_on = went && s.own == Own::Again && !self.given_up.load(Relaxed);
            if goes_on && !early {
                s.own = Own::Works;
                continue;
            }
            s.own = Own::Rests;
            drop(s);
            self.news.notify_all();
            if goes_on {
                self.is_late();
            }
            return;
        }
    }

    /// The list as it was made last. None: there is none yet.
    pub fn seen(&self) -> Option<Seen> {
        let made = lock(&self.shown).made.clone()?;
        Some(Seen { seeker: self.seeker.clone(), made })
    }

    /// Waits until there is a list. False: that takes longer.
    pub fn wait(&self, most: Duration) -> bool {
        let s = lock(&self.shown);
        let over = |s: &mut Shown| s.made.is_none() && matches!(s.own, Own::Works | Own::Again);
        !self.news.wait_timeout_while(s, most, over).unwrap_or_else(|e| e.into_inner()).1.timed_out()
    }

    /// Waits until its own thread has nothing to do. False: that takes longer.
    pub fn settle(&self, most: Duration) -> bool {
        let s = lock(&self.shown);
        !self.news.wait_timeout_while(s, most, |s| matches!(s.own, Own::Works | Own::Again)).unwrap_or_else(|e| e.into_inner()).1.timed_out()
    }

    /// Does somebody look at it? If not, it isn't made anew before somebody does again.
    pub fn look(&self, on: bool) {
        if self.away.swap(!on, Relaxed) && on && self.missed.swap(false, Relaxed) {
            self.changed();
        }
    }

    /// Nobody waits for it any more: a search that is under way ends, and nothing is told.
    pub fn give_up(&self) {
        self.given_up.store(true, Relaxed);
        if let Some(o) = self.over() {
            o.files.give_up();
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // Apps needn't bring any more what was only looked for here.
        if self.over().is_some_and(|o| !o.needs.is_empty())
            && let Some(c) = self.core.upgrade()
        {
            c.wake();
        }
    }
}

/// A file (by its path) or another item (by its ID).
fn ref_of(what: &str, state: &State, disks: &[&Disk]) -> Option<Ref> {
    let at = crate::bind::disk_of(disks, what).and_then(|d| Some((disks.iter().position(|x| x.stamp == d.stamp)?, d.at_path(what)?)));
    match at {
        Some((disk, entry)) => Some(Ref::file(seekore::found::Hit { disk, entry })),
        None => {
            let n = state.items.by_id.get(&crate::items::read_id(what)?).map(|n| state.items.real(*n))?;
            Some(See { state, disks, now: &Now::here(), bundles: &[] }.of(n))
        }
    }
}

impl Made {
    fn page(&self, disks: &[&Disk], rows: Range<usize>) -> Option<Page> {
        self.list.page(&self.over.say.state(), disks, Some(&self.found), rows)
    }

    fn numbers(&self, disks: &[&Disk], what: &What, sum: bool) -> Option<Numbers> {
        self.list.numbers(&self.over.say.state(), disks, &self.found, what, sum)
    }

    fn place(&self, disks: &[&Disk], one: impl Fn(&State, &[&Disk]) -> Option<Ref>) -> Option<usize> {
        let r = one(&self.over.say.state(), disks)?;
        self.list.place(disks, &self.found, r)
    }
}

/// A list as it was at one moment, for whoever shows it. What stands in its rows is as it is now.
#[derive(Clone)]
pub struct Seen {
    seeker: Weak<Seeker>,
    made: Arc<Made>,
}

impl Seen {
    pub fn total(&self) -> usize {
        self.made.list.total()
    }

    pub fn groups(&self) -> Arc<Vec<Group>> {
        self.made.list.groups()
    }

    /// Another number when something else may stand in the rows of the same list, or when more of them are there at once.
    pub fn version(&self) -> u64 {
        self.made.over.say.state().version * 2 + u64::from(self.is_ready(0..usize::MAX))
    }

    /// Is it still the same list?
    pub fn is(&self, o: &Seen) -> bool {
        Arc::ptr_eq(&self.made, &o.made)
    }

    /// Are these rows there at once? All of them are a moment after the first ones, and it is told then.
    pub fn is_ready(&self, rows: Range<usize>) -> bool {
        self.made.list.is_ready(&self.made.found, rows)
    }

    /// None: a disk was tidied since, and there is another list in a moment.
    pub fn rows(&self, rows: Range<usize>) -> Option<Vec<Row>> {
        Some(self.seeker.upgrade()?.with(|disks| self.made.page(disks, rows))?.rows)
    }

    /// See [`Live::numbers`]. This takes a while if there are many.
    pub fn numbers(&self, what: &What, sum: bool) -> Option<Numbers> {
        self.seeker.upgrade()?.with(|disks| self.made.numbers(disks, what, sum))
    }

    /// See [`Live::place`].
    pub fn place(&self, what: &str) -> Option<usize> {
        self.seeker.upgrade()?.with(|disks| self.made.place(disks, |state, disks| ref_of(what, state, disks)))
    }

    /// See [`Live::place_of`].
    pub fn place_of(&self, app: &str, kind: &str, key: &str) -> Option<usize> {
        self.seeker.upgrade()?.with(|disks| self.made.place(disks, |state, disks| crate::brought::ref_of(app, kind, key, state, disks)))
    }
}

/// What the words mean now. Nothing is searched yet.
fn open(core: &Arc<Core>, seeker: &Arc<Seeker>, ask: &Ask, search: &Search, me: Weak<Live>) -> Over {
    static NR: AtomicU64 = AtomicU64::new(0);
    let (needs, table) = core.sought(&search.query, &Now::here());
    let say = table.as_ref().map_or_else(|| Say(core.state.clone()), |t| t.say.clone());
    let asked = say.state().infos_asked(&search.query);
    let search = Arc::new(worded(search, &needs));
    let (s, a, own) = (search.clone(), asked.clone(), table.is_some());
    let make = move |now: &Now| if own { no_plan() } else { plan(&s, a.as_ref(), now) };
    let files = seeker.live_soon(make, index_sort(ask), Arc::new(say.clone()), move |_| {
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
