//! A search that stays open: it tells when something is different, and works out what it is then only when it is asked.

use crate::ask::Ask;
use crate::bundle::Asked;
use crate::find::Say;
use crate::results::{Numbers, Page, Results, Row, index_sort, plan};
use crate::see::See;
use crate::{Core, lock};
use seekore::disk::Disk;
use seekore::found::Found;
use seekore::seeker::{self, Seeker};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use umodo_formats::arrange::What;
use umodo_formats::query::{Search, parse};
use umodo_formats::time::{DAY, Now};

pub(crate) type Tell = Box<dyn Fn(&Live) + Send + Sync>;

/// From which state of the files, the items and the disks something was made.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    files: u64,
    items: u64,
    disks: Vec<u64>,
}

pub struct Live {
    pub ask: Ask,
    search: Search,
    say: Say,
    core: Weak<Core>,
    seeker: Weak<Seeker>,
    /// Whether it is a search for infos, and what the disks are searched for then.
    files: Mutex<(Option<Asked>, Arc<seeker::Live>)>,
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
        let say = Say(core.state.clone());
        let search = parse(&ask.find);
        let asked = say.state().infos_asked(&search.query);
        let timely = {
            let (s, now) = (say.state(), Now::here());
            let w = s.want(&search.query, &now);
            let later = s.want(&search.query, &Now { at: now.at + 400 * DAY, ..now });
            let formulas = ask.sort.iter().chain(&ask.group).any(|b| matches!(&b.what, What::Formula(f) if f.is_timely()));
            formulas || w.asks_time() || format!("{w:?}") != format!("{later:?}")
        };
        Arc::new_cyclic(|me: &Weak<Live>| Live {
            files: Mutex::new((asked.clone(), open(seeker, &say, &ask, &search, asked, me.clone()))),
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
            say,
            tell,
        })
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
        // `@rating` finds infos until there are things of that kind.
        let asked = self.say.state().infos_asked(&self.search.query);
        if lock(&self.files).0 != asked {
            let Some(s) = self.seeker.upgrade() else { return };
            let new = open(&s, &self.say, &self.ask, &self.search, asked.clone(), self.me.clone());
            *lock(&self.files) = (asked, new);
            *lock(&self.made) = None;
        }
        self.changed();
    }

    /// Tells what had to wait. Returns how long the next one has to.
    pub(crate) fn time_goes_on(&self) -> Option<Duration> {
        if self.timely && lock(&self.looked).elapsed() > Duration::from_secs(60) {
            *lock(&self.looked) = Instant::now();
            *lock(&self.made) = None;
            let files = lock(&self.files).1.clone();
            files.again();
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

    /// These rows, and what else belongs to them. A list that takes long to make is the last one for a moment, and it is
    /// told when there is a new one.
    pub fn page(&self, rows: Range<usize>) -> Page {
        self.with(|r, disks, found| r.page(&self.say.state(), disks, Some(found), rows.clone())).unwrap_or_default()
    }

    /// The numbers that an info has in all rows, to be added up or compared: see [`Results::numbers`].
    pub fn numbers(&self, what: &What, sum: bool) -> Numbers {
        self.with(|r, disks, found| r.numbers(&self.say.state(), disks, found, what, sum)).unwrap_or_default()
    }

    /// Asks the list as it is now, after making it if it has to be. It answers None if a disk was tidied since it was made.
    fn with<T>(&self, ask: impl Fn(&Results, &[&Disk], &Found) -> Option<T>) -> Option<T> {
        for _ in 0..4 {
            let files = lock(&self.files).1.clone();
            let said = files.with(|found, version, disks| {
                let mark = Mark { files: version, items: self.say.state().version, disks: disks.iter().map(|d| d.stamp).collect() };
                let mut made = lock(&self.made);
                let early = *lock(&self.pause) > Instant::now();
                let fits = made.as_ref().is_some_and(|m| m.0 == mark || early && m.0.disks == mark.disks);
                if !fits {
                    let start = Instant::now();
                    let r = Results::make(&self.ask, &self.search, &self.say, disks, found, &Now::here());
                    let took = start.elapsed();
                    // Something changes on a disk all the time, and all processors work on a long list: making it again takes no
                    // more than a thirtieth of the time.
                    let pause = if took > Duration::from_millis(10) { (took * 30).min(Duration::from_secs(10)) } else { Duration::ZERO };
                    *lock(&self.pause) = Instant::now() + pause;
                    *made = Some((mark, r));
                } else if made.as_ref().is_some_and(|m| m.0 != mark) {
                    self.late.store(true, Relaxed);
                }
                ask(&made.as_ref().unwrap().1, disks, found)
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
        // It may have to be made first.
        self.page(0..0);
        let files = lock(&self.files).1.clone();
        files.with(|found, _, disks| {
            let state = self.say.state();
            let at = crate::bind::disk_of(disks, what).and_then(|d| Some((disks.iter().position(|x| x.stamp == d.stamp)?, d.at_path(what)?)));
            let r = match at {
                Some((disk, entry)) => crate::see::Ref::file(seekore::found::Hit { disk, entry }),
                None => {
                    let n = state.items.by_id.get(&crate::items::read_id(what)?).map(|n| state.items.real(*n))?;
                    See { state: &state, disks, now: &Now::here(), bundles: &[] }.of(n)
                }
            };
            lock(&self.made).as_ref()?.1.place(disks, found, r)
        })?
    }

    pub fn total(&self) -> usize {
        self.page(0..0).total
    }

    pub fn rows(&self, rows: Range<usize>) -> Vec<Row> {
        self.page(rows).rows
    }
}

fn open(seeker: &Arc<Seeker>, say: &Say, ask: &Ask, search: &Search, asked: Option<Asked>, me: Weak<Live>) -> Arc<seeker::Live> {
    let s = search.clone();
    let make = move |now: &Now| plan(&s, asked.as_ref(), now);
    seeker.live(make, index_sort(ask), Arc::new(say.clone()), move |_| {
        if let Some(l) = me.upgrade() {
            l.changed();
        }
    })
}
