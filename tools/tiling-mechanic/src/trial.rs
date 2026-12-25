//! Trials with random hands: hundreds of thousands of steps, and after each one, is everything as it should be?

use crate::file;
use crate::grips::{Does, Grip, Handle, corner_split, edge_menu, handles, offers, overlap, press};
use crate::tmec::{At, Holds, KINDS, Kind, No, Op, Placed, Sizing, Surface};
use fastrand::Rng;
use std::collections::BTreeMap;
use umodo_layout::{Axis, Corner, Edge, Rect};

fn start(kind: Kind) -> Surface {
    match kind {
        Kind::Menu => Surface::new(kind, 240.0, 0.0),
        Kind::StaxBox => Surface::new(kind, 900.0, 0.0),
        Kind::IdexBox => Surface::new(kind, 500.0, 0.0),
        _ => Surface::new(kind, 1600.0, 900.0),
    }
}

/// Something a hand could do right now.
fn any(s: &Surface, placed: &Placed, rng: &mut Rng) -> Op {
    let all = handles(s, placed, None);
    // Kinds of grips are chosen first, so that the many corners don't crowd out the rest.
    let kind = rng.u32(0..8);
    let of: Vec<&Handle> = all.iter().filter(|h| match (&h.grip, kind) {
        (Grip::SlotPlus { .. }, 0) | (Grip::PanePlus { .. } | Grip::AppPlus { .. } | Grip::AreaPlus { .. }, 1) | (Grip::Offer { .. }, 2) | (Grip::Corner { .. }, 3) | (Grip::AppCorner { .. }, 4) | (Grip::Line(_), 5 | 6 | 7) => true,
        _ => false,
    }).collect();
    let Some(h) = rng.choice(of) else {
        let pane = rng.choice(s.pane.keys()).copied().unwrap();
        return Op::Size { pane, sizing: if rng.bool() { Sizing::Fit } else { Sizing::Even } };
    };
    match &h.grip {
        Grip::Corner { slot, corner } => {
            let r = placed.slot(*slot);
            corner_split(s, placed, *slot, *corner, r.x + rng.f32() * r.w, r.y + rng.f32() * r.h).0
        }
        Grip::AppCorner { app, .. } => Op::SplitApp { app: *app, axis: if rng.bool() { Axis::Vertical } else { Axis::Horizontal }, new_first: rng.bool(), frac: 0.1 + 0.8 * rng.f32() },
        Grip::Line(l) if kind == 5 => Op::Move { at: l.at, path: l.path.clone(), index: l.index, by: (rng.f32() - 0.5) * 300.0 },
        Grip::Line(l) => {
            let menu = edge_menu(s, placed, l, 0.0, 0.0);
            let open: Vec<Op> = menu.entries.iter().filter_map(|e| if let Does::Op(op) = &e.does { Some(op.clone()) } else { None }).collect();
            rng.choice(open).unwrap()
        }
        g => press(g.clone(), rng.bool()).unwrap(),
    }
}

/// Things no hand could do: they have to be refused, and change nothing.
fn nonsense(s: &Surface, rng: &mut Rng) -> Op {
    let slot = *rng.choice(s.slot.keys()).unwrap();
    let pane = *rng.choice(s.pane.keys()).unwrap();
    let side = *rng.choice(&Edge::ALL).unwrap();
    match rng.u32(0..6) {
        0 => Op::AddSlot { slot, side },
        1 => Op::AddPane { pane, side, whole: rng.bool() },
        2 => Op::Split { slot, axis: if rng.bool() { Axis::Vertical } else { Axis::Horizontal }, new_first: rng.bool(), frac: rng.f32() },
        3 => Op::AddApp { side },
        4 => Op::Join { at: At::Line(pane), path: vec![], index: rng.usize(0..3), keep_before: rng.bool() },
        _ => Op::Fill { slot, with: Some(rng.choice(offers(s.kind)).unwrap().to_string()) },
    }
}

#[derive(Default, Debug)]
pub struct Count {
    pub done: usize,
    pub refused: BTreeMap<&'static str, usize>,
    pub most_slots: usize,
    pub deepest: usize,
    pub added_outward: usize,
    pub split_and_joined: usize,
    pub read_again: usize,
    pub lines_lost: usize,
    pub buttons: usize,
    pub on_each_other: usize,
    pub slots_seen: usize,
    pub at_once: usize,
    pub most_at_once: usize,
    pub slots_with_touching: usize,
    pub widest: f32,
    pub failed: usize,
    /// Buttons lay on each other only beside slots smaller than this.
    pub only_below: f32,
}

