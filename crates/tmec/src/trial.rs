//! Trials with random hands: hundreds of thousands of steps, and after each one, is everything as it should be?

use crate::file;
use crate::grips::{BULLET, Does, Focus, GAP, Grip, HIT, Hand, Handle, Mouse, Scope, aim, bullets, close, edge_menu, handles, offers, overlap, pick, press};
use crate::surface::{At, Clip, Groups, Holds, Id, KINDS, Kind, No, Op, Placed, Sizing, Surface, Target};
use fastrand::Rng;
use std::collections::BTreeMap;
use std::sync::Arc;
use crate::geom::{Axis, Edge, Rect};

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

fn some_target(s: &Surface, rng: &mut Rng) -> Target {
    let on = some_focus(s, rng);
    *rng.choice(&[Target::Slot(on.slot), Target::Pane(on.pane), Target::Group(on.group)]).unwrap()
}

/// Something a hand could do right now. None of it may be refused.
fn any(s: &Surface, placed: &Placed, clip: Option<&Arc<Clip>>, rng: &mut Rng) -> Op {
    let size = |rng: &mut Rng| Op::Size { pane: *rng.choice(s.pane.keys()).unwrap(), sizing: if rng.bool() { Sizing::Fit } else { Sizing::Even } };
    // Kinds of grips are chosen first, so that the many of one kind don't crowd out the rest.
    let kind = rng.u32(0..13);
    if kind > 10 {
        let of = match clip {
            Some(clip) if kind == 12 => crate::grips::same_level(&some_focus(s, rng), clip),
            _ => some_target(s, rng),
        };
        return match clip {
            _ if !s.can_take(of) => size(rng),
            Some(clip) if kind == 12 => Op::Paste { into: of, clip: clip.clone() },
            _ => Op::TakeOut { of },
        };
    }
    if kind < 5 {
        let on = some_focus(s, rng);
        let level = rng.u32(0..3);
        let of = |t: &Target| match t { Target::Slot(_) => 0, Target::Pane(_) => 1, Target::Group(_) => 2 };
        let all = bullets(s, placed, &on, if rng.u32(0..6) > 0 { Scope::Pane } else { Scope::Box }, rng.u32(0..5) < 2, 1.0);
        let some: Vec<(Target, Edge, Op)> = all.iter().filter_map(|h| if let Grip::Bullet { of, side } = &h.grip { Some((*of, *side, h.click()?)) } else { None }).collect();
        let mine: Vec<_> = some.iter().filter(|(t, ..)| of(t) == level).cloned().collect();
        let Some((of, side, op)) = rng.choice(if mine.is_empty() { some } else { mine }) else { return size(rng) };
        if kind < 2 {
            return op;
        }
        // Dragged to a point in it, or for one between two slots in either.
        let r = of.rect(placed);
        let (x, y) = (r.x + rng.f32() * r.w, r.y + rng.f32() * r.h);
        let far = if rng.bool() { 0.0 } else { 1.0 };
        let (x, y) = if side.is_side() { (x + far * r.w, y) } else { (x, y + far * r.h) };
        let Some((of, side)) = aim(s, placed, of, side, x, y).or(aim(s, placed, of, side, r.center().0, r.center().1)) else { return size(rng) };
        return s.cut(placed, of, side, (rng.u32(0..5) > 0).then_some((x, y))).map_or_else(|| size(rng), |c| c.0);
    }
    if kind == 10 {
        // An outer border or a corner.
        if s.kind == Kind::FullWindow {
            return size(rng);
        }
        let by = |rng: &mut Rng| if rng.u32(0..3) == 0 { 0.0 } else { (rng.f32() - 0.4) * 300.0 };
        return Op::Resize { w: s.w + if s.kind.rules().groups == Groups::Boxes { 0.0 } else { by(rng) }, h: s.h + by(rng) };
    }
    let all = handles(s, placed, None);
    let of: Vec<&Handle> = all.iter().filter(|h| matches!((&h.grip, kind), (Grip::Offer { .. }, 5) | (Grip::Level { .. }, 6) | (Grip::Line(_), 7 | 8 | 9))).collect();
    let Some(h) = rng.choice(of) else { return size(rng) };
    match &h.grip {
        Grip::Line(l) if kind == 7 => Op::Move { at: l.at, path: l.path.clone(), index: l.index, by: (rng.f32() - 0.5) * 300.0 },
        Grip::Line(l) => {
            let menu = edge_menu(s, placed, l, 0.0, 0.0, 1.0);
            match rng.choice(menu.entries).unwrap().does {
                Does::Op(op) => op,
                Does::Nothing | Does::Copy { .. } => size(rng),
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
    match rng.u32(0..6) {
        0 | 1 => Op::Add { by: of, side },
        5 => Op::AddShort { by: of, side },
        2 => Op::Join { at: *rng.choice(&[At::Line(pane), At::Groups, At::Group(group)]).unwrap(), grow: rng.u64(0..12), into: rng.u64(0..12) },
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
    /// One took a piece of another, which kept the rest; or all of it.
    pub joined_a_piece: usize,
    pub joined_all: usize,
    /// Added along the longest edge, and how often that was longer than the side; and with vkc0 along the side alone.
    pub at_an_edge: usize,
    pub longer: usize,
    pub short: usize,
    pub no_room: usize,
    /// The same edge taken from its other side gave the same.
    pub same_from_there: usize,
    pub resized: usize,
    /// Cut, how often more than one got larger, and how often it stayed as an empty one. And the ways to fill the gap that
    /// were compared with the one taken.
    pub cuts: usize,
    /// A box or pane without room for two, whose new part came on top of its size.
    pub on_top: usize,
    pub more_than_one: usize,
    pub emptied: usize,
    pub other_ways: usize,
    /// Pasted, and how often that was refused, since it was too small. And pasted where it came from, which changes nothing.
    pub pasted: usize,
    pub too_small: usize,
    pub pasted_back: usize,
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
    /// Bullets that were clicked to see whether their sign is right, and how often a side where the surface can grow still
    /// had a ÷, since something that was stretched gave up its spare room.
    pub pluses: usize,
    pub divisions: usize,
    pub spare_taken: usize,
    /// The least that something got smaller by with a ÷, and the most with a plus, which is rounding.
    pub least_squeezed: Option<f32>,
    pub most_rounded: f32,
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
    // One of them is clicked: a ÷ if anything that is there gets smaller, and a plus if nothing does.
    let all = bullets(s, placed, &on, Scope::Box, rng.u32(0..3) == 0, 1.0);
    if let Some(h) = rng.choice(&all) {
        let Grip::Bullet { of, side } = h.grip else { unreachable!() };
        let mut next = s.clone();
        if let Err(e) = next.apply(&h.click().unwrap()) {
            return Some(format!("{:?} shows, and is refused: {e:?}", h.grip));
        }
        let now = next.place();
        // A pane that is taken apart is as many panes afterwards, which says nothing about its slots.
        let whole = |x: &&(Id, Rect)| s.pane[&x.0].line.leaves().iter().all(|slot| next.pane_of(*slot) == Some(x.0));
        let all = placed.slots.iter().map(|x| (x.1, now.slot(x.0))).chain(placed.panes.iter().filter(whole).map(|x| (x.1, now.pane(x.0)))).chain(placed.groups.iter().map(|x| (x.1, now.group(x.0))));
        // What gets wider can need fewer lines, and then it is lower without having been squeezed.
        let less = all.map(|(a, b)| if b.w > a.w + crate::surface::ROUNDING { 0.0 } else { (a.w - b.w).max(a.h - b.h) }).fold(0.0, f32::max);
        if h.squeezes { c.divisions += 1 } else { c.pluses += 1 }
        if (less > crate::surface::ROUNDING) != h.squeezes {
            return Some(format!("{:?} says that it squeezes: {}, and something gets smaller by {less}", h.grip, h.squeezes));
        }
        if h.squeezes {
            c.least_squeezed = Some(c.least_squeezed.map_or(less, |l| l.min(less)));
        } else {
            c.most_rounded = c.most_rounded.max(less);
        }
        if h.squeezes && s.kind.rules().grows.contains(&side) && !matches!(of, Target::Slot(_)) && !h.short {
            c.spare_taken += 1;
        }
    }
    for (scope, k) in [(Scope::Pane, 1.0), (Scope::Box, 1.0), (Scope::Pane, 0.3 + 0.7 * rng.f32())] {
        let all = bullets(s, placed, &on, scope, rng.u32(0..3) == 0, k);
        c.looks += 1;
        c.bullets += all.len();
        c.most_at_once = c.most_at_once.max(all.len());
        let size = BULLET / k;
        // Purple only on the active one.
        if let Some(h) = all.iter().find(|h| matches!(h.grip, Grip::Bullet { of: Target::Slot(slot), .. } if slot != on.slot)) {
            return Some(format!("{:?} shows, and {on:?} is active", h.grip));
        }
        for (n, h) in all.iter().enumerate() {
            let Grip::Bullet { of, side } = h.grip else { unreachable!() };
            if let Some(o) = all[n + 1..].iter().find(|o| close(&h.rect, &o.rect, GAP / k)) {
                return Some(format!("{:?} and {:?} are too close, {scope:?}, {k}", h.grip, o.grip));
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
                // At its middle it would be too close to another one, or would have been to its twin at the middle of that
                // one's edge: mint and blue at the same side, or the two purple ones across from each other, which both
                // give way.
                let middle = |h: &Handle| {
                    let Grip::Bullet { of, side } = h.grip else { unreachable!() };
                    let ((x, y), (cx, cy)) = (h.rect.center(), of.rect(placed).center());
                    if side.is_side() { Rect::new(h.rect.x, h.rect.y + cy - y, h.rect.w, h.rect.h) } else { Rect::new(h.rect.x + cx - x, h.rect.y, h.rect.w, h.rect.h) }
                };
                let twin = |o: &Handle| match (&o.grip, of) {
                    (Grip::Bullet { of: Target::Group(_), side: e }, Target::Pane(_)) | (Grip::Bullet { of: Target::Pane(_), side: e }, Target::Group(_)) => *e == side,
                    (Grip::Bullet { of: Target::Slot(_), side: e }, Target::Slot(_)) => *e == side.opposite(),
                    _ => false,
                };
                let there = |o: &Handle| close(&middle(h), &o.rect, GAP / k) || twin(o) && close(&middle(h), &middle(o), GAP / k);
                // The twin may have found no place.
                let alone = matches!(of, Target::Slot(_)) && !all.iter().any(|o| twin(o)) && s.click(of, side.opposite(), h.short).is_some();
                if !alone && !all.iter().enumerate().any(|(m, o)| m != n && there(o)) {
                    return Some(format!("{:?} is {off} off the middle for nothing, {scope:?}, {k}", h.grip));
                }
            }
            // Its edge is the side, or a longer one that goes on from there.
            let (own, edge) = (crate::surface::span(r, crate::surface::turned(side.split_axis())), h.edge);
            if if h.short { edge != own } else { edge.0 > own.0 + 1.51 || edge.1 < own.1 - 1.51 } {
                return Some(format!("{:?} is at {own:?}, and its edge is {edge:?}, short: {}", h.grip, h.short));
            }
            // On the right side of the edge: that of a slot inside, others outside.
            let out = match side { Edge::Left => r.x - x, Edge::Right => x - r.right(), Edge::Top => r.y - y, Edge::Bottom => y - r.bottom() };
            let inside = matches!(of, Target::Slot(_)) || s.kind == Kind::FullWindow;
            if if inside { out > s.gap(At::Line(0)) } else { out < size / 2.0 } {
                return Some(format!("{:?} is {out} beyond its edge", h.grip));
            }
        }
        if k < 1.0 {
            let full = bullets(s, placed, &on, scope, false, 1.0).len();
            c.left_out += full.saturating_sub(all.len());
        } else if scope == Scope::Pane {
            let mut of = vec![Target::Slot(on.slot)];
            of.extend(if s.kind.rules().lines { Some(Target::Pane(on.pane)) } else { None });
            of.extend(if s.kind.rules().groups != Groups::One { Some(Target::Group(on.group)) } else { None });
            let there = |of: Target, side: Edge| all.iter().any(|h| h.grip == Grip::Bullet { of, side });
            if let Some((of, side)) = of.iter().flat_map(|of| Edge::ALL.map(|side| (*of, side))).find(|(of, side)| !there(*of, *side) && s.click(*of, *side, false).is_some()) {
                return Some(format!("{of:?} {side:?} could be clicked, and has no bullet"));
            }
        }
        debug_assert!(HIT > BULLET);
    }
    None
}

/// What has to be true after two were joined, something was added at an edge, or an outer border was dragged. `Err`
/// says what isn't.
fn moved(op: &Op, before: &Surface, placed: &Placed, s: &Surface, after: &Placed, c: &mut Count) -> Result<(), String> {
    let by_content = s.kind.rules().tall_as_content;
    // Rows that become one round their pixels together, which can add up to two. And where two edges nearly meet, they get
    // in line.
    let off = if let Op::Join { at, .. } = op { s.gap(*at) } else { 0.0 };
    let close = |a: f32, b: f32| (a - b).abs() <= 2.51 + off;
    // Heights follow the content where there is some.
    let still = |a: Rect, b: Rect| close(a.x, b.x) && close(a.w, b.w) && (by_content || close(a.y, b.y) && close(a.h, b.h));
    let held = |s: &Surface, but: &[Id]| { let mut all: Vec<String> = s.slot.iter().filter(|(id, _)| !but.contains(id)).filter_map(|(_, s)| if let Holds::Content(c) = &s.holds { Some(c.clone()) } else { None }).collect(); all.sort(); all };
    match op {
        Op::Join { at, grow, into } => {
            let taken = before.takes(*at, *grow, *into, placed).ok_or("nothing to take")?;
            let (was, now) = (placed.leaf(*at, *grow), after.leaf(*at, *grow));
            let want = crate::surface::around([was, taken].into_iter());
            // A row that is even or fit shares its width anew.
            let shared = matches!(at, At::Line(p) if before.pane[p].sizing != Sizing::Hand);
            if !shared && !still(want, now) {
                return Err(format!("it should be {want:?} and is {now:?}"));
            }
            let there = s.tree(*at).contains(*into);
            let rest = placed.leaf(*at, *into);
            if there == (same(taken, rest, 1.51)) {
                return Err(format!("{taken:?} was taken from {rest:?}, and the other one is there: {there}"));
            }
            let lost: Vec<Id> = if there { vec![] } else { before.slot.keys().filter(|id| !s.slot.contains_key(id)).copied().collect() };
            if held(before, &lost) != held(s, &[]) || (there && s.slot.len() < before.slot.len()) {
                return Err("something is lost".into());
            }
            for id in before.tree(*at).leaves().into_iter().filter(|id| id != grow && id != into) {
                let (a, b) = (placed.leaf(*at, id), after.leaf(*at, id));
                if !shared && !still(a, b) {
                    return Err(format!("{id} was at {a:?} and is at {b:?}"));
                }
            }
            if there {
                c.joined_a_piece += 1;
                let now = after.leaf(*at, *into);
                let side_by_side = (taken.x - was.x).abs() > (taken.y - was.y).abs();
                if if side_by_side { !close(now.x, rest.x) || !close(now.w, rest.w) || (!by_content && now.h >= rest.h) } else { now.w >= rest.w } {
                    return Err(format!("what is left of {rest:?} is {now:?}"));
                }
            } else {
                c.joined_all += 1;
            }
        }
        Op::AddShort { .. } => c.short += 1, // it is a split, and looked at as one
        Op::Add { by, side } if !(before.kind.rules().lines && matches!(by, Target::Slot(_))) => {
            c.at_an_edge += 1;
            let (at, id) = match by {
                Target::Group(g) => (At::Groups, *g),
                Target::Pane(p) => (At::Group(before.home(*p).unwrap()), *p),
                Target::Slot(slot) => (At::Group(before.group_of(*slot).unwrap()), before.pane_of(*slot).unwrap()),
            };
            let new = *s.tree(at).leaves().iter().find(|id| !before.tree(at).contains(**id)).ok_or("nothing new")?;
            let (axis, across) = (side.split_axis(), crate::surface::turned(side.split_axis()));
            let edge = before.added(*by, *side).map_err(|e| format!("{e:?}"))?.1;
            let own = crate::surface::span(placed.leaf(at, id), across);
            if edge.1 - edge.0 > own.1 - own.0 + 1.51 {
                c.longer += 1;
            }
            // It is beside the one whose bullet it is, on that side, and as long as the line that shows.
            let (a, n) = (crate::surface::span(after.leaf(at, id), axis), crate::surface::span(after.leaf(at, new), axis));
            let apart = if side.comes_first() { a.0 - n.1 } else { n.0 - a.1 };
            if !close(apart, s.gap(at)) {
                return Err(format!("it is {apart} away"));
            }
            let along = crate::surface::span(after.leaf(at, new), across);
            if (!by_content || !side.is_side()) && !(close(along.0, edge.0) && close(along.1, edge.1)) {
                return Err(format!("the edge is {edge:?}, and it goes {along:?}"));
            }
            let grows = before.kind.rules().grows.contains(side) && (by_content || at == At::Groups);
            if !grows && (s.w, by_content || s.h == before.h) != (before.w, true) {
                return Err("the surface has another size".into());
            }
            let most = before.longest(*by, *side, placed).ok_or("no edge")?;
            let whole = |e: (f32, f32)| close(e.0, most.0) && close(e.1, most.1);
            if !whole(edge) {
                c.no_room += 1; // a shorter one had to do
            } else if !by_content {
                // Taken from the other side, it is the same edge, and gives the same.
                let there = |r: Rect| { let (p, q) = (crate::surface::span(r, axis), crate::surface::span(placed.leaf(at, id), axis)); close(if side.comes_first() { q.0 - p.1 } else { p.0 - q.1 }, before.gap(at)) && { let e = crate::surface::span(r, across); e.1.min(own.1) - e.0.max(own.0) > 1.51 } };
                for other in before.tree(at).leaves().into_iter().filter(|x| there(placed.leaf(at, *x))) {
                    let by = if at == At::Groups { Target::Group(other) } else { Target::Slot(before.pane[&other].line.leaves()[0]) };
                    let (again, from) = before.added(by, side.opposite()).map_err(|e| format!("not from {other}: {e:?}"))?;
                    let q = again.place();
                    if !(close(from.0, edge.0) && close(from.1, edge.1)) {
                        return Err(format!("the edge is {edge:?}, and from {other} it is {from:?}"));
                    }
                    if let Some((id, r)) = after.slots.iter().find(|(id, r)| !same(*r, q.slot(*id), 2.51)) {
                        return Err(format!("from {other}, {id} is at {:?} and not at {r:?}", q.slot(*id)));
                    }
                    c.same_from_there += 1;
                }
            }
        }
        Op::TakeOut { of } => {
            c.cuts += 1;
            let its = |id: &Id| match of { Target::Slot(slot) => id == slot, Target::Pane(p) => before.pane_of(*id) == Some(*p), Target::Group(g) => before.group_of(*id) == Some(*g) };
            let lost: Vec<Id> = before.slot.keys().filter(|id| its(id)).copied().collect();
            if held(before, &lost) != held(s, &[]) {
                return Err("something else is lost".into());
            }
            if s.w != before.w {
                return Err("the surface has another width".into());
            }
            let left: Vec<Id> = lost.iter().filter(|id| s.slot.contains_key(id)).copied().collect();
            if !left.is_empty() {
                // It was the only one there.
                c.emptied += 1;
                let alone = match of { Target::Slot(slot) => before.group_of(*slot).is_some_and(|g| before.group[&g].panes.leaves().len() == 1) && before.pane[&before.pane_of(*slot).unwrap()].line.leaves().len() == 1, Target::Pane(p) => before.group[&before.home(*p).unwrap()].panes.leaves().len() == 1, Target::Group(_) => before.group.len() == 1 };
                return if alone && left.len() == 1 { Ok(()) } else { Err(format!("{left:?} are still there")) };
            }
            if let Some((id, a)) = placed.slots.iter().find(|(id, a)| !lost.contains(id) && after.slot(*id).w < a.w - 2.51) {
                return Err(format!("{id} was {} wide and is {}", a.w, after.slot(*id).w));
            }
            for (g, was) in before.groups.leaves().into_iter().map(|g| (g, before.parent(g))).filter(|(g, _)| s.group.contains_key(g)) {
                if was.is_some_and(|p| s.group.contains_key(&p)) && s.parent(g) != was {
                    return Err(format!("box {g} had the parent {was:?}, now {:?}", s.parent(g)));
                }
            }
            // Any one beside it could have taken all of its room: then no fewer would have got larger.
            let (at, id) = match of {
                Target::Slot(slot) if before.pane[&before.pane_of(*slot).unwrap()].line.leaves().len() > 1 => (At::Line(before.pane_of(*slot).unwrap()), *slot),
                Target::Slot(slot) => (At::Group(before.group_of(*slot).unwrap()), before.pane_of(*slot).unwrap()),
                Target::Pane(p) => (At::Group(before.home(*p).unwrap()), *p),
                Target::Group(g) => (At::Groups, *g),
            };
            let (larger, _) = before.differs(at, placed, s);
            c.more_than_one += (larger > 1) as usize;
            for grow in before.tree(at).leaves().into_iter().filter(|g| *g != id) {
                let Some(other) = before.after(&Op::Join { at, grow, into: id }).filter(|o| !o.tree(at).contains(id)) else { continue };
                // Boxes keep their order, since that is the order of the outline.
                let rest = |s: &Surface| s.tree(at).leaves().into_iter().filter(|x| *x != id).collect::<Vec<_>>();
                if at == At::Groups && rest(&other) != rest(before) {
                    continue;
                }
                c.other_ways += 1;
                let n = before.differs(at, placed, &other).0;
                if n < larger {
                    return Err(format!("{larger} got larger, and with {grow} in its place {n}: {}", file::write(&other)));
                }
            }
        }
        Op::Paste { into, clip } => {
            c.pasted += 1;
            let what = |s: &Surface, of: Target| { let mut all: Vec<(Rect, String)> = vec![]; let p = s.place(); for (id, r) in &p.slots { let on = Focus::on(s, *id).unwrap(); if [Target::Slot(on.slot), Target::Pane(on.pane), Target::Group(on.group)].contains(&of) { all.push((*r, format!("{:?} {}", s.slot[id].holds, if s.slot[id].holds == Holds::Nothing { 0 } else { s.slot[id].look }))); } } all.into_iter().map(|x| x.1).collect::<Vec<_>>() };
            if what(s, *into) != what(&clip.from, clip.of) {
                return Err(format!("{:?} was copied, and {:?} is there", what(&clip.from, clip.of), what(s, *into)));
            }
            if !close(into.rect(placed).w, into.rect(after).w) && !matches!(into, Target::Slot(_)) || s.w != before.w || file::outline(s).len() != file::outline(before).len() {
                return Err(format!("{:?} has become {:?}", into.rect(placed), into.rect(after)));
            }
            let pane = if let Target::Slot(slot) = into { before.pane_of(*slot) } else { None };
            for (id, a) in placed.slots.iter().filter(|(id, _)| s.slot.contains_key(id) && (pane.is_none() || before.pane_of(*id) != pane)) {
                let b = after.slot(*id);
                if !close(a.x, b.x) || !close(a.w, b.w) {
                    return Err(format!("{id} was at {a:?} and is at {b:?}"));
                }
            }
        }
        Op::Resize { w, h } => {
            c.resized += 1;
            let (a, b) = (s.w / before.w, s.h / before.h);
            if (*w - before.w) * (s.w - before.w) < -0.5 * (before.w - s.w).abs() || (!by_content && (*h - before.h) * (s.h - before.h) < 0.0) {
                return Err("it went the other way".into());
            }
            for (id, r) in &placed.slots {
                let q = after.slot(*id);
                // Gaps and bars keep their size, and the shares count from what is left.
                let slack = 3.0 + 40.0 * (a - 1.0).abs().max((b - 1.0).abs()) * (before.slot.len() as f32).sqrt();
                if (r.x * a - q.x).abs() > slack || (r.w * a - q.w).abs() > slack || (!by_content && ((r.y * b - q.y).abs() > slack || (r.h * b - q.h).abs() > slack)) {
                    return Err(format!("slot {id} isn't in proportion: {r:?} and {q:?}"));
                }
            }
            if by_content && s.w == before.w && *h > before.h + 1.0 && (s.h - h).abs() > 1.51 {
                return Err(format!("it should be {h} high and is {}", s.h));
            }
            if s.kind == Kind::Page {
                // Only the last row follows.
                let row = crate::surface::leaves(before.last_row());
                if let Some((g, r)) = placed.groups.iter().find(|(g, r)| !row.contains(g) && !same(after.group(*g), *r, 1.01)) {
                    return Err(format!("box {g} was at {r:?} and is at {:?}", after.group(*g)));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn smaller(s: &Surface, before: &Placed, after: &Placed) -> Option<String> {
    for (id, r) in &before.slots {
        let now = after.slot(*id);
        // A slot beside a taller one has room to spare, which a new pane may take. One pixel is rounding.
        // And a text that got wider may need fewer lines.
        let least = s.need(*id, now.w).map_or(r.h, |need| need.floor().min(r.h));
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
    let mut clip: Option<Arc<Clip>> = None;
    for n in 0..steps {
        if n % 60 == 0 || s.slot.len() > 60 {
            s = start(kind);
        }
        let placed = s.place();
        let silly = rng.u32(0..10) == 0;
        if clip.is_none() || rng.u32(0..8) == 0 {
            let of = some_target(&s, &mut rng);
            clip = s.can_take(of).then(|| Arc::new(Clip { of, from: s.clone(), cut: false })).or(clip);
        }
        let op = if silly { nonsense(&s, &mut rng) } else { any(&s, &placed, clip.as_ref(), &mut rng) };
        let before = s.clone();
        let fail = |what: String, s: &Surface| format!("{kind:?}, seed {seed}, step {n}, {op:?}: {what}\nbefore: {}\nafter: {}", file::write(&before), file::write(s));
        match s.apply(&op) {
            Err(why) => {
                if s != before {
                    return Err(fail(format!("refused ({why:?}), and yet something changed"), &s));
                }
                let small = matches!(op, Op::Paste { .. }) && why == No::TooSmall;
                c.too_small += small as usize;
                if !silly && !small && !matches!(op, Op::Size { .. }) {
                    return Err(fail(format!("it could be clicked, and was refused: {why:?}"), &s));
                }
                *c.refused.entry(match why { No::NotHere => "not here", No::Crossed => "crossed", No::TooMuchWouldGo => "too much would go", No::TooSmall => "too small", No::NoParent => "no parent", No::Gone => "gone" }).or_default() += 1;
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
        moved(&op, &before, &placed, &s, &after, &mut c).map_err(|e| fail(e, &s))?;
        if matches!(op, Op::Add { by: Target::Group(_), .. } | Op::AddShort { by: Target::Group(_), .. } | Op::Split { of: Target::Group(_), .. }) && kind.rules().groups == Groups::Boxes {
            c.parents_kept += 1;
            if let Some(g) = before.group.keys().find(|g| s.parent(**g) != before.parent(**g)) {
                return Err(fail(format!("box {g} had the parent {:?}, now {:?}", before.parent(*g), s.parent(*g)), &s));
            }
        }
        if let (Op::Split { of, side, .. }, true) = (&op, s.kind.rules().tall_as_content) {
            let (r, q) = (of.rect(&placed), of.rect(&after));
            if !side.is_side() && s.has(*of) && !matches!(of, Target::Slot(_)) && (r.h - q.h).abs() < 0.5 {
                c.on_top += 1;
                if before.squeezed_in(&placed, &s) {
                    return Err(fail(format!("{of:?} is as high as before, and something in it isn't"), &s));
                }
            }
        }
        if let Op::Split { of, side, .. } | Op::AddShort { by: of, side } = &op {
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
                Target::Slot(slot) => crate::surface::around([after.slot(*slot), after.slot(new_slot)].into_iter()),
                Target::Pane(p) => crate::surface::around([after.pane(*p), after.pane(s.pane_of(new_slot).unwrap())].into_iter()),
                Target::Group(g) => crate::surface::around([after.group(*g), after.group(s.group_of(new_slot).unwrap())].into_iter()),
            };
            // Side by side, a text can get taller and a picture lower, and the surface follows.
            let other = side.is_side() && (both.h - r.h).abs() > 1.01;
            // It only grows where it is too low for two.
            let grew = !side.is_side() && kind.rules().tall_as_content && before.heights(&placed, *of).is_none();
            // A picture that gets one pixel wider gets taller too, and moves what is below it, by two pixels at most. And of
            // several heights by content on top of each other, each can lose a part of a pixel.
            let lower = if kind.rules().tall_as_content { 2.01 } else { 1.01 };
            if grew {
                c.grew += 1;
            } else if !other && (both.h - r.h).abs() > 1.01 + gaps {
                return Err(fail(format!("it went from {r:?} to {both:?}, and there was room for two"), &s));
            } else if gaps == 0.0 && !other {
                if let Some((id, was)) = placed.slots.iter().find(|(id, q)| !overlap(q, &r) && !like(*q, after.slot(*id), 1.01, lower)) {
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
            let mut back = s.clone();
            back.apply(&Op::Join { at, grow: kept, into: new }).map_err(|e| fail(format!("the parts can't be joined again: {e:?}"), &s))?;
            c.split_and_joined += 1;
            // Several in one that gets lower give up what they can spare, so afterwards they share it in another way.
            let its = |id: &Id| match of { Target::Slot(slot) => id == slot, Target::Pane(p) => before.pane_of(*id) == Some(*p), Target::Group(g) => before.group_of(*id) == Some(*g) };
            let several = before.slot.keys().filter(|id| its(id)).count() > 1;
            // A text can need another line if it gets one pixel narrower.
            let lower = lower + if placed.slots.iter().any(|(id, r)| [r.w - 1.0, r.w + 1.0].iter().any(|w| matches!(&before.slot[id].holds, Holds::Content(c) if c == "text") && before.need(*id, *w) != before.need(*id, r.w))) { 21.0 } else { 0.0 };
            let good = file::outline(&back) == file::outline(&before) && if grew {
                true
            } else if several && kind.rules().tall_as_content && !side.is_side() {
                let q = back.place();
                like(of.rect(&q), r, 1.01, lower) && placed.slots.iter().all(|(id, was)| its(id) || like(q.slot(*id), *was, 1.01, lower))
            } else {
                near(&back, &before, 1.01 + gaps, lower + gaps)
            };
            if !good {
                let q = back.place();
                let off: Vec<_> = placed.slots.iter().map(|(id, was)| (id, *was, q.slot(*id))).filter(|(_, a, b)| !same(*a, *b, 1.01)).collect();
                return Err(fail(format!("joined again it is not what it was, {r:?} is now {:?}, and of the others {off:?}: {}", of.rect(&q), file::write(&back)), &s));
            }
        }
        if n % 9 == 0 {
            if let Some(e) = looks(&s, &after, &mut rng, &mut c) {
                return Err(fail(e, &s));
            }
        }
        if n % 11 == 0 {
            let of = some_target(&s, &mut rng);
            if s.can_take(of) {
                c.pasted_back += 1;
                let mut again = s.clone();
                again.apply(&Op::Paste { into: of, clip: Arc::new(Clip { of, from: s.clone(), cut: false }) }).map_err(|e| fail(format!("{of:?} can't be pasted where it is: {e:?}"), &s))?;
                again.check().map_err(|e| fail(format!("{of:?} pasted where it is: {e}"), &again))?;
                if !near(&again, &s, 0.01, 0.01) {
                    return Err(fail(format!("{of:?} pasted where it is, and it is {}", file::write(&again)), &s));
                }
            }
        }
        if n % 7 == 0 {
            c.read_again += 1;
            let mut again = file::read(kind, s.w, &file::write(&s)).map_err(|e| fail(format!("read again: {e}"), &s))?;
            if kind == Kind::FullWindow {
                again.set_size(s.w, s.h); // a file has the size to which it goes back, and the screen gives the other
            }
            if !near(&again, &s, 0.01, 0.01) {
                return Err(fail(format!("read again it is {}", file::write(&again)), &s));
            }
            if kind.rules().lines {
                // The same with a slot that holds panes, as files had it until 2026-12-26.
                if let Some((old, want)) = older(&file::write(&s)) {
                    c.older_files += 1;
                    let (a, b) = (file::read(kind, s.w, &old), file::read(kind, s.w, &want));
                    let same = matches!((&a, &b), (Ok(a), Ok(b)) if a.pane.len() == b.pane.len() && near(a, b, 6.01, 6.01));
                    if !same {
                        return Err(fail(format!("an older file {old} is read as {:?}", a.map(|a| file::write(&a))), &s));
                    }
                }
            }
            if matches!(kind, Kind::Page | Kind::IdexBox) {
                let lines = file::write_lines(&s);
                let again = file::read_lines(kind, s.w, &lines).map_err(|e| fail(format!("read again from lines: {e}"), &s))?;
                if !near(&again, &s, 0.01, 0.01) {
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
    like(a, b, by, by)
}

/// The same, with one limit for left and width and another one for top and height.
fn like(a: Rect, b: Rect, by: f32, lower: f32) -> bool {
    [(a.x, b.x), (a.w, b.w)].iter().all(|(p, q)| (p - q).abs() < by) && [(a.y, b.y), (a.h, b.h)].iter().all(|(p, q)| (p - q).abs() < lower)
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
fn near(a: &Surface, b: &Surface, by: f32, lower: f32) -> bool {
    if file::outline(a) != file::outline(b) {
        return false;
    }
    let (a, mut b) = (file::seen(a), file::seen(b));
    a.len() == b.len() && a.iter().all(|x| {
        let twin = b.iter().position(|y| x.1 == y.1 && like(x.0, y.0, by, lower));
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
                        sum.joined_a_piece += c.joined_a_piece;
                        sum.joined_all += c.joined_all;
                        sum.at_an_edge += c.at_an_edge;
                        sum.longer += c.longer;
                        sum.short += c.short;
                        sum.no_room += c.no_room;
                        sum.same_from_there += c.same_from_there;
                        sum.resized += c.resized;
                        sum.cuts += c.cuts;
                        sum.on_top += c.on_top;
                        sum.more_than_one += c.more_than_one;
                        sum.emptied += c.emptied;
                        sum.other_ways += c.other_ways;
                        sum.pasted += c.pasted;
                        sum.too_small += c.too_small;
                        sum.pasted_back += c.pasted_back;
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
                        sum.pluses += c.pluses;
                        sum.divisions += c.divisions;
                        sum.spare_taken += c.spare_taken;
                        sum.least_squeezed = [sum.least_squeezed, c.least_squeezed].into_iter().flatten().reduce(f32::min);
                        sum.most_rounded = sum.most_rounded.max(c.most_rounded);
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
            let op = any(&s, &placed, None, &mut rng);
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
            let op = any(&s, &placed, None, &mut rng);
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
