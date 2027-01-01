//! What each key that goes down or up does. A key that leads hotkeys is held back when it goes down, and does its own job
//! when it is let go without having led anything. If another key goes down first, one that it doesn't lead, it is given
//! back: it goes down after all, before the other key. Everything here is quick and never waits: the keyboard hook calls
//! it.

use crate::code::Code;
use crate::table::{Bound, Table};
use std::sync::Arc;
use umodo_formats::types::run::HotkeyType;

/// A key or a button of the mouse that went down or up. Times are in milliseconds, places in pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub code: Option<Code>,
    /// Where the key is on the keyboard.
    pub place: Option<Code>,
    pub down: bool,
    pub time: f64,
    pub mouse: (f64, f64),
    /// What it types, if it goes to a program: for hotstrings.
    pub types: Option<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The one time that it runs.
    Once,
    /// The second press of "twice".
    Twice,
    /// It lasts: from now on, until `End`.
    Start,
    End,
    /// Another round of "loop".
    Again(u32),
}

#[derive(Clone, Debug)]
pub struct Fire {
    /// Its number in the table that it is from. What lasts can be from one that isn't used any more.
    pub n: usize,
    pub of: Arc<Table>,
    pub phase: Phase,
    /// So many letters that were typed have to go: a hotstring takes their place.
    pub erase: usize,
    /// What was typed to finish a hotstring.
    pub after: Option<char>,
}

impl Fire {
    /// The hotkey that runs.
    pub fn bound(&self) -> &Bound {
        &self.of.all[self.n]
    }
}

/// What becomes of a key.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    /// It goes to the program that has the keyboard.
    pub pass: bool,
    /// To be sent before that: keys that were held back.
    pub send: Vec<(Code, bool)>,
    /// What is sent and what runs belongs before the key itself.
    pub first: bool,
    pub fires: Vec<Fire>,
    /// To be sent after that: keys that led something which has ended, and that are still held by hand.
    pub then: Vec<(Code, bool)>,
}

/// How long a key that leads others may be held and still do its own job when it is let go.
pub const OWN: f64 = 400.0;
/// How long a button of the mouse is held back at most, and how far it may be moved meanwhile: after that it drags.
const DRAG: (f64, f64) = (500.0, 16.0);
const TWICE: f64 = 300.0;
/// How long a key is held at most when it is tapped.
const TAP: f64 = 350.0;
const LOOP: f64 = 60.0;

#[derive(Clone, Debug)]
struct Held {
    code: Code,
    place: Option<Code>,
    since: f64,
    /// Where the mouse was.
    at: (f64, f64),
    /// Held back: no program knows that it is down.
    back: bool,
    /// It has led something, so its own job is not wanted any more.
    led: bool,
    /// Programs were told that it is up, as long as something lasts that it leads: it would change what the keys of that mean.
    lifted: bool,
    /// What it runs while it is held, and at its end.
    runs: Option<usize>,
    releases: Option<usize>,
    /// The hotkeys when it went down.
    of: Arc<Table>,
}

impl Held {
    /// It is held back, and might still do its own job.
    fn waits(&self) -> bool {
        self.back && !self.led && self.runs.is_none()
    }

    fn fire(&self, n: usize, phase: Phase) -> Fire {
        fire(&self.of, n, phase)
    }
}

/// A quick press that isn't decided yet.
#[derive(Clone, Copy, Debug)]
struct Quick {
    n: usize,
    code: Code,
    until: f64,
    at: (f64, f64),
    still: f64,
}

#[derive(Clone, Copy, Debug)]
struct Twice {
    n: usize,
    code: Code,
    until: f64,
}

#[derive(Clone, Copy, Debug)]
struct Loop {
    n: usize,
    code: Code,
    next: f64,
    every: f64,
    times: u32,
    left: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Matcher {
    table: Arc<Table>,
    held: Vec<Held>,
    quick: Option<Quick>,
    twice: Option<Twice>,
    loops: Option<Loop>,
    typed: String,
    /// Another program with hotkeys runs. It gets every key that leads nothing here, also CapsLock and the like.
    pub beside: bool,
    /// A key that is held longer than so many milliseconds wasn't tapped. For a button of the mouse, it is a little less.
    pub tap: Option<f64>,
}

impl Matcher {
    pub fn new(table: Arc<Table>) -> Matcher {
        Matcher { table, ..Default::default() }
    }