fn deep(s: &Surface, at: At) -> usize {
    s.tree(at).leaves().iter().map(|p| match at {
        At::Line(_) => match s.slot[p].holds {
            Holds::Panes(_) => 1 + deep(s, At::Inside(*p)),
            _ => 0,
        },
        _ => deep(s, At::Line(*p)),
    }).max().unwrap_or(0)
}

fn smaller(s: &Surface, before: &Placed, after: &Placed) -> Option<String> {
    for (id, r) in &before.slots {
        let now = after.slot(*id);
        // A slot beside a taller one has room to spare, which a new pane may take. One pixel is rounding.
        // And a text that got wider may need fewer lines.
        let least = s.need(*id, now.w).map_or(r.h, |need| need.min(r.h));
        if now.w > 0.0 && (now.w < r.w - 1.01 || now.h < least - 1.01) {
            return Some(format!("slot {id}: {r:?} became {now:?}"));
        }
    }
    None
}

pub fn run(kind: Kind, steps: usize, seed: u64) -> Result<Count, String> {
    let mut rng = Rng::with_seed(seed);
    let mut c = Count::default();
    let mut s = start(kind);
    for n in 0..steps {
        if n % 60 == 0 || s.slot.len() > 60 {
            s = start(kind);
        }
        let placed = s.place();
        let op = if rng.u32(0..10) == 0 { nonsense(&s, &mut rng) } else { any(&s, &placed, &mut rng) };
        let before = s.clone();
        let fail = |what: String, s: &Surface| format!("{kind:?}, seed {seed}, step {n}, {op:?}: {what}\nbefore: {}\nafter: {}", file::write(&before), file::write(s));
        match s.apply(&op) {
            Err(why) => {
                if s != before {
                    return Err(fail(format!("refused ({why:?}), and yet something changed"), &s));
                }
                *c.refused.entry(match why { No::NotHere => "not here", No::AlongItsLine => "along its line", No::AcrossItsLine => "across its line", No::NoRoom => "no room", No::TooMuchWouldGo => "too much would go", No::TooSmall => "too small", No::Gone => "gone" }).or_default() += 1;
                continue;
            }
            Ok(()) => c.done += 1,
        }
        s.check().map_err(|e| fail(e, &s))?;
        let after = s.place();
        c.most_slots = c.most_slots.max(s.slot.len());
        c.deepest = c.deepest.max(deep(&s, At::App(s.apps.leaves()[0])));
        c.widest = c.widest.max(s.w);
        match &op {
            Op::AddPane { .. } | Op::AddApp { .. } => {
                c.added_outward += 1;
                if let Some(e) = smaller(&before, &placed, &after) {
                    return Err(fail(e, &s));
                }
            }
            Op::Split { slot, axis, new_first, .. } => {
                // Joining the two parts again gives what was there.
                let line = after.lines.iter().find(|l| {
                    let r = l.rect;
                    let old = before.place().slot(*slot);
                    l.axis == *axis && matches!(l.at, At::App(_) | At::Inside(_)) && {
                        let parts: Vec<Rect> = after.slots.iter().filter(|(id, _)| before.slot.get(id).is_none() || id == slot).map(|s| s.1).collect();
                        let _ = old;
                        parts.iter().any(|p| touch(p, &r, *axis, true)) && parts.iter().any(|p| touch(p, &r, *axis, false))
                    }
                });
                if let Some(l) = line {
                    let mut back = s.clone();
                    if back.apply(&Op::Join { at: l.at, path: l.path.clone(), index: l.index, keep_before: !new_first }).is_ok() {
                        c.split_and_joined += 1;
                        if !near(&back, &before, 1.01) {
                            return Err(fail(format!("joined again it is not what it was: {}", file::write(&back)), &s));
                        }
                    }
                }
            }
            _ => {}
        }
        if n % 7 == 0 {
            c.read_again += 1;
            let again = file::read(kind, s.w, &file::write(&s)).map_err(|e| fail(format!("read again: {e}"), &s))?;
            if !near(&again, &s, 0.01) {
                return Err(fail(format!("read again it is {}", file::write(&again)), &s));
            }
            if matches!(kind, Kind::StaxBox | Kind::IdexBox) {
                let lines = file::write_lines(&s);
                let again = file::read_lines(kind, s.w, &lines).map_err(|e| fail(format!("read again from lines: {e}"), &s))?;
                if !near(&again, &s, 0.01) {
                    return Err(fail(format!("read again from its lines it is {}\n{lines:?}", file::write(&again)), &s));
                }
                // Any one line may be lost: the rest is still read, and nothing else is lost with it.
                let held = |s: &Surface| s.slot.values().filter(|s| matches!(s.holds, Holds::Content(_))).count();
                for lost in 0..lines.len() {
                    let mut rest = lines.clone();
                    let gone = rest.remove(lost);
                    if rest.is_empty() {
                        continue;
                    }
                    c.lines_lost += 1;
                    let took = gone.get("text").or(gone.get("embed")).is_some() as usize;
                    match file::read_lines(kind, s.w, &rest) {
                        Ok(left) if held(&left) == held(&s) - took => {}
                        Ok(left) => return Err(fail(format!("without {gone} it holds {} of {}: {rest:?}", held(&left), held(&s)), &s)),
                        Err(e) => return Err(fail(format!("without {gone}: {e}"), &s)),
                    }
                }
            }
        }
        if n % 11 == 0 {
            let least = |h: &Handle| {
                let r = match &h.grip {
                    Grip::SlotPlus { slot, .. } => after.slot(*slot),
                    Grip::PanePlus { pane, .. } => after.pane(*pane),
                    _ => Rect::new(0.0, 0.0, 999.0, 999.0),
                };
                r.w.min(r.h)
            };
            let all = |only: Option<u64>| -> Vec<Handle> { handles(&s, &after, only).into_iter().filter(|h| matches!(h.grip, Grip::SlotPlus { .. } | Grip::PanePlus { .. } | Grip::AppPlus { .. } | Grip::AreaPlus { .. })).collect() };
            let touching = |plus: &[Handle]| (0..plus.len()).filter(|i| plus[i + 1..].iter().any(|b| overlap(&plus[*i].rect, &b.rect))).count();
            let every = all(None);
            c.buttons += every.len();
            c.on_each_other += touching(&every);
            for (slot, _) in after.slots.iter().filter(|(id, _)| !matches!(s.slot[id].holds, Holds::Panes(_))) {
                let plus = all(Some(*slot));
                c.slots_seen += 1;
                c.most_at_once = c.most_at_once.max(plus.len());
                c.at_once += plus.len();
                if touching(&plus) > 0 {
                    c.slots_with_touching += 1;
                    c.only_below = c.only_below.max(plus.iter().map(least).fold(999.0, f32::min));
                }
            }
        }
    }
    Ok(c)
}

