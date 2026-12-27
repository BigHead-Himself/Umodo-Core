//! Trials with random hands: hundreds of thousands of steps, and after each one, is everything as it should be?

use crate::file;
use crate::grips::{BULLET, Does, Focus, Grip, HIT, Hand, Handle, Mouse, Scope, aim, bullets, edge_menu, handles, offers, overlap, pick, press};
use crate::tmec::{self, At, Groups, Holds, Id, KINDS, Kind, No, Op, Placed, Sizing, Surface, Target};
use fastrand::Rng;
use std::collections::BTreeMap;
use umodo_layout::{Axis, Edge, Rect};

fn start(kind: Kind) -> Surface {
    match kind {
        Kind::Menu => Surface::new(kind, 240.0, 0.0),
        Kind::Page => Surface::new(kind, 1400.0, 0.0),
        Kind::IdexBox => Surface::new(kind, 500.0, 0.0),
        _ => Surface::new(kind, 1600.0, 900.0),
    }
}

fn some_focus(s: &Surface, rng: &mut Rng) -> Focus {
    Focus::on(s, *rng.choice(s.slot.keys()).unwrap()).unwrap()
}

/// Something a hand could do right now. None of it may be refused.
fn any(s: &Surface, placed: &Placed, rng: &mut Rng) -> Op {
    let size = |rng: &mut Rng| Op::Size { pane: *rng.choice(s.pane.keys()).unwrap(), sizing: if rng.bool() { Sizing::Fit } else { Sizing::Even } };
    // Kinds of grips are chosen first, so that the many of one kind don't crowd out the rest.
    let kind = rng.u32(0..10);
    if kind < 5 {
        let on = some_focus(s, rng);
        let level = rng.u32(0..3);
        let of = |t: &Target| match t { Target::Slot(_) => 0, Target::Pane(_) => 1, Target::Group(_) => 2 };
        let all = bullets(s, placed, &on, if rng.u32(0..6) > 0 { Scope::Pane } else { Scope::Box }, 1.0);
        let some: Vec<(Target, Edge)> = all.iter().filter_map(|h| if let Grip::Bullet { of, side } = &h.grip { Some((*of, *side)) } else { None }).collect();
        let mine: Vec<_> = some.iter().filter(|(t, _)| of(t) == level).copied().collect();
        let Some((of, side)) = rng.choice(if mine.is_empty() { some } else { mine }) else { return size(rng) };
        if kind < 2 {
            return Op::Add { by: of, side };
        }
        // Dragged to a point in it, or for one between two slots in either.
        let r = of.rect(placed);
        let (x, y) = (r.x + rng.f32() * r.w, r.y + rng.f32() * r.h);
        let far = if rng.bool() { 0.0 } else { 1.0 };
        let (x, y) = if side.is_side() { (x + far * r.w, y) } else { (x, y + far * r.h) };
        let Some((of, side)) = aim(s, placed, of, side, x, y).or(aim(s, placed, of, side, r.center().0, r.center().1)) else { return size(rng) };
        return s.cut(placed, of, side, (rng.u32(0..5) > 0).then_some((x, y))).map_or_else(|| size(rng), |c| c.0);
    }
    let all = handles(s, placed, None);
    let of: Vec<&Handle> = all.iter().filter(|h| matches!((&h.grip, kind), (Grip::Offer { .. }, 5) | (Grip::Level { .. }, 6) | (Grip::Line(_), 7 | 8 | 9))).collect();
    let Some(h) = rng.choice(of) else { return size(rng) };
    match &h.grip {
        Grip::Line(l) if kind == 7 => Op::Move { at: l.at, path: l.path.clone(), index: l.index, by: (rng.f32() - 0.5) * 300.0 },
        Grip::Line(l) => {
            let menu = edge_menu(s, placed, l, 0.0, 0.0);
            match rng.choice(menu.entries).unwrap().does {
                Does::Op(op) => op,
                Does::Nothing => size(rng),
                Does::Cut(axis, at) => {
                    // A click somewhere on that level.
                    let on = some_focus(s, rng);
                    let of = match at {
                        At::Groups => Target::Group(on.group),
                        At::Group(_) if s.kind.rules().lines => Target::Pane(on.pane),
                        _ => Target::Slot(on.slot),
                    };
                    let r = of.rect(placed);
                    let to = (r.x + rng.f32() * r.w, r.y + rng.f32() * r.h);
                    s.cut(placed, of, if axis == Axis::Vertical { Edge::Right } else { Edge::Bottom }, Some(to)).map_or_else(|| size(rng), |c| c.0)
                }
            }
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
    let of = *rng.choice(&[Target::Slot(slot), Target::Pane(pane), Target::Group(group), Target::Slot(9999)]).unwrap();
    match rng.u32(0..5) {
        0 | 1 => Op::Add { by: of, side },
        2 => Op::Join { at: At::Line(pane), path: vec![], index: rng.usize(0..3), keep_before: rng.bool() },
        3 => Op::Level { group, deeper: rng.bool() },
        _ => Op::Fill { slot, with: Some(rng.choice(offers(s.kind)).unwrap().to_string()) },
    }
}

#[derive(Default, Debug)]
pub struct Count {
    pub done: usize,
    pub refused: BTreeMap<&'static str, usize>,
    pub most_slots: usize,
    pub most_panes: usize,
    pub added_outward: usize,
    pub split_and_joined: usize,
    /// Divided into an upper and a lower part where there wasn't room for both, so that the surface grew.
    pub grew: usize,
    /// A slot of a row or column was divided across it, and its pane with it.
    pub panes_divided: usize,
    pub read_again: usize,
    pub older_files: usize,
    pub lines_lost: usize,
    pub widest: f32,
    pub failed: usize,
    pub most_boxes: usize,
    pub deepest_level: usize,
    /// A box was added or split, and every other one kept its parent.
    pub parents_kept: usize,
    /// The bullets of something active, looked at for overlaps, and how many there were at once.
    pub looks: usize,
    pub bullets: usize,
    pub most_at_once: usize,
    pub off_center: usize,
    /// Left out because a surface that is shown small has no room for them.
    pub left_out: usize,
    /// The mouse somewhere, without a tap on Shift: no bullet.
    pub quiet: usize,
}

/// The rules for what may show.
fn looks(s: &Surface, placed: &Placed, rng: &mut Rng, c: &mut Count) -> Option<String> {
    for _ in 0..3 {
        let (x, y) = (rng.f32() * (s.w + 80.0) - 40.0, rng.f32() * (s.h + 80.0) - 40.0);
        let mut hand = Hand::default();
        hand.over(s, placed, &Mouse { x, y, ctrl: rng.bool(), ..Default::default() });
        c.quiet += 1;
        if let Some(h) = hand.shows(s, placed, 1.0).iter().find(|h| h.is_bullet()) {
            return Some(format!("the mouse at {x} {y}, and {:?} shows", h.grip));
        }
    }
    let on = some_focus(s, rng);
    for (scope, k) in [(Scope::Pane, 1.0), (Scope::Box, 1.0), (Scope::Pane, 0.3 + 0.7 * rng.f32())] {
        let all = bullets(s, placed, &on, scope, k);
        c.looks += 1;
        c.bullets += all.len();
        c.most_at_once = c.most_at_once.max(all.len());
        let size = BULLET / k;
        for (n, h) in all.iter().enumerate() {
            let Grip::Bullet { of, side } = h.grip else { unreachable!() };
            if let Some(o) = all[n + 1..].iter().find(|o| overlap(&h.rect, &o.rect)) {
                return Some(format!("{:?} and {:?} lie on each other, {scope:?}, {k}", h.grip, o.grip));
            }
            // It can be clicked where it shows.
            let (x, y) = h.rect.center();
            if pick(&all, x, y) != Some(n) {
                return Some(format!("{:?} can't be clicked", h.grip));
            }
            // At the middle of its edge, unless another one is there.
            let r = of.rect(placed);
            let off = if side.is_side() { y - r.center().1 } else { x - r.center().0 };
            if off.abs() > 0.6 {
                c.off_center += 1;
                let there = |o: &Handle| { let q = o.rect.center(); let (a, b) = if side.is_side() { (q.0 - x, q.1 - r.center().1) } else { (q.1 - y, q.0 - r.center().0) }; a.abs() < size && b.abs() < size };
                if !all.iter().enumerate().any(|(m, o)| m != n && there(o)) {
                    return Some(format!("{:?} is {off} off the middle for nothing, {scope:?}, {k}", h.grip));
                }
            }
            // On the right side of the edge: that of a slot inside, others outside.
            let out = match side { Edge::Left => r.x - x, Edge::Right => x - r.right(), Edge::Top => r.y - y, Edge::Bottom => y - r.bottom() };
            let inside = matches!(of, Target::Slot(_)) || (s.kind == Kind::FullWindow && s.at_edge(r, side));
            if if inside { out > s.gap(At::Line(0)) } else { out < size / 2.0 } {
                return Some(format!("{:?} is {out} beyond its edge", h.grip));
            }
        }
        if k < 1.0 {
            let full = bullets(s, placed, &on, scope, 1.0).len();
            c.left_out += full.saturating_sub(all.len());
        }
        debug_assert!(HIT > BULLET);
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
        let silly = rng.u32(0..10) == 0;
        let op = if silly { nonsense(&s, &mut rng) } else { any(&s, &placed, &mut rng) };
        let before = s.clone();
        let fail = |what: String, s: &Surface| format!("{kind:?}, seed {seed}, step {n}, {op:?}: {what}\nbefore: {}\nafter: {}", file::write(&before), file::write(s));
        match s.apply(&op) {
            Err(why) => {
                if s != before {
                    return Err(fail(format!("refused ({why:?}), and yet something changed"), &s));
                }
                if !silly && !matches!(op, Op::Size { .. }) {
                    return Err(fail(format!("it could be clicked, and was refused: {why:?}"), &s));
                }
                *c.refused.entry(match why { No::NotHere => "not here", No::AcrossItsLine => "across its line", No::TooMuchWouldGo => "too much would go", No::TooSmall => "too small", No::NoParent => "no parent", No::Gone => "gone" }).or_default() += 1;
                continue;
            }
            Ok(()) => c.done += 1,
        }
        s.check().map_err(|e| fail(e, &s))?;
        let after = s.place();
        c.most_slots = c.most_slots.max(s.slot.len());
        c.most_panes = c.most_panes.max(s.pane.len());
        c.widest = c.widest.max(s.w);
        c.most_boxes = c.most_boxes.max(s.group.len());
        c.deepest_level = c.deepest_level.max(s.group.values().map(|g| g.level).max().unwrap_or(0));
        let outward = match &op {
            Op::Add { by: Target::Pane(_) | Target::Group(_), side } => kind.rules().grows.contains(side),
            _ => false,
        };
        if outward {
            c.added_outward += 1;
            if let Some(e) = smaller(&before, &placed, &after) {
                return Err(fail(e, &s));
            }
        }
        if matches!(op, Op::Add { by: Target::Group(_), .. } | Op::Split { of: Target::Group(_), .. }) && kind.rules().groups == Groups::Boxes {
            c.parents_kept += 1;
            if let Some(g) = before.group.keys().find(|g| s.parent(**g) != before.parent(**g)) {
                return Err(fail(format!("box {g} had the parent {:?}, now {:?}", before.parent(*g), s.parent(*g)), &s));
            }
        }
        if let Op::Split { of, side, .. } = &op {
            // Nothing outside of it moves, up to where the surface had to grow, and to the wider gaps between the panes of a
            // menu.
            let slot_alone = matches!(of, Target::Slot(slot) if before.pane_of(*slot) != s.pane_of(*slot) || s.pane.len() > before.pane.len() && before.pane[&before.pane_of(*slot).unwrap()].line.leaves().len() > 1);
            let gaps = if slot_alone { 2.0 * (kind.rules().gaps[1] - kind.rules().gaps[2]) } else { 0.0 };
            if slot_alone {
                c.panes_divided += 1;
            }
            let r = of.rect(&placed);
            let new_slot = *s.slot.keys().find(|id| !before.slot.contains_key(id)).unwrap();
            let both = match of {
                Target::Slot(slot) => tmec::around([after.slot(*slot), after.slot(new_slot)].into_iter()),
                Target::Pane(p) => tmec::around([after.pane(*p), after.pane(s.pane_of(new_slot).unwrap())].into_iter()),
                Target::Group(g) => tmec::around([after.group(*g), after.group(s.group_of(new_slot).unwrap())].into_iter()),
            };
            // Side by side, a text can get taller and a picture lower, and the surface follows.
            let other = side.is_side() && (both.h - r.h).abs() > 1.01;
            // It only grows where it is too low for two.
            let grew = !side.is_side() && kind.rules().tall_as_content && before.heights(&placed, *of).is_none();
            if grew {
                c.grew += 1;
            } else if !other && (both.h - r.h).abs() > 1.01 + gaps {
                return Err(fail(format!("it went from {r:?} to {both:?}, and there was room for two"), &s));
            } else if gaps == 0.0 && !other {
                if let Some((id, was)) = placed.slots.iter().find(|(id, q)| !overlap(q, &r) && !same(*q, after.slot(*id), 1.01)) {
                    return Err(fail(format!("slot {id} moved from {was:?} to {:?}", after.slot(*id)), &s));
                }
            }
            // Joining the two parts again gives what was there.
            let (at, kept, new) = match of {
                Target::Group(g) => (At::Groups, *g, s.group_of(new_slot).unwrap()),
                Target::Pane(p) => (At::Group(s.home(*p).unwrap()), *p, s.pane_of(new_slot).unwrap()),
                Target::Slot(slot) if s.pane_of(*slot) == s.pane_of(new_slot) => (At::Line(s.pane_of(new_slot).unwrap()), *slot, new_slot),
                Target::Slot(slot) => (At::Group(s.group_of(*slot).unwrap()), s.pane_of(*slot).unwrap(), s.pane_of(new_slot).unwrap()),
            };
            let Some((path, index)) = between(&s, at, kept, new) else { return Err(fail("the two parts don't meet".into(), &s)) };
            let mut back = s.clone();
            back.apply(&Op::Join { at, path, index, keep_before: !side.comes_first() }).map_err(|e| fail(format!("the parts can't be joined again: {e:?}"), &s))?;
            c.split_and_joined += 1;
            // Several in one that gets lower give up what they can spare, so afterwards they share it in another way.
            let its = |id: &Id| match of { Target::Slot(slot) => id == slot, Target::Pane(p) => before.pane_of(*id) == Some(*p), Target::Group(g) => before.group_of(*id) == Some(*g) };
            let several = before.slot.keys().filter(|id| its(id)).count() > 1;
            let good = file::outline(&back) == file::outline(&before) && if grew {
                true
            } else if several && kind.rules().tall_as_content && !side.is_side() {
                let q = back.place();
                same(of.rect(&q), r, 1.01) && placed.slots.iter().all(|(id, was)| its(id) || same(q.slot(*id), *was, 1.01))
            } else {
                near(&back, &before, 1.01 + gaps)
            };
            if !good {
                return Err(fail(format!("joined again it is not what it was: {}", file::write(&back)), &s));
            }
        }
        if n % 9 == 0 {
            if let Some(e) = looks(&s, &after, &mut rng, &mut c) {
                return Err(fail(e, &s));
            }
        }
        if n % 7 == 0 {
            c.read_again += 1;
            let mut again = file::read(kind, s.w, &file::write(&s)).map_err(|e| fail(format!("read again: {e}"), &s))?;
            if kind == Kind::FullWindow {
                again.set_size(s.w, s.h); // a file has the size to which it goes back, and the screen gives the other
            }
            if !near(&again, &s, 0.01) {
                return Err(fail(format!("read again it is {}", file::write(&again)), &s));
            }
            if kind.rules().lines {
                // The same with a slot that holds panes, as files had it until 2026-12-26.
                if let Some((old, want)) = older(&file::write(&s)) {
                    c.older_files += 1;
                    let (a, b) = (file::read(kind, s.w, &old), file::read(kind, s.w, &want));
                    let same = matches!((&a, &b), (Ok(a), Ok(b)) if a.pane.len() == b.pane.len() && near(a, b, 6.01));
                    if !same {
                        return Err(fail(format!("an older file {old} is read as {:?}", a.map(|a| file::write(&a))), &s));
                    }
                }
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
    }
    Ok(c)
}

fn same(a: Rect, b: Rect, by: f32) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(p, q)| (p - q).abs() < by)
}

/// Turns panes on top of each other into a column, one slot of which holds the panes that lie side by side: how a file
/// had it before. Gives also what it has to be read as.
fn older(v: &serde_json::Value) -> Option<(serde_json::Value, serde_json::Value)> {
    let list = v.get("stacked")?.as_array()?;
    let plain = |v: &serde_json::Value| !["beside", "stacked", "row", "column", "box"].iter().any(|w| v.get(*w).is_some());
    let inner = list.iter().position(|v| v.get("beside").is_some() && v.get("box").is_none())?;
    if list.iter().enumerate().any(|(n, v)| n != inner && !plain(v)) {
        return None;
    }
    let mut old = v.clone();
    old.as_object_mut()?.remove("stacked");
    old["column"] = list.clone().into();
    // The single ones before it are one pane now, and those after it too.
    let part = |l: &[serde_json::Value]| match l { [] => None, [one] => Some(one.clone()), _ => Some(serde_json::json!({ "column": l })) };
    let want: Vec<serde_json::Value> = part(&list[..inner]).into_iter().chain([list[inner].clone()]).chain(part(&list[inner + 1..])).collect();
    let mut new = v.clone();
    new["stacked"] = want.into();
    Some((old, new))
}

/// The same slots with the same content at the same places, up to rounding, and the same boxes in the same order.
fn near(a: &Surface, b: &Surface, by: f32) -> bool {
    if file::outline(a) != file::outline(b) {
        return false;
    }
    let (a, mut b) = (file::seen(a), file::seen(b));
    a.len() == b.len() && a.iter().all(|x| {
        let twin = b.iter().position(|y| x.1 == y.1 && same(x.0, y.0, by));
        twin.map(|n| b.swap_remove(n)).is_some()
    })
}

pub fn all(steps: usize, seeds: std::ops::Range<u64>) -> bool {
    let mut good = true;
    std::thread::scope(|scope| {
        let jobs: Vec<_> = KINDS.iter().map(|k| (*k, seeds.clone().map(|seed| scope.spawn(move || run(*k, steps, seed))).collect::<Vec<_>>())).collect();
        for (kind, list) in jobs {
            let mut sum = Count::default();
            for job in list {
                match job.join().unwrap() {
                    Ok(c) => {
                        sum.done += c.done;
                        c.refused.into_iter().for_each(|(k, n)| *sum.refused.entry(k).or_default() += n);
                        sum.most_slots = sum.most_slots.max(c.most_slots);
                        sum.most_panes = sum.most_panes.max(c.most_panes);
                        sum.added_outward += c.added_outward;
                        sum.split_and_joined += c.split_and_joined;
                        sum.panes_divided += c.panes_divided;
                        sum.grew += c.grew;
                        sum.read_again += c.read_again;
                        sum.older_files += c.older_files;
                        sum.lines_lost += c.lines_lost;
                        sum.most_boxes = sum.most_boxes.max(c.most_boxes);
                        sum.deepest_level = sum.deepest_level.max(c.deepest_level);
                        sum.parents_kept += c.parents_kept;
                        sum.looks += c.looks;
                        sum.bullets += c.bullets;
                        sum.most_at_once = sum.most_at_once.max(c.most_at_once);
                        sum.off_center += c.off_center;
                        sum.left_out += c.left_out;
                        sum.quiet += c.quiet;
                        sum.widest = sum.widest.max(c.widest);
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