    pub fn table(&self) -> &Arc<Table> {
        &self.table
    }

    /// Other hotkeys from now on. Keys that are down stay known, and what they have begun lasts until they are let go.
    pub fn set(&mut self, table: Arc<Table>) {
        self.table = table;
        (self.quick, self.twice, self.loops) = (None, None, None);
        self.held.iter_mut().filter(|h| h.runs.is_none()).for_each(|h| h.releases = None);
    }

    /// Forgets which keys are down: after the screen was locked, or another desktop was shown. Everything that lasts ends.
    #[must_use]
    pub fn reset(&mut self) -> Verdict {
        let fires = self.held.iter().filter_map(|h| Some(h.fire(h.runs?, Phase::End))).collect();
        *self = Matcher { beside: self.beside, tap: self.tap, ..Matcher::new(self.table.clone()) };
        Verdict { fires, ..Default::default() }
    }

    /// Whether nothing is held.
    pub fn is_idle(&self) -> bool {
        self.held.is_empty()
    }

    /// Takes over which of Ctrl, Shift, Alt and Win are down.
    pub fn know(&mut self, other: &Matcher) {
        self.held.retain(|h| !h.code.is_modifier());
        self.held.extend(other.held.iter().filter(|h| h.code.is_modifier()).map(|h| Held { back: false, led: true, lifted: false, runs: None, releases: None, ..h.clone() }));
    }

    pub fn is_down(&self, c: Code) -> bool {
        self.held.iter().any(|h| h.code.is(c, h.place))
    }

    /// Whether a key has begun something that lasts until it is let go.
    fn is_lasting(&self, c: Code) -> bool {
        self.held.iter().any(|h| h.code == c && h.runs.is_some())
    }

    /// When `tick` has something to do.
    pub fn next(&self) -> Option<f64> {
        let drag = self.held.iter().filter(|h| self.drags(h)).map(|h| h.since + DRAG.0);
        [self.quick.map(|q| q.until), self.twice.map(|t| t.until), self.loops.map(|l| l.next)].into_iter().flatten().chain(drag).min_by(f64::total_cmp)
    }

    /// A button of the mouse that is held back only because it leads others.
    fn drags(&self, h: &Held) -> bool {
        h.code.is_mouse() && h.waits() && h.releases.is_none() && self.quick.is_none_or(|q| q.code != h.code)
    }

    /// Buttons that are held for long, or moved, go down after all.
    fn drag(&mut self, v: &mut Verdict, which: impl Fn(&Held) -> bool) {
        for i in 0..self.held.len() {
            if self.drags(&self.held[i]) && which(&self.held[i]) {
                v.send.push((self.held[i].code, true));
                self.held[i].back = false;
            }
        }
    }

    /// Time went by.
    pub fn tick(&mut self, now: f64) -> Verdict {
        let mut v = Verdict::default();
        self.drag(&mut v, |h| now >= h.since + DRAG.0);
        if self.quick.is_some_and(|q| now >= q.until) {
            self.give_up(&mut v);
        }
        if let Some(t) = self.twice.filter(|t| now >= t.until) {
            self.twice = None;
            v.fires.push(fire(&self.table, t.n, Phase::Once));
        }
        if let Some(l) = self.loops.as_mut().filter(|l| now >= l.next) {
            l.times += 1;
            l.next = (l.next + l.every).max(now);
            v.fires.push(fire(&self.table, l.n, Phase::Again(l.times)));
            if let Some(left) = &mut l.left {
                *left -= 1;
                if *left == 0 {
                    self.loops = None;
                }
            }
        }
        v
    }

    /// The mouse moved. A quick press that goes too far is none: the button goes down after all.
    pub fn moved(&mut self, x: f64, y: f64) -> Verdict {
        let mut v = Verdict { pass: true, ..Default::default() };
        if self.quick.is_some_and(|q| (q.at.0 - x).hypot(q.at.1 - y) > q.still) {
            self.give_up(&mut v);
        }
        self.drag(&mut v, |h| (h.at.0 - x).hypot(h.at.1 - y) > DRAG.1);
        v
    }

