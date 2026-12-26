//! Trials with random hands: hundreds of thousands of steps, and after each one, is everything as it should be?

use crate::file;
use crate::grips::{Does, Grip, Hand, Handle, Mouse, corner_split, edge_menu, handles, offers, overlap, press};
use crate::tmec::{At, Groups, Holds, Id, KINDS, Kind, No, Op, Placed, Sizing, Surface, Target};
use fastrand::Rng;
use std::collections::BTreeMap;
use umodo_layout::{Axis, Corner, Edge};

fn start(kind: Kind) -> Surface {
    match kind {
        Kind::Menu => Surface::new(kind, 240.0, 0.0),
        Kind::Page => Surface::new(kind, 1400.0, 0.0),
        Kind::IdexBox => Surface::new(kind, 500.0, 0.0),
        _ => Surface::new(kind, 1600.0, 900.0),
    }
}

/// Something a hand could do right now.
fn any(s: &Surface, placed: &Placed, rng: &mut Rng) -> Op {
    let all = handles(s, placed, None);
    // Kinds of grips are chosen first, so that the many corners don't crowd out the rest.
    let kind = rng.u32(0..9);
    let of: Vec<&Handle> = all.iter().filter(|h| match (&h.grip, kind) {
        (Grip::SlotPlus { .. }, 0) | (Grip::PanePlus { .. } | Grip::AppPlus { .. } | Grip::AreaPlus { .. } | Grip::BoxPlus { .. }, 1) | (Grip::Offer { .. }, 2) | (Grip::Corner { of: Target::Slot(_), .. }, 3) | (Grip::Corner { of: Target::Pane(_) | Target::Group(_), .. }, 4) | (Grip::Line(_), 5 | 6 | 7) | (Grip::Level { .. }, 8) => true,
        _ => false,
    }).collect();
    let Some(h) = rng.choice(of) else {
        let pane = rng.choice(s.pane.keys()).copied().unwrap();
        return Op::Size { pane, sizing: if rng.bool() { Sizing::Fit } else { Sizing::Even } };
    };
    match &h.grip {
        Grip::Corner { of, corner } => {
            let r = of.rect(placed);
            corner_split(s, placed, *of, *corner, r.x + rng.f32() * r.w, r.y + rng.f32() * r.h).0
        }
        Grip::Line(l) if kind == 5 => Op::Move { at: l.at, path: l.path.clone(), index: l.index, by: (rng.f32() - 0.5) * 300.0 },
        Grip::Line(l) => {
            let menu = edge_menu(s, placed, l, 0.0, 0.0);
            let open: Vec<Op> = menu.entries.iter().filter_map(|e| if let Does::Op(op) = &e.does { Some(op.clone()) } else { None }).collect();
            rng.choice(open).unwrap()
        }
        g => press(g.clone()).unwrap(),
    }
}