/// The same slots with the same content at the same places, up to rounding.
fn near(a: &Surface, b: &Surface, by: f32) -> bool {
    let (a, mut b) = (file::seen(a), file::seen(b));
    a.len() == b.len() && a.iter().all(|x| {
        let twin = b.iter().position(|y| x.1 == y.1 && [(x.0.x, y.0.x), (x.0.y, y.0.y), (x.0.w, y.0.w), (x.0.h, y.0.h)].iter().all(|(p, q)| (p - q).abs() < by));
        twin.map(|n| b.swap_remove(n)).is_some()
    })
}

fn touch(slot: &Rect, line: &Rect, axis: Axis, before: bool) -> bool {
    let (end, start) = match (axis, before) {
        (Axis::Vertical, true) => (slot.right(), line.x),
        (Axis::Vertical, false) => (line.right(), slot.x),
        (Axis::Horizontal, true) => (slot.bottom(), line.y),
        (Axis::Horizontal, false) => (line.bottom(), slot.y),
    };
    let same = match axis {
        Axis::Vertical => (slot.y - line.y).abs() < 0.5 && (slot.h - line.h).abs() < 0.5,
        Axis::Horizontal => (slot.x - line.x).abs() < 0.5 && (slot.w - line.w).abs() < 0.5,
    };
    same && (end - start).abs() < 0.5
}