    /// A key went down that nothing here is waiting for. Those that were held back do their own job first.
    fn give_back(&mut self, code: Code, v: &mut Verdict) {
        let beside = self.beside;
        for h in self.held.iter_mut().filter(|h| h.code != code && h.waits()) {
            match h.releases {
                // Two keys that are typed quickly after each other: the first one is still down.
                Some(n) => {
                    if !h.code.is_mouse() && !code.is_mouse() && h.of.all[n].kind != HotkeyType::Release {
                        v.fires.push(h.fire(n, Phase::Once));
                        v.first = true;
                        h.led = true;
                    }
                }
                None => {
                    // CapsLock and the like are only pressed for nothing: they would switch something.
                    if beside || !matches!(h.code.0, 0x14 | 0x90 | 0x91) {
                        v.send.push((h.code, true));
                        v.first = true;
                        h.back = false;
                    } else {
                        h.led = true;
                    }
                }
            }
        }
    }

    fn give_up(&mut self, v: &mut Verdict) {
        let Some(q) = self.quick.take() else { return };
        v.send.push((q.code, true));
        v.first = true;
        if let Some(h) = self.held.iter_mut().find(|h| h.code == q.code) {
            h.back = false;
        }
    }

    /// The hotkeys that fit the keys that are down with this one, the one that goes first first.
    fn fitting(&self, i: &Input, typed: bool, holds: &mut dyn FnMut(&Bound) -> bool) -> Vec<usize> {
        let Some(code) = i.code else { return vec![] };
        let held = |c: &Code| self.held.iter().any(|h| h.code != code && h.code.is(*c, h.place));
        // No other Ctrl, Shift, Alt or Win may be down.
        let exact = |b: &Bound| self.held.iter().filter(|h| h.code.is_modifier() && h.code != code).all(|h| b.held.iter().any(|c| h.code.is(*c, h.place)));
        let mut l: Vec<usize> = (0..self.table.all.len())
            .filter(|n| {
                let b = &self.table.all[*n];
                !b.off && b.key.is_some_and(|k| code.is(k, i.place)) && b.held.iter().all(held) && exact(b) && !(typed && b.key.is_none())
            })
            .collect();
        l.retain(|n| holds(&self.table.all[*n]));
        l.sort_by_key(|n| {
            let b = &self.table.all[*n];
            std::cmp::Reverse((b.held.len(), b.weight, b.user))
        });
        l
    }

    /// Whether a key leads hotkeys that hold now, together with what is down already.
    fn leads(&self, i: &Input, holds: &mut dyn FnMut(&Bound) -> bool) -> bool {
        let Some(code) = i.code else { return false };
        // With Shift down, Tab goes back at once if the hotkeys that it leads aren't with Shift. CapsLock would switch something.
        let toggles = matches!(code.0, 0x14 | 0x90 | 0x91);
        let exact = |b: &Bound| toggles || self.held.iter().filter(|h| h.code.is_modifier()).all(|h| b.held.iter().any(|c| h.code.is(*c, h.place)));
        // Ctrl and the like do nothing by themselves, so programs may know of them.
        !code.is_modifier() && !code.is_wheel() && self.table.all.iter().any(|b| !b.off && b.held.iter().any(|h| code.is(*h, i.place)) && exact(b) && holds(b))
    }

    /// A key went down or up. `holds` says whether the contexts of a hotkey hold.
    pub fn feed(&mut self, i: Input, mut holds: impl FnMut(&Bound) -> bool) -> Verdict {
        let Some(code) = i.code else { return Verdict { pass: true, ..Default::default() } };
        let mut v = if self.next().is_some_and(|n| n <= i.time) { self.tick(i.time) } else { Verdict::default() };
        if i.down { self.down(code, i, &mut holds, &mut v) } else { self.up(code, i, &mut v) }
        v
    }