/// Things no hand could do: they have to be refused, and change nothing.
fn nonsense(s: &Surface, rng: &mut Rng) -> Op {
    let slot = *rng.choice(s.slot.keys()).unwrap();
    let pane = *rng.choice(s.pane.keys()).unwrap();
    let group = *rng.choice(s.group.keys()).unwrap();
    let side = *rng.choice(&Edge::ALL).unwrap();
    match rng.u32(0..8) {
        0 => Op::AddSlot { slot, side },
        1 => Op::AddPane { group, side },
        2 => Op::Split { of: *rng.choice(&[Target::Slot(slot), Target::Pane(pane), Target::Group(group)]).unwrap(), axis: if rng.bool() { Axis::Vertical } else { Axis::Horizontal }, new_first: rng.bool(), frac: rng.f32() },
        6 => Op::AddBox { by: group, side },
        7 => Op::Level { group, deeper: rng.bool() },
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
    pub slots_seen: usize,
    pub at_once: usize,
    pub most_at_once: usize,
    pub slots_with_touching: usize,
    pub widest: f32,
    pub failed: usize,
    /// Buttons lay on each other only beside slots smaller than this.
    pub only_below: f32,
    pub most_boxes: usize,
    pub deepest_level: usize,
    /// A box was added or split, and every other one kept its parent.
    pub parents_kept: usize,
    /// The mouse in the middle of a slot, without Ctrl: no plus.
    pub at_rest: usize,
    /// The mouse somewhere on or around a surface: never two mint buttons at one edge, never both colors at once.
    pub looks: usize,
}

/// What shows with the mouse at a point, coming from outside.
fn shown(s: &Surface, placed: &Placed, x: f32, y: f32, ctrl: bool) -> Vec<Handle> {
    let mut hand = Hand::default();
    hand.over(s, placed, &Mouse { x, y, ctrl, ..Default::default() });
    hand.near.map_or(vec![], |near| handles(s, placed, Some(&near)))
}

/// The rules for what may show where the mouse is.
fn looks(s: &Surface, placed: &Placed, rng: &mut Rng, c: &mut Count) -> Option<String> {
    for (id, r) in placed.slots.iter().filter(|(id, _)| !matches!(s.slot[id].holds, Holds::Panes(_))) {
        let (x, y) = r.center();
        c.at_rest += 1;
        if let Some(h) = shown(s, placed, x, y, false).iter().find(|h| h.grip.is_plus()) {
            return Some(format!("the mouse rests in the middle of slot {id} ({r:?}), and {:?} shows", h.grip));
        }
    }
    for _ in 0..12 {
        let (x, y, ctrl) = (rng.f32() * (s.w + 80.0) - 40.0, rng.f32() * (s.h + 80.0) - 40.0, rng.bool());
        let all = shown(s, placed, x, y, ctrl);
        c.looks += 1;
        if let Some(h) = all.iter().find(|h| h.grip.purple().is_some_and(|p| p != ctrl)) {
            return Some(format!("the mouse at {x} {y}, Ctrl {ctrl}: {:?} shows", h.grip));
        }
        let sides: Vec<Edge> = all.iter().filter_map(|h| match h.grip {
            Grip::PanePlus { side, .. } | Grip::AppPlus { side } | Grip::BoxPlus { side, .. } => Some(side),
            _ => None,
        }).collect();
        if let Some(e) = Edge::ALL.iter().find(|e| sides.iter().filter(|s| s == e).count() > 1) {
            return Some(format!("the mouse at {x} {y}: two mint buttons at the {e:?} edge"));
        }
    }
    None
}

/// Where two neighbors in a tree meet.
fn between(s: &Surface, at: At, a: Id, b: Id) -> Option<(Vec<usize>, usize)> {
    let t = s.tree(at);
    let (pa, pb) = (t.path_to(a)?, t.path_to(b)?);
    let ((na, up), (nb, other)) = (pa.split_last()?, pb.split_last()?);
    (up == other && na.abs_diff(*nb) == 1).then(|| (up.to_vec(), *na.min(nb)))
}

fn deep(s: &Surface, at: At) -> usize {
    s.tree(at).leaves().iter().map(|p| match at {
        At::Line(_) => match s.slot[p].holds {
            Holds::Panes(_) => 1 + deep(s, At::Inside(*p)),
            _ => 0,
        },
        At::Groups => deep(s, At::Group(*p)),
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
                *c.refused.entry(match why { No::NotHere => "not here", No::AlongItsLine => "along its line", No::AcrossItsLine => "across its line", No::NoRoom => "no room", No::TooMuchWouldGo => "too much would go", No::TooSmall => "too small", No::NoParent => "no parent", No::Gone => "gone" }).or_default() += 1;
                continue;
            }
            Ok(()) => c.done += 1,
        }
        s.check().map_err(|e| fail(e, &s))?;
        let after = s.place();
        c.most_slots = c.most_slots.max(s.slot.len());
        c.deepest = c.deepest.max(deep(&s, At::Groups));
        c.widest = c.widest.max(s.w);
        c.most_boxes = c.most_boxes.max(s.group.len());
        c.deepest_level = c.deepest_level.max(s.group.values().map(|g| g.level).max().unwrap_or(0));
        let outward = match &op {
            Op::AddPane { side, .. } | Op::AddApp { side } | Op::AddBox { side, .. } => kind.rules().grows.contains(side),
            _ => false,
        };
        if outward {
            c.added_outward += 1;
            if let Some(e) = smaller(&before, &placed, &after) {
                return Err(fail(e, &s));
            }
        }
        if matches!(op, Op::AddBox { .. } | Op::Split { of: Target::Group(_), .. }) && kind.rules().groups == Groups::Boxes {
            c.parents_kept += 1;
            if let Some(g) = before.group.keys().find(|g| s.parent(**g) != before.parent(**g)) {
                return Err(fail(format!("box {g} had the parent {:?}, now {:?}", before.parent(*g), s.parent(*g)), &s));
            }
        }
        if let Op::Split { of, new_first, .. } = &op {
            // Joining the two parts again gives what was there.
            let new = |a: Vec<Id>, b: Vec<Id>| a.into_iter().find(|id| !b.contains(id));
            let (at, kept, new) = match of {
                Target::Group(g) => (At::Groups, *g, new(s.group.keys().copied().collect(), before.group.keys().copied().collect())),
                Target::Pane(p) if !matches!(before.pane[p].line.root, umodo_layout::tiling::Node::Leaf(_)) => (s.home(*p).unwrap(), *p, new(s.pane.keys().copied().collect(), before.pane.keys().copied().collect())),
                _ => {
                    let slot = if let Target::Pane(p) = of { before.pane[p].line.leaves()[0] } else if let Target::Slot(slot) = of { *slot } else { unreachable!() };
                    if let Holds::Panes(t) = &s.slot[&slot].holds {
                        let l = t.leaves();
                        (At::Inside(slot), l[*new_first as usize], Some(l[!*new_first as usize]))
                    } else {
                        let p = s.pane_of(slot).unwrap();
                        (s.home(p).unwrap(), p, new(s.pane.keys().copied().collect(), before.pane.keys().copied().collect()))
                    }
                }
            };
            let Some((path, index)) = new.and_then(|new| between(&s, at, kept, new)) else { return Err(fail("the two parts don't meet".into(), &s)) };
            let mut back = s.clone();
            back.apply(&Op::Join { at, path, index, keep_before: !new_first }).map_err(|e| fail(format!("the parts can't be joined again: {e:?}"), &s))?;
            c.split_and_joined += 1;
            if !near(&back, &before, 1.01) {
                return Err(fail(format!("joined again it is not what it was: {}", file::write(&back)), &s));
            }
        }
        if n % 5 == 0 {
            if let Some(e) = looks(&s, &after, &mut rng, &mut c) {
                return Err(fail(e, &s));
            }
        }
        if n % 7 == 0 {
            c.read_again += 1;
            let again = file::read(kind, s.w, &file::write(&s)).map_err(|e| fail(format!("read again: {e}"), &s))?;
            if !near(&again, &s, 0.01) {
                return Err(fail(format!("read again it is {}", file::write(&again)), &s));
            }
            if matches!(kind, Kind::Page | Kind::IdexBox) {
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
            let least = |h: &Handle| if let Grip::SlotPlus { slot, .. } = &h.grip { let r = after.slot(*slot); r.w.min(r.h) } else { 999.0 };
            let touching = |plus: &[Handle]| (0..plus.len()).filter(|i| plus[i + 1..].iter().any(|b| overlap(&plus[*i].rect, &b.rect))).count();
            for (_, r) in after.slots.iter().filter(|(id, _)| !matches!(s.slot[id].holds, Holds::Panes(_))) {
                let (x, y) = r.center();
                let mut plus = shown(&s, &after, x, y, true);
                plus.retain(|h| h.grip.is_plus());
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

/// The same slots with the same content at the same places, up to rounding, and the same boxes in the same order.
fn near(a: &Surface, b: &Surface, by: f32) -> bool {
    if file::outline(a) != file::outline(b) {
        return false;
    }
    let (a, mut b) = (file::seen(a), file::seen(b));
    a.len() == b.len() && a.iter().all(|x| {
        let twin = b.iter().position(|y| x.1 == y.1 && [(x.0.x, y.0.x), (x.0.y, y.0.y), (x.0.w, y.0.w), (x.0.h, y.0.h)].iter().all(|(p, q)| (p - q).abs() < by));
        twin.map(|n| b.swap_remove(n)).is_some()
    })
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
                        sum.most_boxes = sum.most_boxes.max(c.most_boxes);
                        sum.deepest_level = sum.deepest_level.max(c.deepest_level);
                        sum.parents_kept += c.parents_kept;
                        sum.at_rest += c.at_rest;
                        sum.looks += c.looks;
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
    for kind in [Kind::Menu, Kind::Page, Kind::Window] {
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
pub fn corner(s: &Surface, of: Target, corner: Corner, x: f32, y: f32) -> Op {
    corner_split(s, &s.place(), of, corner, x, y).0
}