/// On sides of every length: do buttons at 50 % (slot) and 25 % (pane) lie on each other?
pub fn short_sides() {
    println!("Side of a slot, pixels: distance between the middles of the two buttons, both on the border / one inside, one outside");
    for side in [24.0f32, 28.0, 30.0, 32.0, 40.0, 48.0, 64.0, 72.0, 100.0] {
        let b = if side < 44.0 { 6.0 } else { 8.0 };
        let on = side * 0.25;
        let apart = (side * 0.25).hypot(2.0 * (b + 2.0));
        println!("{side:>5}: {on:>5.1} ({}) / {apart:>5.1} ({}); a button is {} wide", if on < 2.0 * b { "on each other" } else { "free" }, if apart < 2.0 * b { "on each other" } else { "free" }, 2.0 * b);
    }
}

pub fn all(steps: usize, seeds: u64) -> bool {
    let mut good = true;
    std::thread::scope(|scope| {
        let jobs: Vec<_> = KINDS.iter().map(|k| (*k, (0..seeds).map(|seed| scope.spawn(move || run(*k, steps, seed))).collect::<Vec<_>>())).collect();
        for (kind, list) in jobs {
            let mut sum = Count::default();
            for job in list {
                match job.join().unwrap() {
                    Ok(c) => {
                        sum.done += c.done;
                        c.refused.into_iter().for_each(|(k, n)| *sum.refused.entry(k).or_default() += n);
                        sum.most_slots = sum.most_slots.max(c.most_slots);
                        sum.deepest = sum.deepest.max(c.deepest);
                        sum.added_outward += c.added_outward;
                        sum.split_and_joined += c.split_and_joined;
                        sum.read_again += c.read_again;
                        sum.lines_lost += c.lines_lost;
                        sum.buttons += c.buttons;
                        sum.on_each_other += c.on_each_other;
                        sum.slots_seen += c.slots_seen;
                        sum.at_once += c.at_once;
                        sum.most_at_once = sum.most_at_once.max(c.most_at_once);
                        sum.slots_with_touching += c.slots_with_touching;
                        sum.widest = sum.widest.max(c.widest);
                        sum.only_below = sum.only_below.max(c.only_below);
                    }
                    Err(e) => {
                        if sum.failed == 0 {
                            println!("FAILED {e}");
                        }
                        sum.failed += 1;
                        good = false;
                    }
                }
            }
            println!("{kind:?}: {sum:?}");
        }
    });
    good
}

/// How long one change takes, and working out where everything is, on surfaces of a good size.
pub fn time() {
    for kind in [Kind::Menu, Kind::StaxBox, Kind::Window] {
        // Random hands until there are 30 slots.
        let mut rng = Rng::with_seed(7);
        let mut s = start(kind);
        while s.slot.len() < 30 {
            let placed = s.place();
            let op = any(&s, &placed, &mut rng);
            if !matches!(op, Op::Join { .. }) {
                let _ = s.apply(&op);
            }
        }
        let mut place: Vec<f64> = (0..2000).map(|_| {
            let t = std::time::Instant::now();
            std::hint::black_box(s.place());
            t.elapsed().as_secs_f64() * 1e6
        }).collect();
        let mut change: Vec<f64> = (0..2000).filter_map(|_| {
            let placed = s.place();
            let op = any(&s, &placed, &mut rng);
            let mut next = s.clone();
            let t = std::time::Instant::now();
            let ok = next.apply(&op).is_ok();
            let us = t.elapsed().as_secs_f64() * 1e6;
            std::hint::black_box(&next);
            ok.then_some(us)
        }).collect();
        for v in [&mut place, &mut change] {
            v.sort_by(f64::total_cmp);
        }
        let mid = |v: &[f64]| (v[v.len() / 2], v[v.len() * 99 / 100]);
        println!("{kind:?}, {} slots: placing takes {:.0} µs (99 of 100 times under {:.0}), a change {:.0} µs ({:.0})", s.slot.len(), mid(&place).0, mid(&place).1, mid(&change).0, mid(&change).1);
    }
}

/// A corner dragged to a point.
pub fn corner(s: &Surface, slot: u64, corner: Corner, x: f32, y: f32) -> Op {
    corner_split(s, &s.place(), slot, corner, x, y).0
}