    fn down(&mut self, code: Code, i: Input, holds: &mut dyn FnMut(&Bound) -> bool, v: &mut Verdict) {
        let undecided = self.quick.is_some_and(|q| q.code == code);
        if code.is_mouse() && self.is_lasting(code) {
            // Nobody heard that it was let go: the screen was locked meanwhile.
            self.up(code, i, v);
        }
        if let Some(h) = self.held.iter_mut().find(|h| h.code == code) {
            // The keyboard repeats a key that is held. Enter and the like are held for that, also if they lead others.
            if code.repeats() && h.waits() && h.releases.is_none() && !undecided {
                h.back = false;
            }
            v.pass = !h.back;
            return;
        }
        // Another key decides that a quick press is none.
        if self.quick.is_some() {
            let q = self.quick.unwrap();
            // Unless that key leads this one.
            let led = !self.fitting(&i, false, holds).is_empty();
            if led { self.quick = None } else { self.give_up(v) }
            if led {
                if let Some(h) = self.held.iter_mut().find(|h| h.code == q.code) {
                    h.led = true;
                }
            }
        }
        if let Some(t) = self.twice.filter(|t| t.code != code) {
            self.twice = None;
            v.fires.push(fire(&self.table, t.n, Phase::Once));
        }
        let fits = self.fitting(&i, false, holds);
        let first = fits.iter().copied().find(|n| self.table.all[*n].kind != HotkeyType::Release);
        let release = fits.iter().copied().find(|n| self.table.all[*n].kind == HotkeyType::Release);
        let leads = self.leads(&i, holds);
        if fits.is_empty() {
            self.give_back(code, v);
        }
        let mut h = Held { code, place: i.place, since: i.time, at: i.mouse, back: leads, led: false, lifted: false, runs: None, releases: release, of: self.table.clone() };
        if first.is_some() || release.is_some() {
            // Whoever is held has led something now.
            for x in &mut self.held {
                x.led = true;
            }
            self.typed.clear();
        }
        let passes = |n: Option<usize>| n.is_none_or(|n| self.table.all[n].hotkey.passes);
        h.back |= !(passes(first) && passes(release));
        if let Some(n) = first {
            let table = self.table.clone();
            let b = &table.all[n];
            let within = |or: f64| b.hotkey.within.as_ref().and_then(|d| d.micros()).map_or(or, |m| m as f64 / 1000.0);
            match b.kind {
                HotkeyType::Press if leads && b.held.is_empty() => {
                    // It leads others too, so it runs when it is let go alone.
                    h.releases = Some(n);
                    h.runs = None;
                    self.held.push(Held { led: false, ..h });
                    v.pass = false;
                    return;
                }
                HotkeyType::Press | HotkeyType::Release => v.fires.push(fire(&table, n, Phase::Once)),
                HotkeyType::Drag => {
                    for x in self.held.iter_mut().filter(|x| x.code.is_modifier() && !x.back) {
                        v.send.push((x.code, false));
                        (x.back, x.lifted) = (true, true);
                    }
                    v.fires.push(fire(&table, n, Phase::Start));
                    h.runs = Some(n);
                }
                HotkeyType::Twice => match self.twice.take() {
                    Some(t) if t.n == n => v.fires.push(fire(&table, n, Phase::Twice)),
                    _ => self.twice = Some(Twice { n, code, until: i.time + within(TWICE) }),
                },
                HotkeyType::Loop => {
                    v.fires.push(fire(&table, n, Phase::Again(1)));
                    let left = b.hotkey.times.map(|t| t.saturating_sub(1));
                    if left != Some(0) {
                        let every = b.hotkey.every.as_ref().and_then(|d| d.micros()).map_or(LOOP, |m| (m as f64 / 1000.0).max(5.0));
                        self.loops = Some(Loop { n, code, next: i.time + every, every, times: 1, left });
                    }
                }
                HotkeyType::Quick => {
                    let mouse = code.is_mouse();
                    self.quick = Some(Quick { n, code, until: i.time + within(self.tap.unwrap_or(TAP) * if mouse { 5.0 / 7.0 } else { 1.0 }), at: i.mouse, still: b.hotkey.still.unwrap_or(12.0) });
                    h.back = true;
                }
            }
            if !matches!(b.kind, HotkeyType::Quick) {
                h.led = true;
            }
        }
        v.pass = !h.back;
        if code.is_wheel() {
            return;
        }
        if v.pass && first.is_none() {
            self.write(code, &i, holds, v);
            if !v.pass {
                (h.back, h.led) = (true, true);
            }
        }
        self.held.push(h);
    }

    fn up(&mut self, code: Code, i: Input, v: &mut Verdict) {
        let Some(at) = self.held.iter().position(|h| h.code == code) else {
            // It went down before anybody listened.
            v.pass = true;
            return;
        };
        let h = self.held.remove(at);
        v.pass = !h.back;
        if self.loops.is_some_and(|l| l.code == code) {
            self.loops = None;
        }
        if let Some(n) = h.runs {
            v.fires.push(h.fire(n, Phase::End));
            if self.held.iter().all(|h| h.runs.is_none()) {
                for x in self.held.iter_mut().filter(|x| x.lifted) {
                    v.then.push((x.code, true));
                    (x.back, x.lifted) = (false, false);
                }
            }
        }
        if let Some(q) = self.quick.filter(|q| q.code == code) {
            self.quick = None;
            if i.time <= q.until && (q.at.0 - i.mouse.0).hypot(q.at.1 - i.mouse.1) <= q.still {
                v.fires.push(h.fire(q.n, Phase::Once));
            } else {
                v.send.extend([(code, true), (code, false)]);
            }
            return;
        }
        if let Some(n) = h.releases {
            // One that leads others runs only if it led nothing.
            if h.of.all[n].kind == HotkeyType::Release || !h.led {
                v.fires.push(h.fire(n, Phase::Once));
            }
            return;
        }
        if h.back && !h.led && (i.time - h.since <= OWN || code.is_mouse() || code.repeats()) {
            // Its own job, now that it has led nothing.
            v.send.extend([(code, true), (code, false)]);
        }
    }

    /// Follows what is typed, for hotstrings.
    fn write(&mut self, code: Code, i: &Input, holds: &mut dyn FnMut(&Bound) -> bool, v: &mut Verdict) {
        if self.held.iter().any(|h| matches!(h.code.any_side(), Code::CTRL | Code::ALT | Code::WIN)) && i.types.is_none() {
            self.typed.clear();
            return;
        }
        let Some(c) = i.types else {
            if code == Code::BACKSPACE {
                self.typed.pop();
            } else if !code.is_modifier() {
                // An arrow key or a click: the caret is somewhere else now.
                self.typed.clear();
            }
            return;
        };
        self.typed.push(c);
        let long = self.typed.chars().count();
        if long > 60 {
            self.typed = self.typed.chars().skip(long - 40).collect();
        }
        let mut best: Option<(usize, usize, usize)> = None;
        for (n, b) in self.table.all.iter().enumerate().filter(|(_, b)| !b.off && !b.text.is_empty()) {
            let at_once = b.hotkey.then.as_deref() == Some("nothing");
            let typed = if at_once {
                self.typed.as_str()
            } else {
                let ends = match b.hotkey.then.as_deref() {
                    Some(t) => t.contains(c) || (t.eq_ignore_ascii_case("space") && c == ' ') || (t.eq_ignore_ascii_case("enter") && c == '\n'),
                    None => c.is_whitespace() || c.is_ascii_punctuation(),
                };
                if !ends {
                    continue;
                }
                &self.typed[..self.typed.len() - c.len_utf8()]
            };
            let Some(before) = typed.strip_suffix(b.text.as_str()) else { continue };
            // A word of its own: "btw" isn't in "subtweet".
            let own = !b.text.starts_with(char::is_alphanumeric) || !before.ends_with(char::is_alphanumeric);
            let long = b.text.chars().count();
            if own && best.is_none_or(|x| (long, b.weight) > (x.1, x.2)) && holds(b) {
                best = Some((n, long, b.weight));
            }
        }
        if let Some((n, long, _)) = best {
            // The letter that finished it never arrives.
            v.pass = false;
            self.typed.clear();
            let at_once = self.table.all[n].hotkey.then.as_deref() == Some("nothing");
            v.fires.push(Fire { erase: if at_once { long - 1 } else { long }, after: (!at_once).then_some(c), ..fire(&self.table, n, Phase::Once) });
        }
    }
}

fn fire(of: &Arc<Table>, n: usize, phase: Phase) -> Fire {
    Fire { n, of: of.clone(), phase, erase: 0, after: None }
}
