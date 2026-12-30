//! A pretend mouse on the three kinds of surface.

use super::*;
use tmec::grips::{BULLET, Does, GAP, HIT, Level, QUICK, STATIC, TAP, bullets, close, level};
use tmec::{At, Groups, axis_of};
use tmec::Rect;

fn slots(s: &Surface) -> usize {
    s.slot.len()
}

/// The middle of the first inner edge of that kind.
fn edge(s: &Surface, axis: Axis, f: impl Fn(&At) -> bool) -> (f32, f32) {
    s.place().lines.iter().find(|l| l.axis == axis && f(&l.at)).expect("an edge").rect.center()
}

const ALL: [Kind; 5] = tmec::KINDS;

/// All that the only slot of a surface can be divided as: slot, pane, box.
fn targets(s: &Surface) -> Vec<Target> {
    let slot = empty(s);
    let mut all = vec![Target::Slot(slot)];
    if s.kind.rules().lines {
        all.push(pane(s, slot));
    }
    if s.kind.rules().groups != Groups::One {
        all.push(Target::Group(s.group_of(slot).unwrap()));
    }
    all
}

/// The panes of a box from left to right and top to bottom, and how many slots each has.
fn panes(s: &Surface, group: Id) -> Vec<(Id, usize)> {
    s.group[&group].panes.leaves().into_iter().map(|p| (p, s.pane[&p].line.leaves().len())).collect()
}

fn holds(s: &Surface, slot: Id) -> &str {
    if let Holds::Content(c) = &s.slot[&slot].holds { c } else { "" }
}

/// The bullets that show now.
fn shown(q: &Script) -> Vec<(Target, Edge)> {
    q.d.hand.shows(&q.d.s, &q.d.s.place(), 1.0).into_iter().filter_map(|h| if let Grip::Bullet { of, side } = h.grip { Some((of, side)) } else { None }).collect()
}

fn beside(s: &mut Surface, slot: Id, side: Edge) {
    s.apply(&Op::Add { by: Target::Slot(slot), side }).unwrap();
}

// ----- only slots in panes -------------------------------------------------------------------------------------------

#[test]
fn the_examples_start_with_panes_beside_each_other() {
    let menu = a_menu();
    let all = panes(&menu, menu.groups.leaves()[0]);
    assert_eq!(all.iter().map(|p| p.1).collect::<Vec<_>>(), [1, 1, 1, 2, 3]);
    let what = |s: &Surface, p: Id| s.pane[&p].line.leaves().into_iter().map(|x| holds(s, x).to_string()).collect::<Vec<_>>();
    assert_eq!(what(&menu, all[0].0), ["category"]);
    assert_eq!(what(&menu, all[1].0), ["item"]);
    assert_eq!(what(&menu, all[2].0), ["item"]);
    assert_eq!(what(&menu, all[3].0), ["hotkey", ""]);
    let page = a_page();
    let order = page.groups.leaves();
    let trip = panes(&page, order[0]);
    assert_eq!(trip.iter().map(|p| p.1).collect::<Vec<_>>(), [1, 2, 1, 1]);
    assert_eq!(what(&page, trip[1].0), ["picture", "table"]);
    let go = panes(&page, order[5]);
    assert_eq!(go.iter().map(|p| p.1).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(what(&page, go[0].0), ["inner area"]);
    let placed = page.place();
    let [area, above, below] = [0, 1, 2].map(|n| placed.pane(go[n].0));
    assert!(area.right() < above.x && above.x == below.x && above.bottom() < below.y && area.y == above.y && area.bottom() == below.bottom(), "{area:?} {above:?} {below:?}");
    // "Contents" at the left can grow in all four directions.
    let mut q = Script::new(page);
    let slot = first(&q.d.s, "inner area");
    q.show(slot, (0.5, 0.5));
    for side in Edge::ALL {
        assert!(shown(&q).contains(&(Target::Slot(slot), side)), "{side:?}");
    }
}

#[test]
fn a_slot_that_is_split_across_its_line_divides_its_pane() {
    for kind in [Kind::Menu, Kind::Page, Kind::IdexBox] {
        for (line, across) in [(Edge::Right, Edge::Bottom), (Edge::Bottom, Edge::Right)] {
            for nth in 0..4 {
                let mut s = Surface::new(kind, 900.0, 0.0);
                let one = empty(&s);
                let group = s.groups.leaves()[0];
                for _ in 0..3 {
                    beside(&mut s, one, line);
                }
                let all = s.pane[&s.pane_of(one).unwrap()].line.leaves();
                // High enough for two.
                for slot in &all {
                    s.slot.get_mut(slot).unwrap().tall = 100.0;
                }
                s.freshen();
                let (was, slot) = (s.place(), all[nth]);
                split(&mut s, Target::Slot(slot), across);
                let mut want = vec![1, 1];
                if nth > 0 {
                    want.insert(0, nth);
                }
                if nth < 3 {
                    want.push(3 - nth);
                }
                let now = panes(&s, group);
                assert_eq!(now.iter().map(|p| p.1).collect::<Vec<_>>(), want, "{kind:?} {line:?} {nth}");
                s.check().unwrap();
                // Nothing else moves, up to the wider gaps between the panes of a menu.
                let gaps = 2.0 * (kind.rules().gaps[1] - kind.rules().gaps[2]);
                for other in all.iter().filter(|x| **x != slot) {
                    let (a, b) = (was.slot(*other), s.place().slot(*other));
                    assert!((a.x - b.x).abs().max((a.y - b.y).abs()) <= gaps + 1.0 && (a.w - b.w).abs().max((a.h - b.h).abs()) <= gaps + 1.0, "{kind:?} {line:?} {nth}: {a:?} {b:?}");
                }
            }
        }
    }
}

#[test]
fn an_older_file_with_panes_in_a_slot_opens_as_panes_beside_each_other() {
    let old = serde_json::json!({ "column": [
        { "holds": "category" },
        { "beside": [{ "holds": "item" }, { "row": [{ "holds": "item" }, { "stacked": [{}, { "holds": "hotkey" }] }] }] },
        { "holds": "hotkey" }, {}
    ] });
    let s = file::read(Kind::Menu, 230.0, &old).unwrap();
    s.check().unwrap();
    let all = panes(&s, s.groups.leaves()[0]);
    assert_eq!(all.iter().map(|p| p.1).collect::<Vec<_>>(), [1, 1, 1, 1, 1, 2], "one before it, four in it, and one with the two after it");
    let order: Vec<&str> = all.iter().flat_map(|p| s.pane[&p.0].line.leaves()).map(|x| holds(&s, x)).collect();
    assert_eq!(order, ["category", "item", "item", "", "hotkey", "hotkey", ""]);
    // Written again, it has no panes in slots any more.
    let again = file::write(&s);
    assert_eq!(file::seen(&file::read(Kind::Menu, 230.0, &again).unwrap()), file::seen(&s));
    assert!(again.get("stacked").is_some() && again.get("column").is_none(), "{again}");
}

// ----- bullets: what they do ------------------------------------------------------------------------------------------

#[test]
fn a_bullet_dragged_inwards_splits_what_it_belongs_to() {
    for kind in ALL {
        for n in 0..3 {
            for side in Edge::ALL {
                for ctrl in [false, true] {
                    let mut s = Surface::new(kind, 420.0, 300.0);
                    let one = empty(&s);
                    s.slot.get_mut(&one).unwrap().tall = if kind.rules().tall_as_content { 300.0 } else { 0.0 };
                    s.freshen();
                    let Some(of) = targets(&s).get(n).copied() else { continue };
                    let (was, r) = ((s.pane.len(), s.group.len()), of.rect(&s.place()));
                    let mut q = Script::new(s);
                    let to = q.pull(of, side, (0.4, 0.55));
                    q.ctrl = ctrl;
                    q.go(to.0, to.1, true, false);
                    q.drop();
                    assert_eq!(q.d.last, Some(Ok(())), "{kind:?} {of:?} {side:?}");
                    let s = &q.d.s;
                    assert_eq!(slots(s), 2);
                    let more = (s.pane.len() - was.0, s.group.len() - was.1);
                    assert_eq!(more, match of { Target::Group(_) => (1, 1), Target::Slot(_) if kind.rules().lines => (0, 0), _ => (1, 0) }, "{kind:?} {of:?}");
                    // The new part is empty, on the side of the bullet, and ends where the mouse was, or in the middle.
                    let placed = s.place();
                    let new = *s.slot.keys().find(|x| **x != one).unwrap();
                    assert_eq!(s.slot[&new].holds, Holds::Nothing);
                    let part = match of { Target::Slot(_) => placed.slot(new), Target::Pane(_) => placed.pane(s.pane_of(new).unwrap()), Target::Group(_) => placed.group(s.group_of(new).unwrap()) };
                    let to = if ctrl { r.center() } else { to };
                    let far = |r: Rect| r.distance_to(side, to.0, to.1);
                    let size = if side.is_side() { part.w } else { part.h };
                    assert!(on_side(part, side) == on_side(r, side) && (size - far(r)).abs() <= 9.0, "{kind:?} {of:?} {side:?} {ctrl}: {part:?} in {r:?}, the mouse at {to:?}");
                    assert!(!q.d.hand.bullets, "after that they are gone");
                }
            }
        }
    }
}

fn on_side(r: Rect, side: Edge) -> f32 {
    match side { Edge::Left => r.x, Edge::Right => r.right(), Edge::Top => r.y, Edge::Bottom => r.bottom() }
}

#[test]
fn a_click_on_a_bullet_adds_one_on_its_side() {
    for kind in ALL {
        for n in 0..3 {
            for side in Edge::ALL {
                let s = Surface::new(kind, 420.0, 300.0);
                let one = empty(&s);
                let Some(of) = targets(&s).get(n).copied() else { continue };
                let was = (s.w, s.h, s.pane.len(), s.group.len());
                let mut q = Script::new(s);
                q.add(of, side);
                assert_eq!(q.d.last, Some(Ok(())), "{kind:?} {of:?} {side:?}");
                let s = &q.d.s;
                let new = *s.slot.keys().find(|x| **x != one).unwrap();
                let more = (s.pane.len() - was.2, s.group.len() - was.3);
                assert_eq!(more, match of { Target::Group(_) => (1, 1), Target::Slot(_) if kind.rules().lines => (0, 0), _ => (1, 0) }, "{kind:?} {of:?}");
                let placed = s.place();
                let (a, b) = (placed.slot(one), placed.slot(new));
                let first = if side.is_side() { b.x < a.x } else { b.y < a.y };
                assert_eq!(first, side.comes_first());
                assert!(!q.d.hand.bullets, "after that they are gone");
                // Evenly sized slots; and where the surface can grow, nothing is squeezed.
                match of {
                    Target::Slot(_) => assert!((a.w - b.w).abs() <= 1.0, "{a:?} {b:?}"),
                    _ if kind.rules().grows.contains(&side) => assert!(s.w > was.0 || s.h > was.1),
                    _ => assert_eq!(s.w, was.0),
                }
            }
        }
    }
}

#[test]
fn every_pane_at_an_outer_edge_has_a_bullet_that_adds_along_all_of_it() {
    let mut menu = Surface::new(Kind::Menu, 300.0, 0.0);
    let of = pane(&menu, empty(&menu));
    split(&mut menu, of, Edge::Right);
    for (s, by) in [(menu.clone(), menu.group.values().next().unwrap().panes.leaves().into_iter().map(Target::Pane).collect::<Vec<_>>()), { let w = a_window(Kind::Window); let g = w.groups.leaves(); (w, g.into_iter().map(Target::Group).collect()) }] {
        for of in by {
            let was = s.place();
            let mut q = Script::new(s.clone());
            q.add(of, Edge::Bottom);
            let now = q.d.s.place();
            let new = *now.slots.iter().map(|(x, _)| x).find(|x| !s.slot.contains_key(x)).unwrap();
            assert_eq!(now.slot(new).w, s.w, "along the whole edge");
            assert!(q.d.s.h > s.h && q.d.s.w == s.w);
            assert!(was.slots.iter().all(|(x, r)| now.slot(*x) == *r), "and nothing is squeezed");
            // Dragged, it splits only its own.
            let mut q = Script::new(s.clone());
            q.pull(of, Edge::Right, (0.5, 0.5));
            q.drop();
            let (now, r) = (q.d.s.place(), of.rect(&was));
            let new = *now.slots.iter().map(|(x, _)| x).find(|x| !s.slot.contains_key(x)).unwrap();
            assert!(now.slot(new).x > r.x && now.slot(new).right() <= r.right() + 0.5, "{:?} in {r:?}", now.slot(new));
        }
    }
}

/// One at the left, and two on top of each other at the right: panes, inner areas or app areas. "A", "B" and "C".
fn one_and_two(kind: Kind, apps: bool) -> (Surface, [Target; 3]) {
    let mut s = Surface::new(kind, 900.0, 700.0);
    let of = |s: &Surface, slot: Id| if kind.rules().lines { pane(s, slot) } else if apps { Target::Group(s.group_of(slot).unwrap()) } else { Target::Slot(slot) };
    let a = empty(&s);
    let left = of(&s, a);
    split(&mut s, left, Edge::Right);
    let b = empty(&s);
    let upper = of(&s, b);
    split(&mut s, upper, Edge::Bottom);
    let c = empty(&s);
    let all = [a, b, c].map(|x| of(&s, x));
    s.check().unwrap();
    (s, all)
}

/// Clicks a bullet, with vkc0 held or not. Gives the surface, where all is, where the new one is, and the sign.
fn clicked(s: &Surface, of: Target, side: Edge, vkc0: bool) -> (Surface, tmec::Placed, Rect, char) {
    let mut q = Script::new(s.clone());
    q.vkc0 = vkc0;
    let slot = q.slot_in(of);
    q.find(slot, |g| *g == Grip::Bullet { of, side });
    let h = q.d.over.clone().unwrap();
    q.add(of, side);
    assert_eq!(q.d.last, Some(Ok(())));
    q.d.s.check().unwrap();
    let now = q.d.s.place();
    let new = *q.d.s.slot.keys().find(|x| !s.slot.contains_key(x)).unwrap();
    let r = match of {
        Target::Group(_) => now.group(q.d.s.group_of(new).unwrap()),
        _ => now.pane(q.d.s.pane_of(new).unwrap()),
    };
    // The line that shows before the click is as long as what comes. A height can follow from the content.
    let far = |e: (f32, f32)| e.1 - e.0;
    let long = if side.is_side() { r.h } else { r.w };
    assert!((far(h.edge) - long).abs() <= 1.0 || (side.is_side() && s.kind.rules().tall_as_content), "{of:?} {side:?} {vkc0}: {:?} {r:?}", h.edge);
    (q.d.s.clone(), now, r, if h.squeezes { '÷' } else { '+' })
}

const LEVELS: [(Kind, bool); 7] = [(Kind::Menu, false), (Kind::Page, false), (Kind::IdexBox, false), (Kind::Window, true), (Kind::Window, false), (Kind::FullWindow, true), (Kind::FullWindow, false)];

#[test]
fn a_bullet_takes_the_longest_edge_and_with_vkc0_its_own_side() {
    for (kind, apps) in LEVELS {
        let (s, [a, b, c]) = one_and_two(kind, apps);
        let was = s.place();
        let bar = if apps { 0.0 } else { kind.rules().bar };
        let grows = kind.rules().grows.contains(&Edge::Left) && (kind.rules().lines || apps);
        for of in [b, c] {
            // The left side of either is a part of the edge that A is at.
            let (next, now, new, sign) = clicked(&s, of, Edge::Left, false);
            assert!(a.rect(&now).right() < new.x && new.right() < b.rect(&now).x, "{kind:?}: it is between A and the two");
            assert!((new.h - (next.h - bar)).abs() <= 1.0, "{kind:?}: along all of it, {new:?}");
            assert_eq!(sign, if grows { '+' } else { '÷' });
            assert_eq!(next.w > s.w, grows);
            let gave = [a, b, c].map(|x| x.rect(&was).w - x.rect(&now).w);
            if grows {
                assert!(gave.iter().all(|g| g.abs() <= 1.0), "{kind:?}: {gave:?}");
            } else {
                assert!(gave[0] > 50.0 && gave.iter().all(|g| (g - gave[0]).abs() <= 1.01), "{kind:?}: all give the same, {gave:?}");
            }
            // With vkc0 it only goes along its own side, and nothing else changes.
            let (next, now, new, sign) = clicked(&s, of, Edge::Left, true);
            let r = of.rect(&was);
            assert!(new.x == r.x && new.y == r.y && new.h == r.h && of.rect(&now).right() == r.right() && (of.rect(&now).w - new.w).abs() <= 1.0, "{kind:?}: {new:?} in {r:?}");
            assert_eq!((sign, next.w, next.h), ('÷', s.w, s.h));
            assert!([a, b, c].iter().filter(|x| **x != of).all(|x| x.rect(&now) == x.rect(&was)));
        }
        // The right side of A is all of that edge, so it is the same with and without. And the same as from B and C.
        let from = [clicked(&s, a, Edge::Right, false), clicked(&s, a, Edge::Right, true), clicked(&s, b, Edge::Left, false), clicked(&s, c, Edge::Left, false)];
        assert!(from.iter().all(|x| x.1.slots == from[0].1.slots && x.3 == from[0].3), "{kind:?}");
        // At an outer side: all along it, or in the room of B alone.
        let (long, short) = (clicked(&s, b, Edge::Top, false), clicked(&s, b, Edge::Top, true));
        assert!(long.2.w == s.w && short.2.w == b.rect(&was).w && short.2.x == b.rect(&was).x);
        assert!(short.1.slots.iter().any(|x| x.1 == a.rect(&was)) || kind.rules().tall_as_content || apps);
    }
}

#[test]
fn what_is_in_a_row_makes_room_together() {
    // A, B over C, and D. The box is A.
    let mut s = Surface::new(Kind::Page, 816.0, 0.0);
    let a = Target::Group(newest(&s));
    s.apply(&Op::Add { by: a, side: Edge::Right }).unwrap();
    let b = Target::Group(newest(&s));
    s.apply(&Op::Add { by: b, side: Edge::Right }).unwrap();
    split(&mut s, b, Edge::Bottom);
    for vkc0 in [false, true] {
        let (_, now, new, sign) = clicked(&s, a, Edge::Right, vkc0);
        assert!(now.groups.iter().all(|g| (g.1.w - 198.0).abs() <= 1.0) && new.x > a.rect(&now).right() && new.right() < b.rect(&now).x && sign == '÷', "{:?}", now.groups);
    }
}

#[test]
fn above_tides_it_is_a_plus_and_with_vkc0_a_division() {
    let s = a_page();
    let was = s.place();
    let find = |title: &str| *s.group.iter().find(|g| g.1.title == title).unwrap().0;
    let [trip, costs, tides, boat, food] = ["Trip to the coast", "Costs", "Tides", "Boat", "Food"].map(find);
    let (next, now, new, sign) = clicked(&s, Target::Group(tides), Edge::Top, false);
    assert_eq!((sign, new.x, new.w), ('+', 0.0, s.w));
    assert!(new.y > now.group(trip).bottom() && new.bottom() < now.group(tides).y && next.h > s.h);
    assert_eq!(outline(&next), said(&[("1", 1), ("1.1", 2), ("1.2", 2), ("1.3", 2), ("1.4", 2), ("1.5", 2), ("2", 1)]));
    let (next, now, new, sign) = clicked(&s, Target::Group(tides), Edge::Top, true);
    let r = was.group(tides);
    assert_eq!((sign, new.x, new.w, new.y), ('÷', r.x, r.w, r.y));
    assert!(new.bottom() < now.group(tides).y && now.group(tides).bottom() < now.group(boat).y);
    assert!([costs, food].iter().all(|g| now.group(*g).x == was.group(*g).x && now.group(*g).w == was.group(*g).w && now.group(*g).y == was.group(*g).y));
    assert_eq!(outline(&next), said(&[("1", 1), ("1.1", 2), ("1.2", 2), ("1.3", 2), ("1.4", 2), ("1.5", 2), ("2", 1)]));
    // At the side of the page it is as tall as the largest box in that row, and not as the page. Beside a box that has a
    // row to itself, that is this box, and there is no smaller edge.
    let (_, now, new, _) = clicked(&s, Target::Group(trip), Edge::Right, false);
    assert!(new.y == 0.0 && new.bottom() == now.group(trip).bottom() && new.bottom() < now.group(costs).y);
    assert_eq!(s.clone().apply(&Op::AddShort { by: Target::Group(trip), side: Edge::Right }), Err(tmec::No::NotHere));
}

#[test]
fn at_the_side_of_a_page_a_new_box_is_as_tall_as_the_largest_one_in_the_row() {
    // "Costs", "Food", and "Tides" over "Boat" in a row, between two boxes that have a row each.
    let mut s = a_page();
    s.set_size(1100.0, 0.0);
    let find = |s: &Surface, title: &str| *s.group.iter().find(|g| g.1.title == title).unwrap().0;
    let of = Target::Group(find(&s, "Boat"));
    split(&mut s, of, Edge::Left);
    let [trip, costs, tides, boat, pack] = ["Trip to the coast", "Costs", "Tides", "Boat", "Before we go"].map(|n| find(&s, n));
    let row = |p: &tmec::Placed| (p.group(costs).y, p.group(costs).h);
    for (by, side) in [(costs, Edge::Left), (tides, Edge::Right), (boat, Edge::Right)] {
        let (next, now, new, sign) = clicked(&s, Target::Group(by), side, false);
        assert_eq!(((new.y, new.h), sign), (row(&now), '÷'), "{by} {side:?}");
        assert!(now.group(trip).w == s.w && now.group(pack).w == s.w && next.w == s.w);
        assert_eq!(new.x == 0.0, side == Edge::Left);
    }
    // With vkc0, only as tall as the one.
    let (_, now, new, _) = clicked(&s, Target::Group(tides), Edge::Right, true);
    assert!((new.y, new.h) == (now.group(tides).y, now.group(tides).h) && new.h < row(&now).1 / 1.5);
}

/// Four in two rows of two, or in two columns of two, which looks the same.
fn four(kind: Kind, apps: bool, rows: bool) -> (Surface, [Target; 4]) {
    let mut s = Surface::new(kind, 900.0, 700.0);
    let of = |s: &Surface, slot: Id| if kind.rules().lines { pane(s, slot) } else if apps { Target::Group(s.group_of(slot).unwrap()) } else { Target::Slot(slot) };
    let one = empty(&s);
    let (first, then) = if rows { (Edge::Bottom, Edge::Right) } else { (Edge::Right, Edge::Bottom) };
    let at = of(&s, one);
    split(&mut s, at, first);
    let other = empty(&s);
    let (at, to) = (of(&s, one), of(&s, other));
    split(&mut s, at, then);
    split(&mut s, to, then);
    let mut slots = s.place().slots;
    slots.sort_by(|a, b| (a.1.y, a.1.x).partial_cmp(&(b.1.y, b.1.x)).unwrap());
    let all: Vec<Target> = slots.iter().map(|x| of(&s, x.0)).collect();
    (s, all.try_into().unwrap())
}

#[test]
fn an_edge_that_goes_on_in_the_next_row_is_one_however_it_came_about() {
    for (kind, apps) in LEVELS {
        let mut looks = vec![];
        for rows in [true, false] {
            let (s, all) = four(kind, apps, rows);
            let was = s.place();
            let bar = if apps { 0.0 } else { kind.rules().bar };
            for (n, of) in all.into_iter().enumerate() {
                for (side, vertical) in [(if n % 2 == 0 { Edge::Right } else { Edge::Left }, true), (if n < 2 { Edge::Bottom } else { Edge::Top }, false)] {
                    let (next, now, new, _) = clicked(&s, of, side, false);
                    let long = if vertical { (new.h, next.h - bar) } else { (new.w, next.w) };
                    assert!((long.0 - long.1).abs() <= 1.0, "{kind:?} {rows} {n} {side:?}: {new:?}");
                    // Two on each side of it, all still at their place in their row or column.
                    let r = all.map(|x| x.rect(&now));
                    let sides = if vertical { [[0, 2], [1, 3]] } else { [[0, 1], [2, 3]] };
                    assert!(sides[0].iter().all(|i| if vertical { r[*i].right() < new.x } else { r[*i].bottom() < new.y }) && sides[1].iter().all(|i| if vertical { r[*i].x > new.right() } else { r[*i].y > new.bottom() }), "{kind:?} {rows} {n} {side:?}: {r:?} {new:?}");
                    looks.push((n, side, now.slots.iter().map(|x| x.1).collect::<Vec<_>>()));
                    let (_, now, new, sign) = clicked(&s, of, side, true);
                    if !kind.rules().tall_as_content {
                        assert!(sign == '÷' && of.rect(&was).contains_rect(&new) && all.iter().filter(|x| **x != of).all(|x| x.rect(&now) == x.rect(&was)));
                    }
                }
            }
        }
        // What was split first makes no difference.
        let half = looks.len() / 2;
        for (a, b) in looks[..half].iter().zip(&looks[half..]) {
            assert_eq!((a.0, a.1), (b.0, b.1));
            let sorted = |v: &[Rect]| { let mut v = v.to_vec(); v.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap()); v };
            assert!(sorted(&a.2).iter().zip(sorted(&b.2)).all(|(p, q)| (p.x - q.x).abs() <= 2.0 && (p.y - q.y).abs() <= 2.0 && (p.w - q.w).abs() <= 2.0 && (p.h - q.h).abs() <= 2.0), "{kind:?} {:?}: {:?} {:?}", a.1, a.2, b.2);
        }
    }
    // Boxes are read row by row, so there no edge goes on into the next row.
    let mut s = Surface::new(Kind::Page, 816.0, 0.0);
    let one = Target::Group(newest(&s));
    split(&mut s, one, Edge::Bottom);
    let two = Target::Group(newest(&s));
    split(&mut s, one, Edge::Right);
    split(&mut s, two, Edge::Right);
    let (_, now, new, _) = clicked(&s, one, Edge::Right, false);
    assert!(new.y == 0.0 && new.bottom() == one.rect(&now).bottom() && new.bottom() < two.rect(&now).y);
}

#[test]
fn in_a_maximized_window_the_existing_areas_make_room() {
    let s = a_window(Kind::FullWindow);
    let app = Target::Group(newest(&s));
    let mut q = Script::new(s.clone());
    q.add(app, Edge::Bottom);
    let now = q.d.s.place();
    assert_eq!((q.d.s.w, q.d.s.h), (s.w, s.h));
    assert_eq!(now.group(newest(&q.d.s)).w, s.w);
    assert!(now.groups.iter().all(|g| g.1.h < s.h));
}

#[test]
fn a_box_can_be_added_at_either_side_of_before_we_go() {
    for side in [Edge::Left, Edge::Right] {
        let mut q = Script::new(a_page());
        let go = *q.d.s.groups.leaves().last().unwrap();
        q.add(Target::Group(go), side);
        assert_eq!(q.d.last, Some(Ok(())));
        let (s, placed) = (&q.d.s, q.d.s.place());
        let new = *s.group.keys().max().unwrap();
        let (a, b) = (placed.group(go), placed.group(new));
        assert!(a.w == b.w && a.y == b.y && (b.x < a.x) == (side == Edge::Left), "{a:?} {b:?}");
        s.check().unwrap();
        // And again beside that one, as long as boxes have their least width. What can't be done isn't offered.
        while shown_for(&mut q, Target::Group(go)).contains(&side) {
            q.add(Target::Group(go), side);
            assert_eq!(q.d.last, Some(Ok(())));
        }
        assert!(q.d.s.place().groups.iter().all(|g| g.1.w >= q.d.s.kind.rules().narrowest - 1.0));
        assert!(q.d.s.group.len() >= 8, "{}", q.d.s.group.len());
    }
}

/// The sides at which something has a bullet while the mouse is in the middle of its first slot.
fn shown_for(q: &mut Script, of: Target) -> Vec<Edge> {
    let slot = q.slot_in(of);
    q.show(slot, (0.5, 0.5));
    shown(q).into_iter().filter(|b| b.0 == of).map(|b| b.1).collect()
}

#[test]
fn what_would_not_work_is_not_offered() {
    // Too narrow for two boxes, but a box above or below has room.
    let mut q = Script::new(Surface::new(Kind::Page, 150.0, 0.0));
    let of = Target::Group(q.d.s.groups.leaves()[0]);
    let mut sides = shown_for(&mut q, of);
    sides.sort_by_key(|e| *e as usize);
    let mut want = [Edge::Top, Edge::Bottom];
    want.sort_by_key(|e| *e as usize);
    assert_eq!(sides, want);
}

// ----- bullets: how they look and where they are ----------------------------------------------------------------------

#[test]
fn bullets_sit_at_the_middle_of_their_edge_on_the_right_side_of_it() {
    assert_eq!((BULLET, HIT, GAP), (20.0, 26.0, 4.0));
    for s in [a_menu(), a_page(), a_window(Kind::Window)] {
        let placed = s.place();
        for (slot, _) in &placed.slots {
            let on = Focus::on(&s, *slot).unwrap();
            let all = bullets(&s, &placed, &on, Scope::Pane, false, 1.0);
            for h in &all {
                let Grip::Bullet { of, side } = h.grip else { unreachable!() };
                let (r, c) = (of.rect(&placed), h.rect.center());
                let out = match side { Edge::Left => r.x - c.0, Edge::Right => c.0 - r.right(), Edge::Top => r.y - c.1, Edge::Bottom => c.1 - r.bottom() };
                let along = if side.is_side() { c.1 - r.center().1 } else { c.0 - r.center().0 };
                assert_eq!((h.rect.w, h.hit.w), (20.0, 26.0));
                if level(s.kind, of) == Level::Slot {
                    assert!(of == Target::Slot(on.slot) && h.points == side.opposite() && out <= 4.5 && (out > 0.0 || out == -12.0 || h.round) && (h.round || out < 0.0), "{:?} {out}", h.grip);
                } else {
                    assert!(h.points == side && (out - 12.0).abs() < 0.01, "{:?} {out}", h.grip);
                }
                // Off the middle only where another one is.
                assert!(along.abs() < 0.6 || all.iter().any(|o| o.grip != h.grip && (o.rect.center().0 - c.0).hypot(o.rect.center().1 - c.1) < 34.0), "{:?} {along}", h.grip);
            }
            // The pane has one on each side, also where it has a neighbor.
            let of = if s.kind.rules().lines { Target::Pane(on.pane) } else { Target::Group(on.group) };
            for side in Edge::ALL {
                assert!(all.iter().any(|h| h.grip == Grip::Bullet { of, side }), "{:?} {of:?} {side:?}", s.kind);
            }
        }
    }
}

#[test]
fn blue_is_only_on_pages() {
    for kind in ALL {
        let s = Surface::new(kind, 500.0, 300.0);
        let on = Focus::on(&s, empty(&s)).unwrap();
        let mut levels: Vec<Level> = bullets(&s, &s.place(), &on, Scope::Pane, false, 1.0).iter().map(|h| if let Grip::Bullet { of, .. } = h.grip { level(kind, of) } else { unreachable!() }).collect();
        levels.sort();
        levels.dedup();
        assert_eq!(levels, if kind == Kind::Page { vec![Level::Pane, Level::Box, Level::Slot] } else { vec![Level::Pane, Level::Slot] }, "{kind:?}");
    }
}

#[test]
fn below_a_box_with_one_pane_mint_and_blue_sit_side_by_side() {
    let s = Surface::new(Kind::Page, 500.0, 0.0);
    let on = Focus::on(&s, empty(&s)).unwrap();
    let all = bullets(&s, &s.place(), &on, Scope::Pane, false, 1.0);
    let at = |of: Target| all.iter().find(|h| h.grip == Grip::Bullet { of, side: Edge::Bottom }).unwrap().rect;
    let (purple, mint, blue) = (at(Target::Slot(on.slot)), at(Target::Pane(on.pane)), at(Target::Group(on.group)));
    assert_eq!((mint.right(), blue.x, mint.y), (248.0, 252.0, blue.y));
    assert!(purple.center().0 == 250.0 && purple.bottom() + GAP == mint.y);
    // At a side the box has its heading too, so that its middle is higher.
    let at = |of: Target| all.iter().find(|h| h.grip == Grip::Bullet { of, side: Edge::Right }).unwrap().rect.center();
    let placed = s.place();
    // That isn't enough for both, so each gives way by the same.
    let (mint, blue, by) = (at(Target::Pane(on.pane)).1, at(Target::Group(on.group)).1, (BULLET + GAP - 15.0) / 2.0);
    assert_eq!((mint, blue), (placed.pane(on.pane).center().1 + by, placed.group(on.group).center().1 - by));
    // On a page that is shown at half its size they would meet there: mint above, blue below, unless blue is higher.
    let half = bullets(&s, &placed, &on, Scope::Pane, false, 0.5);
    for (n, a) in half.iter().enumerate() {
        assert!(half[n + 1..].iter().all(|b| !close(&a.rect, &b.rect, 2.0 * GAP)));
    }
}

/// The purple ones that show, and which of them are circles.
fn purple(s: &Surface, slot: Id) -> Vec<(Edge, bool)> {
    bullets(s, &s.place(), &Focus::on(s, slot).unwrap(), Scope::Pane, false, 1.0).into_iter().filter_map(|h| if let Grip::Bullet { of: Target::Slot(x), side } = h.grip { assert_eq!(x, slot); Some((side, h.round)) } else { None }).collect()
}

#[test]
fn a_slot_of_a_row_or_column_has_four_and_those_along_it_are_circles() {
    for kind in [Kind::Menu, Kind::Page, Kind::IdexBox] {
        for line in [Edge::Right, Edge::Bottom] {
            let mut s = Surface::new(kind, 600.0, 0.0);
            let one = empty(&s);
            assert_eq!(purple(&s, one), Edge::ALL.map(|e| (e, false)), "alone in its pane, it has no circle");
            beside(&mut s, one, line);
            beside(&mut s, one, line);
            for slot in s.pane.values().next().unwrap().line.leaves() {
                assert_eq!(purple(&s, slot), Edge::ALL.map(|e| (e, e.split_axis() == line.split_axis())), "{kind:?} {line:?}");
            }
        }
    }
    for kind in [Kind::Window, Kind::FullWindow] {
        let s = a_window(kind);
        for slot in s.slot.keys() {
            assert!(purple(&s, *slot).len() == 4 && purple(&s, *slot).iter().all(|p| !p.1), "an inner area is alone in its pane");
        }
    }
}

#[test]
fn a_circle_between_two_slots_splits_the_one_it_is_dragged_into() {
    let mut s = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&s);
    beside(&mut s, one, Edge::Right);
    beside(&mut s, one, Edge::Right);
    let row = s.pane.values().next().unwrap().line.leaves();
    // From either of the two slots, to either side of the edge between them.
    for (from, side) in [(0, Edge::Right), (1, Edge::Left)] {
        for which in [0, 1] {
            let mut q = Script::new(s.clone());
            q.pull(Target::Slot(row[from]), side, (0.5 + which as f32 - from as f32, 0.5));
            q.drop();
            let changed: Vec<usize> = (0..3).filter(|n| (q.d.s.place().slot(row[*n]).w - s.place().slot(row[*n]).w).abs() > 2.0).collect();
            assert_eq!((q.d.s.pane.values().next().unwrap().line.leaves().len(), changed), (4, vec![which]));
        }
    }
}

#[test]
fn a_bullet_across_the_row_divides_the_pane_and_its_line_is_mint() {
    for kind in [Kind::Menu, Kind::Page, Kind::IdexBox] {
        for (line, across) in [(Edge::Right, [Edge::Top, Edge::Bottom]), (Edge::Bottom, [Edge::Left, Edge::Right])] {
            for (nth, want) in [(0, 3), (1, 4), (2, 3)] {
                for side in across {
                    let mut s = Surface::new(kind, 600.0, 0.0);
                    let one = empty(&s);
                    beside(&mut s, one, line);
                    beside(&mut s, one, line);
                    let of = Target::Slot(s.pane.values().next().unwrap().line.leaves()[nth]);
                    let group = s.groups.leaves()[0];
                    // The slot itself and the new part, and what was before and after them.
                    let mut q = Script::new(s.clone());
                    q.pull(of, side, (0.5, 0.5));
                    let cut = q.d.hand.cut(&q.d.s, &q.d.s.place(), q.d.mouse.0, q.d.mouse.1, false).unwrap();
                    assert_eq!(look::new_level(&q.d.s, cut.of, cut.side), Level::Pane);
                    q.drop();
                    assert_eq!((q.d.last, panes(&q.d.s, group).len()), (Some(Ok(())), want), "{kind:?} {side:?} {nth}");
                    // A click does the same in the middle.
                    let mut q = Script::new(s);
                    q.add(of, side);
                    assert_eq!((q.d.last, panes(&q.d.s, group).len()), (Some(Ok(())), want), "{kind:?} {side:?} {nth}");
                    q.d.s.check().unwrap();
                }
            }
        }
    }
    // Along the row it stays purple.
    let s = a_page();
    let slot = Target::Slot(first(&s, "picture"));
    assert_eq!((look::new_level(&s, slot, Edge::Left), look::new_level(&s, slot, Edge::Top)), (Level::Slot, Level::Pane));
    let s = a_window(Kind::Window);
    assert!(Edge::ALL.iter().all(|e| look::new_level(&s, Target::Slot(first(&s, "Canvas")), *e) == Level::Slot));
}

#[test]
fn vkc0_changes_no_bullet_but_its_sign_and_its_edge() {
    let mut changed = [0, 0];
    for s in [a_menu(), a_page(), a_window(Kind::Window), a_window(Kind::FullWindow)] {
        let placed = s.place();
        for (slot, _) in &placed.slots {
            let on = Focus::on(&s, *slot).unwrap();
            let [long, short] = [false, true].map(|vkc0| bullets(&s, &placed, &on, Scope::Box, vkc0, 1.0));
            assert_eq!(long.len(), short.len());
            for (a, b) in long.iter().zip(&short) {
                assert_eq!((&a.grip, a.rect, a.points, a.round), (&b.grip, b.rect, b.points, b.round));
                assert!(!a.short && a.edge.0 <= b.edge.0 + 1.51 && a.edge.1 >= b.edge.1 - 1.51);
                // Ctrl is for dragging only, and slots have no edge but their own.
                assert!(!b.short || !(s.kind.rules().lines && matches!(b.grip, Grip::Bullet { of: Target::Slot(_), .. })));
                changed[0] += b.short as usize;
                changed[1] += (a.squeezes != b.squeezes) as usize;
            }
        }
    }
    assert!(changed[0] > 50 && changed[1] > 20, "{changed:?}");
    let mut q = Script::new(a_page());
    let slot = first(&q.d.s, "picture");
    q.show(slot, (0.5, 0.5));
    let look = |q: &Script| q.d.hand.shows(&q.d.s, &q.d.s.place(), 1.0).iter().map(|h| (h.rect, h.round, h.squeezes, h.edge)).collect::<Vec<_>>();
    let was = look(&q);
    q.ctrl = true;
    q.show(slot, (0.5, 0.5));
    assert_eq!(look(&q), was, "Ctrl does nothing to them any more");
}

#[test]
fn a_maximized_window_keeps_its_bullets_inside() {
    let s = a_window(Kind::FullWindow);
    let placed = s.place();
    let all = Rect::new(0.0, 0.0, s.w, s.h);
    for (slot, _) in &placed.slots {
        let on = Focus::on(&s, *slot).unwrap();
        for h in bullets(&s, &placed, &on, Scope::Pane, false, 1.0) {
            assert!(all.contains_rect(&h.rect), "{:?} {:?}", h.grip, h.rect);
        }
    }
    // The mint one keeps the middle, and purple gives way, also between the two app areas.
    let on = Focus::on(&s, first(&s, "Canvas")).unwrap();
    let list = bullets(&s, &placed, &on, Scope::Pane, false, 1.0);
    let at = |of: Target, side: Edge| list.iter().find(|h| h.grip == Grip::Bullet { of, side }).unwrap();
    let r = placed.group(on.group);
    for side in Edge::ALL {
        let (mint, purple) = (at(Target::Group(on.group), side), at(Target::Slot(on.slot), side));
        let ((x, y), (mx, my)) = (mint.rect.center(), r.center());
        assert_eq!((if side.is_side() { y == my } else { x == mx }, mint.points), (true, side.opposite()));
        assert!(!close(&mint.rect, &purple.rect, GAP) && r.contains_rect(&mint.rect) && r.contains_rect(&purple.rect), "{side:?}");
    }
    // In a window that isn't maximized, it is outside, on the side of the other app.
    let w = a_window(Kind::Window);
    let placed = w.place();
    let on = Focus::on(&w, first(&w, "Canvas")).unwrap();
    let list = bullets(&w, &placed, &on, Scope::Pane, false, 1.0);
    let left = list.iter().find(|h| h.grip == Grip::Bullet { of: Target::Group(on.group), side: Edge::Left }).unwrap();
    assert!(left.rect.right() < placed.group(on.group).x && left.points == Edge::Left);
    // And it goes back to what it was.
    let mut w = a_window(Kind::Window);
    let was = w.clone();
    w.maximize(900.0, 700.0);
    assert_eq!((w.kind, w.w, w.h), (Kind::FullWindow, 900.0, 700.0));
    w.check().unwrap();
    w.maximize(0.0, 0.0);
    assert_eq!((w.kind, w.place().slots), (was.kind, was.place().slots));
}

/// Hue aside: the value that a color picker reads.
fn value(c: egui::Color32) -> f32 {
    c.r().max(c.g()).max(c.b()) as f32 / 255.0 * 100.0
}

#[test]
fn borders_have_the_brightness_that_was_asked_for() {
    for c in [look::MINT_LINE, look::PURPLE_LINE, look::BLUE_LINE] {
        assert_eq!(value(c).round(), 66.0);
    }
    for kind in ALL {
        let (quiet, active) = (look::neutral(look::quiet(kind)), look::neutral(look::quiet(kind) + look::ACTIVE));
        assert!((value(active) - value(quiet) - 15.0).abs() < 0.5, "{kind:?}");
    }
    assert_eq!(look::REACH, 30.0);
    for (share, bright) in [(0.0, 1.0), (0.2, 0.5), (0.5, 0.2), (1.0, 0.0), (2.0, 0.0)] {
        assert!((look::falloff(look::REACH * share) - bright).abs() < 0.001, "{share}");
    }
}

// ----- when they show --------------------------------------------------------------------------------------------------

#[test]
fn a_tap_on_shift_is_quick_and_alone() {
    let tap = |list: &[(Key, f64)]| {
        let mut t = Tap::default();
        list.iter().filter(|(key, time)| t.step(*key, *time)).count()
    };
    assert_eq!(TAP, 0.35);
    assert_eq!(tap(&[(Key::Down, 0.0), (Key::Up, 0.1)]), 1);
    assert_eq!(tap(&[(Key::Down, 0.0), (Key::Up, 0.34)]), 1);
    assert_eq!(tap(&[(Key::Down, 0.0), (Key::Up, 0.36)]), 0, "held");
    assert_eq!(tap(&[(Key::Down, 0.0), (Key::Other, 0.05), (Key::Up, 0.1)]), 0, "a capital letter");
    assert_eq!(tap(&[(Key::Up, 0.1)]), 0);
    assert_eq!(tap(&[(Key::Down, 0.0), (Key::Up, 0.1), (Key::Down, 0.3), (Key::Up, 0.4)]), 2);
}

#[test]
fn the_mouse_can_move_during_a_tap_on_shift() {
    let mut h = window();
    let slot = first(&h.app.desks[1].s, "picture");
    let at = h.middle(1, slot);
    h.hover(at);
    let since = h.time;
    h.shift = true;
    for n in 0..2 {
        h.step(vec![egui::Event::PointerMoved(at + vec2(n as f32 * 30.0, 0.0))]);
    }
    h.shift = false;
    h.step(vec![]);
    assert!(h.app.bullets && h.time - since < TAP);
    // A click with Shift held is none.
    h.shift = true;
    h.press(at, true);
    h.press(at, false);
    h.shift = false;
    h.step(vec![]);
    assert!(h.app.bullets);
}

#[test]
fn the_mouse_alone_never_shows_a_bullet() {
    for s in [a_menu(), a_page(), a_window(Kind::Window), a_window(Kind::FullWindow)] {
        let (w, h) = (s.w, s.h);
        let mut q = Script::new(s);
        for n in 0..3000 {
            (q.ctrl, q.vkc0) = (n % 3 == 0, n % 5 == 0);
            q.hover((n * 37 % 1000) as f32 / 1000.0 * (w + 80.0) - 40.0, (n * 61 % 1009) as f32 / 1009.0 * (h + 80.0) - 40.0);
            assert_eq!(shown(&q), []);
        }
    }
}

#[test]
fn all_levels_show_at_once_and_follow_the_focus() {
    let mut q = Script::new(a_page());
    let picture = first(&q.d.s, "picture");
    q.show(picture, (0.5, 0.5));
    let of = |q: &Script| {
        let mut all: Vec<Target> = shown(q).into_iter().map(|b| b.0).collect();
        all.dedup();
        all
    };
    let on = Focus::on(&q.d.s, picture).unwrap();
    let all = of(&q);
    for of in [Target::Group(on.group), Target::Pane(on.pane), Target::Slot(picture)] {
        assert_eq!(shown(&q).iter().filter(|b| b.0 == of).count(), 4, "{of:?}");
    }
    assert_eq!(shown(&q).len(), 12, "and none of the other slot in the row");
    // Its neighbor has them when the mouse is there.
    let table = first(&q.d.s, "table");
    let (x, y) = q.d.s.place().slot(table).center();
    q.hover(x, y);
    assert!(all.contains(&Target::Slot(picture)) && of(&q).contains(&Target::Slot(table)) && !of(&q).contains(&Target::Slot(picture)));
    // Another box.
    let area = first(&q.d.s, "inner area");
    let (x, y) = q.d.s.place().slot(area).center();
    q.hover(x, y);
    assert!(of(&q).contains(&Target::Slot(area)) && !of(&q).contains(&Target::Slot(picture)));
    // Off the page, the last one stays.
    q.hover(-400.0, -400.0);
    assert!(of(&q).contains(&Target::Slot(area)));
    // On the way to a bullet of a pane, which is outside of it, the pane stays the active one.
    q.hover(x, y);
    let p = Target::Pane(q.d.s.pane_of(area).unwrap());
    let (bx, by) = q.find(area, |g| *g == Grip::Bullet { of: p, side: Edge::Right });
    for n in 0..=20 {
        let t = n as f32 / 20.0;
        q.hover(x + (bx - x) * t, y + (by - y) * t);
        assert!(of(&q).contains(&p));
    }
    // A click on something else puts the focus there, and leaves them on.
    let to = q.d.s.place().slot(first(&q.d.s, "picture")).center();
    q.click(to.0, to.1);
    assert!(q.d.hand.bullets && of(&q).contains(&Target::Slot(picture)));
}

#[test]
fn every_pane_of_the_box_can_show_its_bullets_too() {
    let mut q = Script::new(a_page());
    q.d.hand.scope = Scope::Box;
    let area = first(&q.d.s, "inner area");
    q.show(area, (0.5, 0.5));
    let group = q.d.s.group_of(area).unwrap();
    let all = shown(&q);
    for (p, _) in panes(&q.d.s, group) {
        assert!(all.iter().any(|b| b.0 == Target::Pane(p)));
    }
}

/// The signs that are drawn: how many pluses, and where each ÷ is, and whether its line is upright.
fn drawn(d: &Desk) -> (usize, Vec<(Pos2, bool)>) {
    let ctx = egui::Context::default();
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 1500.0))), ..Default::default() };
    let mut out = ctx.run_ui(raw, |ui| draw(&ui.ctx().layer_painter(egui::LayerId::background()), View { at: pos2(100.0, 100.0), k: 1.0 }, d, false));
    out.textures_delta.clear();
    let mut lines = 0;
    let mut dots: Vec<Pos2> = vec![];
    let mut middles: Vec<(Pos2, bool)> = vec![];
    for s in &out.shapes {
        match &s.shape {
            egui::Shape::Rect(r) if r.fill == look::BACK => {
                let (r, size, (long, wide)) = (r.rect, r.rect.size(), look::SIGN);
                if size == vec2(long, wide) || size == vec2(wide, long) {
                    lines += 1;
                    middles.push((r.center(), size.y == long));
                } else if size == egui::Vec2::splat(look::DOT.0) {
                    dots.push(r.center());
                } else {
                    continue;
                }
                // On whole pixels, so that no leg looks shorter than the others.
                assert!([r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|a| a.fract() == 0.0), "{r:?}");
            }
            _ => {}
        }
    }
    let all: Vec<(Pos2, bool)> = dots.chunks(2).map(|p| (p[0].lerp(p[1], 0.5), p[0].y == p[1].y)).collect();
    // The line of a ÷ goes between its dots.
    assert!(all.iter().all(|(at, upright)| { let m: Vec<_> = middles.iter().filter(|m| m.0.distance(*at) < 0.01).collect(); m.len() == 1 && m[0].1 == *upright }));
    ((lines - all.len()) / 2, all)
}

#[test]
fn a_sign_is_the_same_to_all_sides_on_every_screen() {
    // Also where a point isn't a whole number of pixels, and where a bullet lies between two of them.
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for off in [0.0, 0.3, 0.5] {
            let mut q = Script::new(a_page());
            let slot = first(&q.d.s, "picture");
            q.show(slot, (0.5, 0.4));
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(scale);
            let run = || ctx.run_ui(egui::RawInput::default(), |ui| draw(&ui.ctx().layer_painter(egui::LayerId::background()), View { at: pos2(100.0 + off, 100.0 + off), k: 1.0 }, &q.d, false));
            run().textures_delta.clear();
            let mut out = run();
            out.textures_delta.clear();
            assert_eq!(ctx.pixels_per_point(), scale);
            let parts: Vec<egui::Rect> = out.shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = &s.shape { (r.fill == look::BACK && r.rect.width().max(r.rect.height()) < 14.0).then_some(r.rect) } else { None }).collect();
            assert!(parts.len() > 16);
            for r in &parts {
                for a in [r.min.x, r.min.y, r.max.x, r.max.y] {
                    assert!((a * scale - (a * scale).round()).abs() < 0.01, "{scale} {off} {r:?}");
                }
            }
            // The two lines of a plus have the same middle.
            let across = parts.iter().filter(|a| a.width() > a.height() && parts.iter().any(|b| b.height() > b.width() && b.center().distance(a.center()) < 0.01)).count();
            assert!(across > 0, "{scale} {off}");
        }
    }
}

fn signs(d: &Desk) -> (usize, Vec<Pos2>) {
    let (plus, all) = drawn(d);
    (plus, all.into_iter().map(|x| x.0).collect())
}

#[test]
fn a_bullet_has_a_plus_only_if_nothing_there_gets_smaller() {
    let sign = |s: &Surface, slot: Id, vkc0: bool, of: Target, side: Edge| {
        let all = bullets(s, &s.place(), &Focus::on(s, slot).unwrap(), Scope::Pane, vkc0, 1.0);
        let h = all.iter().find(|h| h.grip == Grip::Bullet { of, side }).unwrap_or_else(|| panic!("{of:?} {side:?}"));
        if h.squeezes { '÷' } else { '+' }
    };
    let four = |s: &Surface, slot: Id, of: Target| [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom].map(|side| sign(s, slot, false, of, side)).iter().collect::<String>();
    // A menu grows on all sides. In its row the slots share the width, and in its column it gets taller.
    let s = a_menu();
    let hotkey = first(&s, "hotkey");
    assert_eq!(four(&s, hotkey, pane(&s, hotkey)), "++++");
    assert_eq!(four(&s, hotkey, Target::Slot(hotkey)), "÷÷++");
    let item = s.pane[&s.pane_of(first(&s, "automenu")).unwrap()].line.leaves()[1];
    assert_eq!(&four(&s, item, Target::Slot(item))[..4], "÷÷");
    // A page only grows down, so what comes beside something shares the width.
    let s = a_page();
    let picture = first(&s, "picture");
    let on = Focus::on(&s, picture).unwrap();
    assert_eq!(four(&s, picture, Target::Group(on.group)), "÷÷++");
    assert_eq!(four(&s, picture, Target::Pane(on.pane)), "÷÷++");
    // A window grows, and its inner areas share the room of their app. Maximized, all do.
    let s = a_window(Kind::Window);
    let canvas = first(&s, "Canvas");
    let app = Target::Group(s.group_of(canvas).unwrap());
    assert_eq!((four(&s, canvas, app), four(&s, canvas, Target::Slot(canvas))), ("++++".into(), "÷÷÷÷".into()));
    // With vkc0, only the one whose bullet it is makes room. Its left and right sides are all of the edge there.
    assert_eq!([Edge::Left, Edge::Right, Edge::Top, Edge::Bottom].map(|side| sign(&s, canvas, true, app, side)), ['+', '+', '÷', '÷']);
    let s = a_window(Kind::FullWindow);
    assert_eq!(four(&s, canvas, app), "÷÷÷÷");
    // What the handles say is what is drawn.
    for (s, slot) in [(a_menu(), hotkey), (a_page(), picture), (a_window(Kind::Window), canvas)] {
        let mut q = Script::new(s);
        q.show(slot, (0.5, 0.4));
        let all = q.d.hand.shows(&q.d.s, &q.d.s.place(), 1.0);
        let squeeze = all.iter().filter(|h| h.squeezes).count();
        let (plus, divide) = signs(&q.d);
        assert_eq!((plus, divide.len()), (all.iter().filter(|h| h.is_bullet()).count() - squeeze, squeeze));
        assert!(plus > 0 && squeeze > 0);
        // At the left and right, a ÷ stands upright.
        let turned: Vec<(Pos2, bool)> = drawn(&q.d).1;
        for h in all.iter().filter(|h| h.squeezes) {
            let Grip::Bullet { side, .. } = h.grip else { unreachable!() };
            let (x, y) = h.rect.center();
            assert!(turned.iter().any(|t| t.0.distance(pos2(100.0 + x, 100.0 + y)) < 0.72 && t.1 == side.is_side()), "{:?}", h.grip);
        }
    }
}

#[test]
fn the_bullet_that_is_dragged_stays_and_foresees_whether_something_gets_smaller() {
    let dragged = |q: &Script| q.d.hand.dragged(&q.d.s, &q.d.s.place(), q.d.mouse.0, q.d.mouse.1, false);
    let mut seen = [0, 0];
    for (s, what) in [(a_menu(), "hotkey"), (a_page(), "picture"), (a_window(Kind::Window), "Canvas")] {
        let slot = first(&s, what);
        let on = Focus::on(&s, slot).unwrap();
        for h in bullets(&s, &s.place(), &on, Scope::Pane, false, 1.0) {
            let Grip::Bullet { of, side } = h.grip else { unreachable!() };
            let mut q = Script::new(s.clone());
            let (x, y) = q.find(slot, |g| *g == h.grip);
            let before = signs(&q.d);
            // Pressed, and moved less than a drag: all are still there, with the sign that they had.
            q.go(x, y, true, false);
            q.go(x + 2.0, y, true, false);
            assert!(dragged(&q).is_none() && signs(&q.d) == before && before.0 + before.1.len() > 1);
            // Dragged inwards, only this one is left, where it was, and with the same sign wherever the mouse goes.
            let was = s.place();
            let r = of.rect(&was);
            let middle = r.center();
            let mut said = vec![];
            for to in [(x + (middle.0 - x) * 0.7, y + (middle.1 - y) * 0.7), middle, (r.x - 60.0, r.y - 60.0), middle] {
                q.go(to.0, to.1, true, false);
                let one = dragged(&q).unwrap();
                assert!(one.grip == h.grip && one.rect == h.rect);
                let (plus, divide) = signs(&q.d);
                assert_eq!((plus, divide.len()), if one.squeezes { (0, 1) } else { (1, 0) }, "{of:?} {side:?}");
                assert!(divide.iter().all(|at| at.distance(pos2(100.0 + x, 100.0 + y)) < 0.72) && drawn(&q.d).1.iter().all(|d| d.1 == side.is_side()));
                said.push(one.squeezes);
            }
            assert!(said.iter().all(|one| *one == said[0]), "{of:?} {side:?}: {said:?}");
            // Let go, it is gone too, and what it said is true.
            q.go(middle.0, middle.1, false, false);
            let done = q.d.last == Some(Ok(()));
            assert!(dragged(&q).is_none() && q.d.hand.bullets != done);
            assert!(!done || signs(&q.d) == (0, vec![]), "{of:?} {side:?}");
            let (now, least) = (q.d.s.place(), |a: Rect, b: Rect| (b.w - a.w).min(b.h - a.h));
            let less = was.slots.iter().map(|(id, a)| least(*a, now.slot(*id))).fold(least(r, of.rect(&now)), f32::min);
            assert_eq!(said[0], !done || less < -1.5, "{of:?} {side:?}: {less}");
            seen[said[0] as usize] += 1;
        }
    }
    assert!(seen.iter().all(|n| *n > 5), "{seen:?}");
}

#[test]
fn a_full_box_with_a_row_to_itself_keeps_its_size_when_a_bullet_is_dragged_into_it() {
    // Nothing in "Trip to the coast" has room to spare, so there is a plus, and a new box above or below it.
    let s = a_page();
    let was = s.place();
    let of = s.groups.leaves()[0];
    for side in [Edge::Top, Edge::Bottom] {
        let mut q = Script::new(s.clone());
        q.pull(Target::Group(of), side, (0.5, 0.5));
        assert_eq!((signs(&q.d).0, signs(&q.d).1.len()), (1, 0));
        q.drop();
        let now = q.d.s.place();
        assert_eq!((now.group(of).w, now.group(of).h), (was.group(of).w, was.group(of).h));
        assert_eq!(q.d.s.groups.leaves().len(), s.groups.leaves().len() + 1);
        assert!(was.slots.iter().all(|(id, r)| (now.slot(*id).w, now.slot(*id).h) == (r.w, r.h)));
        // Sideways, both share the width.
        let mut q = Script::new(s.clone());
        q.pull(Target::Group(of), if side == Edge::Top { Edge::Left } else { Edge::Right }, (0.5, 0.5));
        assert_eq!((signs(&q.d).0, signs(&q.d).1.len()), (0, 1));
    }
    // One with room to spare is divided.
    let food = *s.group.iter().find(|g| g.1.title == "Food").unwrap().0;
    let mut q = Script::new(s.clone());
    q.pull(Target::Group(food), Edge::Bottom, (0.5, 0.5));
    assert_eq!((signs(&q.d).0, signs(&q.d).1.len()), (0, 1));
    q.drop();
    assert!(q.d.s.place().group(food).h < was.group(food).h - 50.0);
}

#[test]
fn a_drag_starts_after_a_few_pixels_and_can_be_given_up() {
    let s = a_page();
    let slot = first(&s, "inner area");
    let of = Target::Slot(slot);
    let take = || {
        let mut q = Script::new(s.clone());
        let at = q.find(slot, |g| *g == Grip::Bullet { of, side: Edge::Left });
        q.go(at.0, at.1, true, false);
        (q, at)
    };
    // Within 4 pixels it is a click.
    let (mut q, (x, y)) = take();
    q.go(x + STATIC - 0.5, y, true, false);
    q.go(x + STATIC - 0.5, y, false, false);
    assert_eq!(q.d.last, Some(Ok(())));
    assert_eq!(slots(&q.d.s), slots(&s) + 1);
    let w = |q: &Script| q.d.s.pane[&q.d.s.pane_of(slot).unwrap()].line.leaves().into_iter().map(|x| q.d.s.place().slot(x).w).collect::<Vec<_>>();
    assert!((w(&q)[0] - w(&q)[1]).abs() <= 1.0, "evenly sized");
    // The right button, a drag out of it, and one back to the bullet: nothing happens, and the bullets stay.
    for way in 0..3 {
        let (mut q, (x, y)) = take();
        q.go(x + 60.0, y, true, false);
        assert!(q.d.hand.cut(&q.d.s, &q.d.s.place(), x + 60.0, y, false).is_some());
        let to = match way { 0 => { q.go(x + 60.0, y, true, true); (x + 60.0, y) } 1 => (x - 200.0, y), _ => (x + 1.0, y) };
        q.go(to.0, to.1, way > 0, false);
        q.go(to.0, to.1, false, false);
        assert_eq!(q.d.s, s, "{way}");
        assert!(q.d.hand.bullets && q.d.hand.held.is_none(), "{way}");
    }
}

#[test]
fn no_corner_reacts() {
    for s in [a_menu(), a_page(), a_window(Kind::Window)] {
        for (_, r) in &s.place().slots {
            for (x, y) in [(r.x + 3.0, r.y + 3.0), (r.right() - 3.0, r.y + 3.0), (r.x + 3.0, r.bottom() - 3.0), (r.right() - 3.0, r.bottom() - 3.0)] {
                let mut q = Script::new(s.clone());
                q.hover(x, y);
                if q.d.over.is_some() {
                    continue; // an inner edge ends there
                }
                q.go(x, y, true, false);
                q.go(r.center().0, r.center().1, true, false);
                q.go(r.center().0, r.center().1, false, false);
                assert_eq!(q.d.s, s);
            }
        }
    }
}

// ----- edges ---------------------------------------------------------------------------------------------------------------

#[test]
fn only_a_quick_right_click_in_place_opens_the_menu_of_an_edge() {
    for (seconds, moves, opens) in [(0.05, 0.0, true), (0.2, 3.0, true), (QUICK + 0.1, 0.0, false), (0.1, 12.0, false)] {
        for s in [a_page(), a_window(Kind::Window)] {
            let mut q = Script::new(s);
            let was = q.d.s.clone();
            let (x, y) = edge(&was, Axis::Vertical, |_| true);
            q.hover(x, y);
            q.go(x, y, false, true);
            q.time += seconds - 0.05;
            q.go(x + moves, y, false, moves > 5.0);
            if moves > 5.0 {
                q.go(x + moves, y, false, false);
            }
            assert_eq!(q.d.hand.menu.is_some(), opens, "{seconds} s, {moves} px");
            assert_eq!(q.d.s, was, "a drag with the right button pans, and leaves the edge alone");
        }
    }
}

#[test]
fn in_a_menu_a_right_drag_moves_the_edge_also_under_a_bullet() {
    let mut s = filled(Kind::Menu, 240.0, 0.0, &["item"]);
    let one = first(&s, "item");
    beside(&mut s, one, Edge::Right);
    let mut q = Script::new(s);
    // The bullet between the two slots lies right on the edge: the left button takes the bullet, the right one the edge.
    let (x, y) = q.find(one, |g| *g == Grip::Bullet { of: Target::Slot(one), side: Edge::Right });
    let before = q.d.s.place().slot(one).w;
    q.hover(x, y);
    q.go(x, y, false, true);
    q.go(x - 20.0, y, false, true);
    q.go(x - 40.0, y, false, true);
    q.go(x - 40.0, y, false, false);
    assert_eq!(slots(&q.d.s), 2);
    assert!((q.d.s.place().slot(one).w - (before - 40.0)).abs() < 1.5);
    q.click(q.d.s.place().slot(one).right() + 0.5, y);
    assert_eq!(slots(&q.d.s), 3);
}

#[test]
fn the_borders_of_a_menu_and_a_window_scale_all_of_it() {
    let proportions = |s: &Surface| s.place().slots.iter().map(|(_, r)| (r.x / s.w, r.w / s.w)).collect::<Vec<_>>();
    for s in [a_menu(), a_window(Kind::Window)] {
        // Grabbed at a side or a corner, and moved by 60 to the right and 40 down.
        for (at, w, h) in [((1.0, 0.8), 60.0, 0.0), ((0.0, 0.8), -60.0, 0.0), ((0.8, 1.0), 0.0, 40.0), ((0.8, 0.0), 0.0, -40.0), ((1.0, 1.0), 60.0, 40.0), ((0.0, 0.0), -60.0, -40.0), ((0.0, 1.0), -60.0, 40.0)] {
            let mut q = Script::new(s.clone());
            let (x, y) = (s.w * at.0 + 2.0, s.h * at.1 + 2.0);
            q.hover(x, y);
            assert!(matches!(q.d.over.as_ref().map(|o| &o.grip), Some(Grip::Border { .. })), "{:?} {at:?}: {:?}", s.kind, q.d.over);
            q.go(x, y, true, false);
            q.go(x + 60.0, y + 40.0, true, false);
            q.go(x + 60.0, y + 40.0, false, false);
            let now = &q.d.s;
            now.check().unwrap();
            assert_eq!(now.w, s.w + w, "{:?} {at:?}", s.kind);
            if s.kind == Kind::Window || h >= 0.0 {
                assert!((now.h - s.h - h).abs() <= 1.0, "{:?} {at:?}: {} and {}", s.kind, s.h, now.h);
            } else {
                assert_eq!(now.h, s.h, "the rows of the menu are as low as they can be");
            }
            assert!(proportions(&s).iter().zip(proportions(now)).all(|(a, b)| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02));
            assert_eq!(slots(now), slots(&s));
            assert_eq!(q.d.undo.len(), 1);
        }
    }
    // Every row of the menu gets taller in proportion.
    let mut s = a_menu();
    let was = s.place();
    s.apply(&Op::Resize { w: s.w, h: s.h * 1.5 }).unwrap();
    for (id, r) in &s.place().slots {
        assert!((r.h / was.slot(*id).h - 1.5).abs() < 0.12, "{r:?}");
    }
    // Not so small that nothing fits, and not at all while it is maximized.
    let mut w = a_window(Kind::Window);
    w.apply(&Op::Resize { w: 10.0, h: 10.0 }).unwrap();
    w.check().unwrap();
    assert!(w.place().slots.iter().all(|(_, r)| r.w >= 59.0 && r.h >= 59.0));
    let full = a_window(Kind::FullWindow);
    let mut q = Script::new(full.clone());
    q.hover(full.w - 1.0, full.h * 0.8);
    assert!(q.d.over.is_none());
}

#[test]
fn the_lower_border_of_the_last_boxes_scales_their_row() {
    // The row of "Costs", "Tides", "Boat" and "Food" is the last one here.
    let mut s = a_page();
    let order = s.groups.leaves();
    s.apply(&Op::Resize { w: s.w, h: s.h + 80.0 }).unwrap();
    assert!((s.place().group(order[5]).h - a_page().place().group(order[5]).h - 80.0).abs() <= 1.0, "a single box");
    let mut s = Surface::new(Kind::Page, 600.0, 0.0);
    let one = s.groups.leaves()[0];
    s.apply(&Op::Add { by: Target::Group(one), side: Edge::Bottom }).unwrap();
    let left = newest(&s);
    s.apply(&Op::Add { by: Target::Group(left), side: Edge::Right }).unwrap();
    let right = newest(&s);
    split(&mut s, Target::Group(right), Edge::Bottom);
    let low = newest(&s);
    let was = s.place();
    for from in [left, low] {
        let mut q = Script::new(s.clone());
        let r = was.group(from);
        let (x, y) = (r.x + r.w * 0.2, r.bottom() + 1.0);
        q.hover(x, y);
        assert_eq!(q.d.over.as_ref().map(|o| o.grip.clone()), Some(Grip::Border { x: None, y: Some(Edge::Bottom) }));
        q.go(x, y, true, false);
        q.go(x, y + 90.0, true, false);
        q.go(x, y + 90.0, false, false);
        let now = q.d.s.place();
        assert_eq!((q.d.s.h, now.group(one)), (s.h + 90.0, was.group(one)));
        assert!(now.group(left).h == was.group(left).h + 90.0 && now.group(low).bottom() == now.group(left).bottom());
        // The two on top of each other share it.
        let more = [right, low].map(|g| now.group(g).h - was.group(g).h);
        assert!(more[0] > 20.0 && more[1] > 20.0 && more[0] + more[1] == 90.0, "{more:?}");
    }
    // The other borders of a page stay where they are.
    let mut q = Script::new(s.clone());
    for (x, y) in [(1.0, 60.0), (s.w - 1.0, 60.0), (200.0, 0.5)] {
        q.hover(x, y);
        assert!(!matches!(q.d.over.as_ref().map(|o| &o.grip), Some(Grip::Border { .. })));
    }
}

#[test]
fn joined_with_a_longer_one_it_takes_only_the_piece_beside_it() {
    // In "Before we go", the picture is beside the upper part of the area at the left.
    let s = a_page();
    let group = *s.groups.leaves().last().unwrap();
    let was = s.place();
    let (area, picture) = (first(&s, "inner area"), panes(&s, group)[1].0);
    let line = was.lines.iter().find(|l| l.at == At::Group(group) && l.axis == Axis::Vertical).unwrap().rect;
    let menu = |q: &mut Script, name: &str| {
        let menu = q.d.hand.menu.clone().unwrap();
        let n = menu.entries.iter().position(|e| e.name == name).unwrap();
        let r = menu.rect(n);
        (menu.entries[n].clone(), r.x + 20.0, r.y + 10.0)
    };
    let mut q = Script::new(s.clone());
    q.right_click(line.center().0, was.pane(picture).center().1);
    let (entry, x, y) = menu(&mut q, "Join Left");
    let goes = entry.goes.unwrap();
    assert!(goes.h == was.pane(picture).h && goes.w == was.slot(area).w, "only that piece is red: {goes:?}");
    assert!(matches!(menu(&mut q, "Join Right").0.does, Does::Nothing), "the longer one can't");
    q.click(x, y);
    assert_eq!(q.d.last, Some(Ok(())));
    let now = q.d.s.place();
    q.d.s.check().unwrap();
    assert_eq!((q.d.s.slot.len(), q.d.s.pane.len()), (s.slot.len(), s.pane.len()), "nothing goes");
    let (p, a) = (now.pane(picture), now.slot(area));
    assert!(p.x == 0.0 && p.w == s.w && a.y > p.bottom() && a.w == was.slot(area).w, "{p:?} {a:?}");
    // In a menu: one of two items, up into the category that is as wide as both.
    let s = a_menu();
    let all: Vec<Id> = panes(&s, s.groups.leaves()[0]).iter().map(|p| p.0).collect();
    let at = At::Group(s.groups.leaves()[0]);
    let mut next = s.clone();
    next.apply(&Op::Join { at, grow: all[1], into: all[0] }).unwrap();
    let (a, b) = (next.place().pane(all[0]), next.place().pane(all[1]));
    assert!(b.y == 0.0 && a.y == 0.0 && a.x > b.right() && a.right() == s.w && b.h > a.h, "{a:?} {b:?}");
    // As long as the other one, it takes all of it.
    let mut next = s.clone();
    next.apply(&Op::Join { at, grow: all[1], into: all[2] }).unwrap();
    assert_eq!((next.pane.len(), next.place().pane(all[1]).w), (s.pane.len() - 1, s.w));
    assert!(next.place().panes.iter().all(|p| p.1.h == s.place().pane(p.0).h));
}

#[test]
fn joined_from_the_middle_the_other_one_keeps_the_larger_part() {
    // An app area at the left, and three inner areas in the one at the right; and the same with app areas.
    let mut s = Surface::new(Kind::Window, 900.0, 900.0);
    let one = s.groups.leaves()[0];
    let left = s.group[&one].panes.leaves()[0];
    let of = Target::Slot(s.pane[&left].line.leaves()[0]);
    split(&mut s, of, Edge::Right);
    let top = *s.pane.keys().max().unwrap();
    for new in [500.0, 200.0] {
        let slot = s.pane[&top].line.leaves()[0];
        s.apply(&Op::Split { of: Target::Slot(slot), side: Edge::Bottom, new }).unwrap();
    }
    let was = s.place();
    let middle = was.panes.iter().filter(|p| p.0 != left && p.0 != top).min_by(|a, b| a.1.y.total_cmp(&b.1.y)).unwrap().0;
    s.apply(&Op::Join { at: At::Group(one), grow: middle, into: left }).unwrap();
    s.check().unwrap();
    let now = s.place();
    let (m, l) = (now.pane(middle), now.pane(left));
    assert!(m.x == 0.0 && m.w == 900.0 && (m.y - was.pane(middle).y).abs() <= 1.0);
    let new = now.panes.iter().find(|p| was.panes.iter().all(|q| q.0 != p.0)).unwrap().1;
    assert!(l.h > new.h && l.w == new.w && l.x == 0.0 && (l.h + new.h + m.h + 2.0 * s.gap(At::Group(one)) - 876.0).abs() <= 1.0, "{l:?} {new:?}");
    assert_eq!(s.slot[&s.pane[&s.pane_of(*s.slot.keys().max().unwrap()).unwrap()].line.leaves()[0]].holds, Holds::Nothing);
}

#[test]
fn an_edge_dragged_there_and_back_is_where_it_was() {
    for s in [a_menu(), a_page(), a_window(Kind::Window)] {
        let was = s.place();
        let mut q = Script::new(s);
        let (x, y) = edge(&q.d.s, Axis::Vertical, |_| true);
        q.hover(x, y - 9.0);
        q.go(x, y - 9.0, true, false);
        for by in [10.0, 25.0, -30.0, 12.0] {
            q.go(x + by, y - 9.0, true, false);
        }
        assert_ne!(q.d.s.place().slots, was.slots);
        q.go(x, y - 9.0, true, false);
        q.go(x, y - 9.0, false, false);
        assert_eq!(q.d.s.place().slots, was.slots);
    }
}

#[test]
fn the_menu_of_an_edge_offers_what_works_there() {
    let names = |s: &Surface, (x, y): (f32, f32)| {
        let mut q = Script::new(s.clone());
        q.right_click(x, y);
        q.d.hand.menu.expect("a menu").entries.iter().map(|e| if matches!(e.does, Does::Nothing) { format!("({})", e.name) } else { e.name.to_string() }).collect::<Vec<_>>()
    };
    let mut row = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&row);
    beside(&mut row, one, Edge::Right);
    let at = edge(&row, Axis::Vertical, |_| true);
    assert_eq!(names(&row, (at.0, at.1 - 20.0)), ["Vertical Split", "Horizontal Split", "Join Right", "Join Left", "Swap"]);
    // One pane at the left, two at the right: those two can't both go.
    let mut bx = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&bx);
    let of = pane(&bx, one);
    split(&mut bx, of, Edge::Right);
    let of = pane(&bx, *bx.slot.keys().max().unwrap());
    split(&mut bx, of, Edge::Bottom);
    let at = edge(&bx, Axis::Vertical, |_| true);
    assert_eq!(names(&bx, (at.0, at.1 + 9.0)), ["Vertical Split", "Horizontal Split", "(Join Right)", "Join Left", "Swap"]);
    let w = a_window(Kind::Window);
    assert_eq!(names(&w, edge(&w, Axis::Vertical, |at| *at == At::Groups)), ["Vertical Split", "Horizontal Split", "Join Right", "Join Left", "Swap"]);
}

#[test]
fn a_cut_from_the_menu_waits_for_a_click_and_is_for_the_level_of_its_edge() {
    let was = a_window(Kind::Window);
    let canvas = first(&was, "Canvas");
    for (outer, axis) in [(true, Axis::Vertical), (false, Axis::Horizontal)] {
        let mut q = Script::new(was.clone());
        let (x, y) = edge(&was, axis, |at| (*at == At::Groups) == outer);
        for (cancel, more) in [(true, 0), (false, 1)] {
            q.right_click(x, y);
            let r = q.d.hand.menu.as_ref().unwrap().rect(1);
            q.click(r.x + 20.0, r.y + 10.0);
            assert!(matches!(q.d.hand.held, Some(Held::Cut { axis: Axis::Horizontal, .. })));
            let at = q.d.s.place().slot(canvas);
            q.hover(at.x + 50.0, at.y + at.h * 0.3);
            assert_eq!(slots(&q.d.s), slots(&was));
            if cancel {
                q.right_click(at.x + 50.0, at.y + at.h * 0.3);
            } else {
                q.click(at.x + 50.0, at.y + at.h * 0.3);
            }
            assert_eq!(slots(&q.d.s), slots(&was) + more);
            assert!(q.d.hand.held.is_none());
        }
        // From an edge between app areas it divides the app area, from one between inner areas the inner area.
        assert_eq!(q.d.s.group.len(), if outer { 3 } else { 2 });
        let (now, before) = (q.d.s.place().slot(canvas), was.place().slot(canvas));
        assert!((now.bottom() - (before.y + before.h * 0.3)).abs() < 5.0, "in a window the cut is where the click was: {now:?}");
    }
}

#[test]
fn the_menu_of_an_edge_still_divides_a_slot_across_its_line() {
    let mut s = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&s);
    beside(&mut s, one, Edge::Right);
    beside(&mut s, one, Edge::Right);
    let middle = s.pane.values().next().unwrap().line.leaves()[1];
    let mut q = Script::new(s);
    let (x, y) = edge(&q.d.s, Axis::Vertical, |_| true);
    q.right_click(x, y - 20.0);
    let r = q.d.hand.menu.as_ref().unwrap().rect(1);
    q.click(r.x + 20.0, r.y + 10.0);
    let (x, y) = q.d.s.place().slot(middle).center();
    q.click(x, y);
    let group = q.d.s.groups.leaves()[0];
    assert_eq!(panes(&q.d.s, group).iter().map(|p| p.1).collect::<Vec<_>>(), [1, 1, 1, 1]);
    let placed = q.d.s.place();
    let new = *q.d.s.slot.keys().max().unwrap();
    assert!(placed.slot(new).y > placed.slot(middle).y && placed.slot(new).x == placed.slot(middle).x);
    assert_eq!(axis_of(&q.d.s.group[&group].panes), Some(Axis::Vertical));
}

#[test]
fn joining_the_way_the_menu_says() {
    // "Join Right": the left one stays and grows to the right.
    let mut s = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&s);
    s.apply(&Op::Fill { slot: one, with: Some("text".into()) }).unwrap();
    split(&mut s, Target::Slot(one), Edge::Right);
    let two = empty(&s);
    s.apply(&Op::Fill { slot: two, with: Some("picture".into()) }).unwrap();
    for (name, left) in [("Join Right", "text"), ("Join Left", "picture")] {
        let mut q = Script::new(s.clone());
        let (x, y) = edge(&s, Axis::Vertical, |_| true);
        q.right_click(x, y);
        let menu = q.d.hand.menu.clone().unwrap();
        let n = menu.entries.iter().position(|e| e.name == name).unwrap();
        q.click(menu.rect(n).x + 30.0, menu.rect(n).y + 10.0);
        assert_eq!(slots(&q.d.s), 1);
        first(&q.d.s, left);
        assert_eq!(q.d.s.place().slots[0].1.w, 600.0);
    }
}

// ----- the boxes of a page ---------------------------------------------------------------------------------------------

/// Number, title or what is in it, and level of each box, in reading order.
// ----- copy, cut, paste and replace ----------------------------------------------------------------------------------

/// Opens the menu of what the mouse is on, in tiling mode, and gives its entries: in brackets what is greyed out.
fn asked(q: &mut Script, slot: Id) -> Vec<String> {
    q.show(slot, (0.3, 0.5));
    let (x, y) = q.d.mouse;
    q.right_click(x, y);
    q.d.hand.menu.as_ref().map_or(vec![], |m| m.entries.iter().map(|e| if matches!(e.does, Does::Nothing) { format!("({})", e.name) } else { e.name.to_string() }).collect())
}

/// Chooses an entry of the menu that is open, and gives what it says before the click.
fn choose(q: &mut Script, name: &str) -> Option<&'static str> {
    let menu = q.d.hand.menu.clone().expect("a menu");
    let n = menu.entries.iter().position(|e| e.name == name).expect(name);
    let (x, y) = menu.rect(n).center();
    q.click(x, y);
    menu.entries[n].says
}

fn centers(q: &Script) -> usize {
    q.d.hand.shows(&q.d.s, &q.d.s.place(), 1.0).iter().filter(|h| matches!(h.grip, Grip::Offer { .. } | Grip::More { .. })).count()
}

#[test]
fn in_tiling_mode_menus_and_boxes_have_no_center_buttons() {
    for kind in ALL {
        for (w, h) in [(700.0, 500.0), (90.0, 90.0)] {
            let mut q = Script::new(Surface::new(kind, w, h));
            let slot = empty(&q.d.s);
            let r = q.d.s.place().slot(slot);
            q.hover(r.center().0, r.center().1);
            assert!(centers(&q) > 0, "{kind:?} {w}");
            q.show(slot, (0.5, 0.5));
            if kind.rules().lines {
                assert_eq!(centers(&q), 0, "{kind:?} {w}");
            } else if w > 100.0 {
                assert!(centers(&q) > 0, "a window keeps them");
            }
        }
    }
}

#[test]
fn a_right_click_in_tiling_mode_asks_what_to_copy_or_cut() {
    let of = |last: &str| ["Copy Slot", "Copy Pane", "Copy *", "Cut Slot", "Cut Pane", "Cut *"].map(|n| n.replace('*', last)).to_vec();
    let mut q = Script::new(a_page());
    let picture = first(&q.d.s, "picture");
    assert_eq!(asked(&mut q, picture), of("Box"));
    // Not without tiling mode, not if it isn't quick and in place, and not in a window.
    let mut q = Script::new(a_page());
    let (x, y) = q.d.s.place().slot(picture).center();
    q.right_click(x, y);
    assert!(q.d.hand.menu.is_none());
    for (seconds, moves) in [(QUICK + 0.1, 0.0), (0.1, STATIC + 2.0)] {
        q.show(picture, (0.3, 0.5));
        let (x, y) = q.d.mouse;
        q.go(x, y, false, true);
        q.time += seconds - 0.05;
        q.go(x + moves, y, false, false);
        assert!(q.d.hand.menu.is_none(), "{seconds} s, {moves} px");
    }
    let mut q = Script::new(a_window(Kind::Window));
    let canvas = first(&q.d.s, "Canvas");
    assert!(asked(&mut q, canvas).is_empty());
    // A whole menu is left out here.
    let mut q = Script::new(a_menu());
    let item = first(&q.d.s, "hotkey");
    assert_eq!(asked(&mut q, item), ["Copy Slot", "Copy Pane", "(Copy Menu)", "Cut Slot", "Cut Pane", "(Cut Menu)"]);
    assert_eq!(choose(&mut q, "Copy Menu"), Some("Not in this demo."));
    assert!(q.d.hand.clip.is_none() && q.d.hand.bullets);
    // At an edge it is still the menu of that edge.
    let mut q = Script::new(a_page());
    q.show(picture, (0.5, 0.5));
    let (x, y) = edge(&q.d.s, Axis::Vertical, |at| matches!(at, At::Line(_)));
    q.right_click(x, y);
    assert_eq!(q.d.hand.menu.unwrap().entries[0].name, "Vertical Split");
}

#[test]
fn a_right_click_on_a_bullet_is_about_what_that_belongs_to() {
    let mut q = Script::new(a_page());
    let picture = first(&q.d.s, "picture");
    let of = pane(&q.d.s, picture);
    let (x, y) = q.find(picture, |g| *g == Grip::Bullet { of, side: Edge::Top });
    assert!(q.d.s.place().slot_at(x, y) != Some(picture));
    q.right_click(x, y);
    assert!(q.d.hand.menu.as_ref().unwrap().entries.iter().any(|e| matches!(e.does, Does::Copy { of: Target::Slot(s), .. } if s == picture)));
}

#[test]
fn what_was_copied_is_pasted_where_it_is_empty_and_replaces_elsewhere() {
    let mut q = Script::new(a_page());
    let [picture, text, table] = ["picture", "text", "table"].map(|w| first(&q.d.s, w));
    asked(&mut q, picture);
    choose(&mut q, "Copy Slot");
    // Tiling mode goes on after that.
    assert!(q.d.hand.bullets && q.d.undo.is_empty());
    // It is one or the other, by whether something is there.
    assert_eq!(asked(&mut q, text)[..2], ["Replace Slot", "Copy Slot"]);
    choose(&mut q, "Replace Slot");
    assert_eq!(holds(&q.d.s, text), "picture");
    // It is the same picture, and tiling mode is over.
    assert_eq!(q.d.s.slot[&text].look, picture);
    assert!(!q.d.hand.bullets);
    // An empty one takes it either way.
    let free = empty(&q.d.s);
    assert_eq!(asked(&mut q, free)[..2], ["Paste Slot", "Copy Slot"]);
    choose(&mut q, "Paste Slot");
    assert!(holds(&q.d.s, free) == "picture" && !q.d.hand.bullets);
    q.d.s.check().unwrap();

    // A pane comes with its slots, and a box with its panes and its heading. Their places stay.
    let mut q = Script::new(a_page());
    let was = q.d.s.place();
    asked(&mut q, table);
    choose(&mut q, "Copy Pane");
    let tides = *q.d.s.group.iter().find(|g| g.1.title == "Tides").unwrap().0;
    let to = q.slot_in(Target::Group(tides));
    let Target::Pane(p) = pane(&q.d.s, to) else { unreachable!() };
    assert_eq!(asked(&mut q, to)[..2], ["Replace Pane", "Copy Slot"]);
    choose(&mut q, "Replace Pane");
    let line = &q.d.s.pane[&p].line;
    assert_eq!(line.leaves().iter().map(|s| holds(&q.d.s, *s)).collect::<Vec<_>>(), ["picture", "table"]);
    assert_eq!(axis_of(line), Some(Axis::Vertical));
    let trip = q.d.s.groups.leaves()[0];
    asked(&mut q, picture);
    choose(&mut q, "Copy Box");
    let (order, food) = (outline(&q.d.s), *q.d.s.group.iter().find(|g| g.1.title == "Food").unwrap().0);
    let to = q.slot_in(Target::Group(food));
    // Four panes, two of them beside each other: too much for a third of the page.
    assert_eq!(asked(&mut q, to)[..2], ["Replace Box", "Copy Slot"]);
    choose(&mut q, "Replace Box");
    let s = &q.d.s;
    assert_eq!((s.group[&food].title.as_str(), s.group[&food].panes.leaves().len()), ("Trip to the coast", s.group[&trip].panes.leaves().len()));
    assert_eq!(outline(s), order);
    assert!(s.place().group(food).w == was.group(food).w && s.place().group(food).x == was.group(food).x);
    s.check().unwrap();
}

#[test]
fn where_a_slot_would_get_too_narrow_nothing_can_be_put() {
    // A row of four slots, into a pane that is 90 px wide.
    let mut s = Surface::new(Kind::Page, 620.0, 0.0);
    let one = fill(&mut s, "text");
    for _ in 0..3 {
        s.apply(&Op::Add { by: Target::Slot(one), side: Edge::Right }).unwrap();
    }
    let of = pane(&s, one);
    s.apply(&Op::Split { of, side: Edge::Right, new: 90.0 }).unwrap();
    let small = empty(&s);
    let mut q = Script::new(s);
    asked(&mut q, one);
    choose(&mut q, "Copy Pane");
    let was = q.d.s.clone();
    assert_eq!(asked(&mut q, small)[..2], ["(Paste Pane)", "Copy Slot"]);
    assert_eq!(choose(&mut q, "Paste Pane"), Some("The destination is too small."));
    assert_eq!(q.d.s, was);
    // The same if something is there.
    q.d.s.slot.get_mut(&small).unwrap().holds = Holds::Content("picture".into());
    assert_eq!(asked(&mut q, small)[..2], ["(Replace Pane)", "Copy Slot"]);
    assert_eq!(choose(&mut q, "Replace Pane"), Some("The destination is too small."));
    // Slots of a menu hold other things.
    let mut menu = Script::new(a_menu());
    menu.d.hand.clip = q.d.hand.clip.clone();
    let item = first(&menu.d.s, "hotkey");
    assert_eq!(asked(&mut menu, item)[..2], ["(Replace Pane)", "Copy Slot"]);
    assert_eq!(choose(&mut menu, "Replace Pane"), Some("This was copied from a box."));
}

#[test]
fn a_cut_changes_as_little_as_it_can() {
    let take = |s: &Surface, of: Target| s.after(&Op::TakeOut { of }).unwrap();
    // A, B, and C over D: A takes the room of B, and not the two on top of each other.
    let mut s = Surface::new(Kind::Page, 816.0, 0.0);
    let a = newest(&s);
    s.apply(&Op::Add { by: Target::Group(a), side: Edge::Right }).unwrap();
    let b = newest(&s);
    s.apply(&Op::Add { by: Target::Group(b), side: Edge::Right }).unwrap();
    let c = newest(&s);
    split(&mut s, Target::Group(c), Edge::Bottom);
    let d = newest(&s);
    let (was, now) = (s.place(), take(&s, Target::Group(b)).place());
    assert_eq!((now.group(a).x, now.group(a).right()), (0.0, was.group(b).right()));
    assert_eq!([c, d].map(|g| now.group(g)), [c, d].map(|g| was.group(g)));
    let s = a_page();
    let find = |title: &str| *s.group.iter().find(|g| g.1.title == title).unwrap().0;
    let [trip, costs, tides, boat, food, pack] = ["Trip to the coast", "Costs", "Tides", "Boat", "Food", "Before we go"].map(find);
    let was = s.place();
    // The upper one of two: the lower one takes its room. A box with a row to itself: what is below moves up.
    let now = take(&s, Target::Group(tides)).place();
    assert!([costs, food].iter().all(|g| now.group(*g).w == was.group(*g).w) && now.group(boat).w == was.group(tides).w && now.group(boat).y == was.group(tides).y);
    let next = take(&s, Target::Group(costs));
    assert_eq!(next.w, s.w);
    let next = take(&s, Target::Group(trip));
    let now = next.place();
    assert!(now.group(costs).y == 0.0 && now.group(pack).h == was.group(pack).h && next.h < s.h);
    // Its children have no parent any more.
    assert!(next.groups.leaves().iter().all(|g| next.group[g].level == 1));

    // Three over three, in two columns: beside the gap one gets wider, and the two below it stay as they are.
    let mut s = Surface::new(Kind::Menu, 300.0, 0.0);
    let left = fill(&mut s, "item");
    let of = pane(&s, left);
    split(&mut s, of, Edge::Right);
    let right = fill(&mut s, "item");
    for slot in [left, right] {
        for _ in 0..2 {
            let of = pane(&s, slot);
            s.apply(&Op::AddShort { by: of, side: Edge::Bottom }).or_else(|_| s.apply(&Op::Add { by: of, side: Edge::Bottom })).unwrap();
            fill(&mut s, "item");
        }
    }
    s.check().unwrap();
    let was = s.place();
    let gap = pane(&s, right);
    let next = take(&s, gap);
    let now = next.place();
    let changed: Vec<Id> = now.slots.iter().filter(|x| x.1 != was.slot(x.0)).map(|x| x.0).collect();
    assert!(changed.len() <= 1, "{:?}\n{:?}", was.slots, now.slots);

    // In a row that was sized by hand, one takes it, and the others stay. In one that is even, all share it.
    let mut s = Surface::new(Kind::Page, 700.0, 0.0);
    let one = fill(&mut s, "text");
    for _ in 0..3 {
        s.apply(&Op::Add { by: Target::Slot(one), side: Edge::Right }).unwrap();
    }
    let p = s.pane_of(one).unwrap();
    let all = s.pane[&p].line.leaves();
    let even = take(&s, Target::Slot(all[1])).place();
    assert!(even.slots.iter().all(|x| (x.1.w - even.slots[0].1.w).abs() <= 1.0));
    s.apply(&Op::Move { at: At::Line(p), path: vec![], index: 1, by: -60.0 }).unwrap();
    let (was, now) = (s.place(), take(&s, Target::Slot(all[1])).place());
    let grew: Vec<Id> = now.slots.iter().filter(|x| (x.1.w - was.slot(x.0).w).abs() > 1.0).map(|x| x.0).collect();
    assert_eq!(grew, [all[2]], "the wider one of its two neighbors");
}

#[test]
fn the_last_one_of_a_box_leaves_it_empty() {
    let mut s = Surface::new(Kind::Page, 500.0, 0.0);
    let one = fill(&mut s, "text");
    let g = s.group_of(one).unwrap();
    s.group.get_mut(&g).unwrap().title = "Costs".into();
    for (of, title) in [(Target::Slot(one), "Costs"), (pane(&s, one), "Costs"), (Target::Group(g), "")] {
        let next = s.after(&Op::TakeOut { of }).unwrap();
        next.check().unwrap();
        assert!(next.is_empty(Target::Group(g)) && next.slot.len() == 1 && next.group[&g].title == title);
    }
    // The only slot of a pane goes with it if the box has others.
    let s = a_page();
    let text = first(&s, "text");
    let next = s.after(&Op::TakeOut { of: Target::Slot(text) }).unwrap();
    assert_eq!((next.pane.len(), next.slot.len()), (s.pane.len() - 1, s.slot.len() - 1));
    // Not a whole menu, and nothing in a window.
    let menu = a_menu();
    assert_eq!(menu.clone().apply(&Op::TakeOut { of: Target::Group(menu.groups.leaves()[0]) }), Err(tmec::No::NotHere));
    let w = a_window(Kind::Window);
    assert_eq!(w.clone().apply(&Op::TakeOut { of: Target::Slot(first(&w, "Canvas")) }), Err(tmec::No::NotHere));
}

#[test]
fn the_menu_opens_where_all_of_it_can_be_seen() {
    let mut q = Script::new(a_page());
    let picture = first(&q.d.s, "picture");
    let r = q.d.s.place().slot(picture);
    let room = Rect::new(-20.0, r.y - 100.0, r.right() + 30.0, r.h + 120.0);
    q.d.hand.room = Some(room);
    asked(&mut q, picture);
    let menu = q.d.hand.menu.clone().unwrap();
    assert!((0..menu.entries.len()).all(|n| room.contains_rect(&menu.rect(n))));
}

#[test]
fn ctrl_c_x_and_v_are_about_what_the_mouse_is_on() {
    let mut h = window();
    let v = |h: &mut Head| h.app.places(full())[1].v;
    let slot = first(&h.app.desks[1].s, "picture");
    let view = v(&mut h);
    let to = |x: f32, y: f32| view.at + vec2(x, y) * view.k;
    let was = h.app.desks[1].s.clone();
    let on = Focus::on(&was, slot).unwrap();
    let placed = was.place();
    let (s, p, g) = (placed.slot(slot), placed.pane(on.pane), placed.group(on.group));
    for (at, of, says) in [(to(s.center().0, s.center().1), Target::Slot(slot), "Slot copied"), (to(s.center().0, p.y + 2.0), Target::Pane(on.pane), "Pane copied"), (to(g.center().0, g.y + 12.0), Target::Group(on.group), "Box copied")] {
        h.hover(at);
        h.step(vec![egui::Event::Copy]);
        assert_eq!((h.app.clip.as_ref().map(|c| c.of), h.app.says.0.as_str()), (Some(of), says));
        assert!(h.app.desks[1].undo.is_empty());
    }
    // At an edge between two slots it is the pane too, on both sides of it.
    let next = placed.slots.iter().find(|x| x.0 != slot && was.pane_of(x.0) == Some(on.pane)).unwrap();
    let (left, right) = if next.1.x > s.x { (s, next.1) } else { (next.1, s) };
    for x in [left.right() - 2.0, (left.right() + right.x) / 2.0, right.x + 2.0] {
        h.hover(to(x, s.center().1));
        h.step(vec![egui::Event::Copy]);
        assert_eq!((h.app.clip.as_ref().map(|c| c.of), h.app.says.0.as_str()), (Some(Target::Pane(on.pane)), "Pane copied"), "{x}");
    }
    // A slot goes into another one, whether or not that is empty, and also in tiling mode, which then ends.
    h.hover(to(s.center().0, s.center().1));
    h.step(vec![egui::Event::Copy]);
    let text = first(&was, "text");
    let at = h.middle(1, text);
    h.hover(at);
    h.tap();
    assert!(h.bullets(1) > 0);
    h.step(vec![egui::Event::Paste("anything".into())]);
    assert_eq!(holds(&h.app.desks[1].s, text), "picture");
    h.step(vec![]);
    assert!(h.bullets(1) == 0 && !h.app.bullets);
    // Cut, and pasted on a menu, where it doesn't belong.
    h.step(vec![egui::Event::Cut]);
    assert!(!h.app.desks[1].s.slot.contains_key(&text) && h.app.says.0 == "Slot cut");
    let item = first(&h.app.desks[0].s, "hotkey");
    let at = h.middle(0, item);
    h.hover(at);
    let menu = h.app.desks[0].s.clone();
    h.step(vec![egui::Event::Paste("anything".into())]);
    assert_eq!((h.app.says.0.as_str(), &h.app.desks[0].s), ("This was copied from a box.", &menu));
    // Nothing of that in the window.
    let canvas = first(&h.app.desks[2].s, "Canvas");
    let at = h.middle(2, canvas);
    let (w, clip) = (h.app.desks[2].s.clone(), h.app.clip.clone());
    h.hover(at);
    h.step(vec![egui::Event::Cut]);
    h.step(vec![egui::Event::Paste("anything".into())]);
    assert!(h.app.desks[2].s == w && h.app.clip == clip);
}

#[test]
fn tiling_mode_leaves_what_is_in_a_slot_alone() {
    let mut h = window();
    let slot = first(&h.app.desks[1].s, "picture");
    let at = h.middle(1, slot);
    let delete = |h: &mut Head| h.step(vec![egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    h.hover(at);
    h.tap();
    delete(&mut h);
    assert_eq!(holds(&h.app.desks[1].s, slot), "picture");
    h.tap();
    delete(&mut h);
    assert_eq!(holds(&h.app.desks[1].s, slot), "");
}

fn outline(s: &Surface) -> Vec<(String, usize)> {
    s.numbers().into_iter().map(|(g, n)| (n, s.group[&g].level)).collect()
}

fn said(list: &[(&str, usize)]) -> Vec<(String, usize)> {
    list.iter().map(|(n, l)| (n.to_string(), *l)).collect()
}

#[test]
fn the_arrangement_that_was_drawn_is_built_with_the_mouse_and_survives_a_file() {
    let mut q = Script::new(Surface::new(Kind::Page, 560.0, 0.0));
    build(&mut q, |_, _| {});
    let s = &q.d.s;
    assert_eq!(outline(s), said(&[("1", 1), ("1.1", 2), ("1.2", 2), ("1.3", 2), ("1.4", 2)]));
    let order = s.groups.leaves();
    assert!(order[1..].iter().all(|g| s.parent(*g) == Some(order[0])));
    // The parent above; then the left one, the two small ones on top of each other, and the right one.
    let placed = s.place();
    let r: Vec<Rect> = order.iter().map(|g| placed.group(*g)).collect();
    assert_eq!(r[0].w, 560.0);
    assert!(r[1..].iter().all(|b| b.y > r[0].bottom()));
    assert!(r[1].right() < r[2].x && r[2].x == r[3].x && r[2].bottom() < r[3].y && r[3].right() < r[4].x);
    assert!(r[1].bottom() == r[3].bottom() && r[4].bottom() == r[3].bottom() && r[2].w < r[1].w);
    let lines = file::write_lines(s);
    let text: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let again: Vec<serde_json::Value> = text.iter().map(|l| serde_json::from_str(l).unwrap()).collect();
    for read in [file::read_lines(Kind::Page, 560.0, &again).unwrap(), file::read(Kind::Page, 560.0, &file::write(s)).unwrap()] {
        assert_eq!(outline(&read), outline(s));
        assert_eq!(file::seen(&read), file::seen(s));
        let placed = read.place();
        assert_eq!(read.groups.leaves().iter().map(|g| placed.group(*g)).collect::<Vec<_>>(), r);
    }
}

#[test]
fn all_three_are_saved_and_opened() {
    let folder = std::env::temp_dir().join(format!("tiling-demo-test-{}", std::process::id()));
    let mut menu = a_menu();
    let of = pane(&menu, first(&menu, "hotkey"));
    menu.apply(&Op::Add { by: of, side: Edge::Right }).unwrap();
    let mut full = a_window(Kind::Window);
    full.maximize(800.0, 700.0);
    for all in [[menu.clone(), a_page(), a_window(Kind::Window)], [menu, a_page(), full]] {
        file::save(&folder, &all.iter().collect::<Vec<_>>()).unwrap();
        let read = file::open(&folder, &[&a_menu(), &a_page(), &a_window(Kind::Window)]).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        for (a, b) in all.iter().zip(read) {
            let mut b = b;
            assert_eq!((a.kind, a.normal), (b.kind, if a.kind == Kind::FullWindow { b.normal } else { a.normal }));
            if b.kind == Kind::FullWindow {
                b.set_size(a.w, a.h); // that is up to the screen
            }
            assert_eq!((a.w, a.h), (b.w, b.h));
            assert_eq!(file::seen(a), file::seen(&b));
            assert_eq!(file::outline(a), file::outline(&b));
        }
    }
}

#[test]
fn a_box_gets_neighbors_on_all_sides() {
    let one = |side: Edge| {
        let mut q = Script::new(Surface::new(Kind::Page, 600.0, 0.0));
        let slot = empty(&q.d.s);
        q.press(slot, |g| matches!(g, Grip::Offer { with: "text", .. }));
        let of = Target::Group(q.d.s.group_of(slot).unwrap());
        q.add(of, side);
        let s = &q.d.s;
        let placed = s.place();
        (placed.group(s.group_of(slot).unwrap()), placed.group(newest(s)), outline(s))
    };
    for side in Edge::ALL {
        let (old, new, order) = one(side);
        assert_eq!(order, said(&[("1", 1), ("2", 1)]));
        match side {
            Edge::Left => assert!(new.right() < old.x && new.w == old.w && new.h == old.h),
            Edge::Right => assert!(old.right() < new.x && new.w == old.w && new.h == old.h),
            Edge::Top => assert!(new.bottom() < old.y && new.w == 600.0 && old.w == 600.0),
            Edge::Bottom => assert!(old.bottom() < new.y && new.w == 600.0 && old.w == 600.0),
        }
    }
}

#[test]
fn boxes_of_a_row_start_with_equal_widths_and_keep_their_proportions() {
    let mut s = Surface::new(Kind::Page, 616.0, 0.0);
    assert_eq!(s.gap(At::Groups), 8.0);
    let by = Target::Group(newest(&s));
    s.apply(&Op::Add { by, side: Edge::Right }).unwrap();
    s.apply(&Op::Add { by, side: Edge::Right }).unwrap();
    let w = |s: &Surface| s.place().groups.iter().map(|g| g.1.w).collect::<Vec<_>>();
    assert_eq!(w(&s), [200.0, 200.0, 200.0]);
    s.apply(&Op::Move { at: At::Groups, path: vec![], index: 0, by: 50.0 }).unwrap();
    assert_eq!(w(&s), [250.0, 150.0, 200.0]);
    s.apply(&Op::Add { by, side: Edge::Left }).unwrap();
    let now = w(&s);
    assert!((now[1] / now[2] - 5.0 / 3.0).abs() < 0.05 && (now[1] / now[3] - 1.25).abs() < 0.05, "{now:?}");
}

#[test]
fn below_a_row_the_blue_bullet_adds_along_all_of_it() {
    let s = a_page();
    let order = s.groups.leaves();
    let was = s.place();
    // From each box of the row: the left one, the lower of the two small ones, and the right one.
    for n in [1, 3, 4] {
        let mut q = Script::new(s.clone());
        q.add(Target::Group(order[n]), Edge::Bottom);
        let r = q.d.s.place().group(newest(&q.d.s));
        assert_eq!((r.x, r.w), (0.0, s.w));
        assert!(r.y > was.group(order[4]).bottom());
        assert_eq!(outline(&q.d.s), said(&[("1", 1), ("1.1", 2), ("1.2", 2), ("1.3", 2), ("1.4", 2), ("1.5", 2), ("2", 1)]));
    }
    // Between the two small ones, it stays in their column.
    let mut q = Script::new(s.clone());
    q.add(Target::Group(order[2]), Edge::Bottom);
    assert_eq!(q.d.s.place().group(newest(&q.d.s)).w, was.group(order[2]).w);
}

#[test]
fn a_small_box_can_be_a_parent_and_own_bigger_ones() {
    // 1 and 2 side by side. The left one gets a box below it, in its own column, and then that one is its child.
    let mut q = Script::new(Surface::new(Kind::Page, 700.0, 0.0));
    let left = empty(&q.d.s);
    let of = Target::Group(q.d.s.group_of(left).unwrap());
    q.add(of, Edge::Right);
    let right = empty(&q.d.s);
    q.pull(of, Edge::Bottom, (0.5, 0.5));
    q.drop();
    let child = empty(&q.d.s);
    q.press(child, |g| matches!(g, Grip::Level { deeper: true, .. }));
    assert_eq!(outline(&q.d.s), said(&[("1", 1), ("1.1", 2), ("2", 1)]));
    assert_eq!(q.d.s.parent(q.d.s.group_of(child).unwrap()), q.d.s.group_of(left));
    // A box below the whole row can be a child of the right one, which is half as wide: it is the one before it.
    let of = Target::Group(q.d.s.group_of(right).unwrap());
    q.add(of, Edge::Bottom);
    let wide = empty(&q.d.s);
    q.press(wide, |g| matches!(g, Grip::Level { deeper: true, .. }));
    let s = &q.d.s;
    assert_eq!(outline(s), said(&[("1", 1), ("1.1", 2), ("2", 1), ("2.1", 2)]));
    let (small, big) = (s.group_of(right).unwrap(), s.group_of(wide).unwrap());
    assert_eq!(s.parent(big), Some(small));
    assert!(s.place().group(small).w < s.place().group(big).w);
}

#[test]
fn a_new_box_takes_no_children_from_another() {
    let s = a_page();
    let order = s.groups.leaves();
    let parents: Vec<_> = order.iter().map(|g| s.parent(*g)).collect();
    for side in Edge::ALL {
        let mut next = s.clone();
        next.apply(&Op::Add { by: Target::Group(order[0]), side }).unwrap();
        assert_eq!(order.iter().map(|g| next.parent(*g)).collect::<Vec<_>>(), parents, "{side:?}");
        // Between a parent and its children there is only room for another child.
        assert_eq!(next.group[&newest(&next)].level, if matches!(side, Edge::Bottom | Edge::Right) { 2 } else { 1 }, "{side:?}");
    }
}

#[test]
fn a_level_changes_with_all_that_is_under_it() {
    let mut s = a_page();
    let order = s.groups.leaves();
    assert!(!s.can_level(order[0], true) && !s.can_level(order[0], false), "the first box has no other place");
    // 2 goes under 1, after its four children; and then under the last of them.
    s.apply(&Op::Level { group: order[5], deeper: true }).unwrap();
    s.apply(&Op::Level { group: order[5], deeper: true }).unwrap();
    assert_eq!(s.parent(order[5]), Some(order[4]));
    assert_eq!(s.apply(&Op::Level { group: order[5], deeper: true }), Err(tmec::No::NoParent), "no level is skipped");
    s.apply(&Op::Level { group: order[4], deeper: true }).unwrap();
    assert_eq!(outline(&s), said(&[("1", 1), ("1.1", 2), ("1.2", 2), ("1.3", 2), ("1.3.1", 3), ("1.3.1.1", 4)]));
    s.check().unwrap();
}

#[test]
fn a_box_that_goes_leaves_its_children_to_its_parent() {
    let mut s = Surface::new(Kind::Page, 600.0, 0.0);
    let one = s.groups.leaves()[0];
    for _ in 0..3 {
        s.apply(&Op::Add { by: Target::Group(one), side: Edge::Bottom }).unwrap();
    }
    let order = s.groups.leaves();
    for g in &order[1..] {
        s.apply(&Op::Level { group: *g, deeper: true }).unwrap();
    }
    s.apply(&Op::Level { group: order[2], deeper: true }).unwrap();
    assert_eq!(outline(&s), said(&[("1", 1), ("1.1", 2), ("1.1.1", 3), ("1.2", 2)]));
    s.apply(&Op::Join { at: At::Groups, grow: order[1], into: one }).unwrap();
    assert_eq!(s.groups.leaves(), order[1..]);
    assert_eq!(outline(&s), said(&[("1", 1), ("1.1", 2), ("2", 1)]));
    s.check().unwrap();
    // One box of a row only takes its piece, and the first one stays.
    let mut s = a_page();
    let order = s.groups.leaves();
    s.apply(&Op::Join { at: At::Groups, grow: order[1], into: order[0] }).unwrap();
    assert_eq!(s.group.len(), order.len());
    assert!(s.place().group(order[1]).y == 0.0 && s.place().group(order[0]).y == 0.0);
    s.check().unwrap();
}

#[test]
fn the_bullets_beside_a_box_stay_clear_of_the_scroll_bar() {
    let area = egui::Rect::from_min_size(pos2(500.0, 70.0), vec2(580.0, 700.0));
    let (track, thumb) = scroll_bar(area, 1000.0, 120.0);
    let page = (area.min.x + ROOM.0, area.max.x - ROOM.1);
    let bullet = GAP / 2.0 + BULLET + (HIT - BULLET) / 2.0;
    assert!(page.1 + bullet < track.min.x - 4.0, "the bullet is between the box and the scroll bar");
    assert!(page.0 - bullet > area.min.x);
    assert!(track.contains_rect(thumb) && thumb.height() < track.height());
}

// ----- the whole window -----------------------------------------------------------------------------------------------------

/// The program without a window: what egui would hand to it comes from here.
struct Head {
    app: App,
    ctx: egui::Context,
    time: f64,
    ctrl: bool,
    shift: bool,
    was: egui::Modifiers,
}

impl Head {
    fn step(&mut self, mut events: Vec<egui::Event>) {
        self.time += 0.1;
        let modifiers = egui::Modifiers { ctrl: self.ctrl, command: self.ctrl, shift: self.shift, ..Default::default() };
        if modifiers != self.was {
            events.insert(0, egui::Event::ModifiersChanged(modifiers));
            self.was = modifiers;
        }
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 860.0))), time: Some(self.time), events, focused: true, ..Default::default() };
        let app = &mut self.app;
        self.ctx.run_ui(raw, |ui| app.step(ui.ctx())).textures_delta.clear();
    }
    fn hover(&mut self, at: Pos2) {
        self.step(vec![egui::Event::PointerMoved(at)]);
    }
    fn tap(&mut self) {
        for down in [true, false] {
            self.shift = down;
            self.step(vec![]);
        }
    }
    /// The bullets that show in one of the three panels.
    fn bullets(&self, n: usize) -> usize {
        let d = &self.app.desks[n];
        d.hand.shows(&d.s, &d.s.place(), 1.0).iter().filter(|h| h.is_bullet()).count()
    }
    fn all(&self) -> [usize; 3] {
        [0, 1, 2].map(|n| self.bullets(n))
    }
    fn middle(&mut self, n: usize, slot: Id) -> Pos2 {
        let v = self.app.places(full())[n].v;
        let (x, y) = self.app.desks[n].s.place().slot(slot).center();
        v.at + vec2(x, y + 1.0) * v.k
    }
    fn press(&mut self, at: Pos2, pressed: bool) {
        self.step(vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
}

fn window() -> Head {
    let mut h = Head { app: App::new(), ctx: egui::Context::default(), time: 0.0, ctrl: false, shift: false, was: Default::default() };
    h.step(vec![]);
    h
}

fn full() -> egui::Rect {
    egui::Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 860.0))
}

#[test]
fn the_page_scrolls_with_the_wheel_and_with_its_bar() {
    let mut h = window();
    let page = h.app.places(full()).remove(1);
    let most = page_tall(&h.app.desks[1].s) - page.area.height();
    assert!(most > 20.0, "the page of the demo is taller than the window, so that the bar does something");
    let was = h.app.desks[1].s.clone();
    h.step(vec![egui::Event::PointerMoved(page.area.center())]);
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -4000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
    h.step(vec![wheel]);
    for _ in 0..20 {
        h.step(vec![]);
    }
    assert_eq!(h.app.scroll, most, "to the end, and no further");
    // The thumb, back to the top: the page takes nothing of it as a press of its own.
    let (track, thumb) = scroll_bar(page.area, page_tall(&was), most);
    h.press(thumb.center(), true);
    h.step(vec![egui::Event::PointerMoved(track.min - vec2(200.0, 300.0))]);
    assert_eq!(h.app.scroll, 0.0);
    h.press(track.min - vec2(200.0, 300.0), false);
    assert!(h.app.thumb.is_none());
    assert_eq!(h.app.desks[1].s, was);
}

#[test]
fn a_tap_shows_the_bullets_and_a_click_on_one_ends_that_on_all_three() {
    let mut h = window();
    for n in 0..3 {
        let s = h.app.desks[n].s.clone();
        let slot = first(&s, ["hotkey", "picture", "Canvas"][n]);
        let at = h.middle(n, slot);
        h.hover(at);
        assert_eq!(h.all(), [0, 0, 0]);
        // Holding it, or typing a capital letter, shows nothing.
        h.shift = true;
        h.step(vec![]);
        assert_eq!(h.all(), [0, 0, 0]);
        for _ in 0..4 {
            h.step(vec![]);
        }
        h.shift = false;
        h.step(vec![]);
        assert_eq!(h.all(), [0, 0, 0], "held");
        h.shift = true;
        h.step(vec![]);
        h.step(vec![egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::SHIFT }]);
        h.shift = false;
        h.step(vec![]);
        assert_eq!(h.all(), [0, 0, 0], "a capital letter");
        h.tap();
        assert!(h.bullets(n) > 0 && h.all().iter().filter(|x| **x > 0).count() == 1);
        h.tap();
        assert_eq!(h.all(), [0, 0, 0], "tapped again");
        // Tap, click, gone.
        h.tap();
        let of = if n == 2 { Target::Group(s.group_of(slot).unwrap()) } else { pane(&s, slot) };
        let on = Focus::on(&s, slot).unwrap();
        let c = bullets(&s, &s.place(), &on, Scope::Pane, false, 1.0).into_iter().find(|b| b.grip == Grip::Bullet { of, side: Edge::Top }).unwrap().rect.center();
        let v = h.app.places(full())[n].v;
        let to = v.at + vec2(c.0, c.1) * v.k;
        h.hover(to);
        h.press(to, true);
        h.press(to, false);
        assert_eq!(h.app.desks[n].s.slot.len(), s.slot.len() + 1, "{n}");
        assert_eq!(h.all(), [0, 0, 0]);
        h.hover(at);
        assert_eq!(h.all(), [0, 0, 0]);
    }
}

#[test]
fn in_the_whole_window_only_the_dragged_bullet_stays() {
    let mut h = window();
    for n in 0..3 {
        let s = h.app.desks[n].s.clone();
        let slot = first(&s, ["hotkey", "picture", "Canvas"][n]);
        let at = h.middle(n, slot);
        h.hover(at);
        h.tap();
        let of = Target::Slot(slot);
        let on = Focus::on(&s, slot).unwrap();
        let k = h.app.places(full())[n].v.k;
        let c = bullets(&s, &s.place(), &on, Scope::Pane, false, k).into_iter().find(|b| b.grip == Grip::Bullet { of, side: Edge::Left }).unwrap().rect.center();
        let v = h.app.places(full())[n].v;
        let to = v.at + vec2(c.0, c.1) * v.k;
        h.hover(to);
        h.press(to, true);
        assert!(signs(&h.app.desks[n]).0 > 0, "{n}: pressed, and all still show");
        for _ in 0..3 {
            h.hover(at);
            let (plus, divide) = signs(&h.app.desks[n]);
            assert!(plus == 0 && divide.len() == 1, "{n}: {plus} {divide:?}");
        }
        h.press(at, false);
        assert_eq!(h.app.desks[n].s.slot.len(), s.slot.len() + 1, "{n}");
        assert_eq!((signs(&h.app.desks[n]), h.all()), ((0, vec![]), [0, 0, 0]));
    }
}

#[test]
fn the_key_left_of_1_is_heard_in_the_whole_window() {
    let mut h = window();
    let s = h.app.desks[1].s.clone();
    let tides = *s.group.iter().find(|g| g.1.title == "Tides").unwrap().0;
    let slot = s.pane[&s.group[&tides].panes.leaves()[0]].line.leaves()[0];
    let at = h.middle(1, slot);
    h.hover(at);
    h.tap();
    let grip = Grip::Bullet { of: Target::Group(tides), side: Edge::Top };
    let there = |h: &Head| { let d = &h.app.desks[1]; d.hand.shows(&d.s, &d.s.place(), 1.0).into_iter().find(|b| b.grip == grip).unwrap() };
    let (x, y) = there(&h).rect.center();
    let to = h.app.places(full())[1].v.at + vec2(x, y);
    h.hover(to);
    let key = |pressed: bool| egui::Event::Key { key: egui::Key::Backtick, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    let mut seen = vec![];
    for down in [true, false, true] {
        h.step(vec![key(down)]);
        h.hover(to);
        let b = there(&h);
        seen.push((b.short, b.squeezes));
    }
    assert_eq!(seen, [(true, true), (false, false), (true, true)]);
    // A click, still with that key held.
    h.press(to, true);
    h.press(to, false);
    let s = &h.app.desks[1].s;
    assert_eq!(s.place().group(newest(s)).w, s.place().group(tides).w);
}

#[test]
fn bullets_go_where_the_mouse_goes_and_stay_when_it_leaves() {
    let mut h = window();
    let at = [0, 1, 2].map(|n| { let slot = first(&h.app.desks[n].s, ["hotkey", "picture", "Canvas"][n]); h.middle(n, slot) });
    h.hover(at[0]);
    h.tap();
    for n in [0, 1, 2, 1] {
        h.hover(at[n]);
        assert!(h.bullets(n) > 0 && h.all().iter().filter(|x| **x > 0).count() == 1, "{n}: {:?}", h.all());
    }
    // Another click leaves them on. Off the surfaces, they stay where they were.
    h.press(at[1], true);
    h.press(at[1], false);
    h.hover(pos2(at[1].x, 5.0));
    assert!(h.bullets(1) > 0);
    // The page scrolls under the mouse, and they are those of what is there now.
    h.hover(at[1]);
    let was = h.app.desks[1].hand.focus;
    h.app.scroll = 200.0;
    h.step(vec![]);
    h.step(vec![]);
    assert!(h.bullets(1) > 0 && h.app.desks[1].hand.focus != was);
}

#[test]
fn m_maximizes_the_window_and_b_shows_the_bullets_of_all_panes() {
    let mut h = window();
    let hit = |h: &mut Head, key: egui::Key| {
        for pressed in [true, false] {
            h.step(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }]);
        }
    };
    let was = h.app.desks[2].s.clone();
    hit(&mut h, egui::Key::M);
    h.step(vec![]);
    let place = h.app.places(full()).remove(2);
    let s = &h.app.desks[2].s;
    assert_eq!((s.kind, s.w, s.h), (Kind::FullWindow, place.area.width().floor(), place.area.height().floor()));
    // The button does the same.
    let at = button_rect(place.column).center();
    h.hover(at);
    h.press(at, true);
    h.press(at, false);
    assert_eq!((h.app.desks[2].s.kind, h.app.desks[2].s.place().slots), (was.kind, was.place().slots));
    let slot = first(&h.app.desks[1].s, "picture");
    let at = h.middle(1, slot);
    h.hover(at);
    h.tap();
    let few = h.bullets(1);
    hit(&mut h, egui::Key::B);
    assert!(h.bullets(1) > few);
    hit(&mut h, egui::Key::B);
    assert_eq!(h.bullets(1), few);
}

#[test]
fn what_has_scrolled_away_cannot_be_reached() {
    let mut h = window();
    h.app.scroll = 200.0;
    h.step(vec![]);
    let page = h.app.places(full()).remove(1);
    // The heading of the panel, under which a part of the page now lies.
    h.step(vec![egui::Event::PointerMoved(pos2(page.area.center().x, page.area.min.y - 10.0))]);
    assert!(h.app.desks[1].hand.near.is_none() && h.app.desks[1].over.is_none());
}

#[test]
fn ctrl_s_and_ctrl_o_save_and_open_what_is_there() {
    let mut h = window();
    h.app.folder = std::env::temp_dir().join(format!("tiling-demo-keys-{}", std::process::id()));
    h.ctrl = true;
    let hit = |h: &mut Head, key: egui::Key| {
        let modifiers = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        for pressed in [true, false] {
            h.step(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
    };
    let all = |h: &Head| h.app.desks.iter().map(|d| (file::outline(&d.s), file::seen(&d.s))).collect::<Vec<_>>();
    hit(&mut h, egui::Key::O);
    assert_eq!(h.app.says.0, "Nothing has been saved yet");
    let by = Target::Group(newest(&h.app.desks[1].s));
    h.app.desks[1].act(&Op::Add { by, side: Edge::Right });
    let saved = all(&h);
    hit(&mut h, egui::Key::S);
    let app = newest(&h.app.desks[2].s);
    h.app.desks[2].act(&Op::Split { of: Target::Group(app), side: Edge::Top, new: 200.0 });
    h.app.desks[1].act(&Op::Add { by, side: Edge::Bottom });
    let later = all(&h);
    assert!(later != saved);
    hit(&mut h, egui::Key::O);
    std::fs::remove_dir_all(&h.app.folder).unwrap();
    assert_eq!(all(&h), saved, "{}", h.app.says.0);
    // And opening can be undone.
    for d in &mut h.app.desks {
        d.s = d.undo.pop().unwrap();
    }
    assert_eq!(all(&h), later);
}

#[test]
fn a_window_whose_border_is_dragged_stays_under_the_mouse() {
    let mut h = window();
    for (n, corner) in [(2, (0.0, 0.0)), (2, (1.0, 1.0)), (0, (0.0, 1.0)), (2, (0.0, 1.0))] {
        let rect = |h: &mut Head| { let v = h.app.places(full())[n].v; let s = &h.app.desks[n].s; egui::Rect::from_min_size(v.at, vec2(s.w, s.h) * v.k) };
        let was = rect(&mut h);
        let at = pos2(was.min.x + was.width() * corner.0, was.min.y + was.height() * corner.1);
        let inwards = vec2(if corner.0 == 0.0 { 30.0 } else { -30.0 }, if corner.1 == 0.0 { 24.0 } else if n == 0 { 24.0 } else { -24.0 });
        h.hover(at);
        h.press(at, true);
        for t in [0.3, 0.7, 1.0] {
            h.hover(at + inwards * t);
        }
        let to = at + inwards;
        h.press(to, false);
        h.hover(to);
        let now = rect(&mut h);
        let there = pos2(if corner.0 == 0.0 { now.min.x } else { now.max.x }, if corner.1 == 0.0 { now.min.y } else { now.max.y });
        assert!(there.distance(to) < 2.5, "{n} {corner:?}: {there:?}, and the mouse is at {to:?}");
        let other = |r: egui::Rect| pos2(if corner.0 == 0.0 { r.max.x } else { r.min.x }, if corner.1 == 0.0 { r.max.y } else { r.min.y });
        assert!(other(now).distance(other(was)) < 2.5, "{n} {corner:?}: the other corner stays");
    }
    // The page is cut short while it is scrolled to its end, and doesn't run away.
    let (w, tall) = (h.app.desks[1].s.w, h.app.desks[1].s.h);
    h.app.desks[1].act(&Op::Resize { w, h: tall + 200.0 });
    h.app.scroll = 9999.0;
    h.step(vec![]);
    let v = h.app.places(full())[1].v;
    let (tall, group) = (h.app.desks[1].s.h, *h.app.desks[1].s.groups.leaves().last().unwrap());
    let r = h.app.desks[1].s.place().group(group);
    let at = v.at + vec2(r.x + r.w * 0.2, r.bottom());
    h.hover(at);
    h.press(at, true);
    for n in 1..=5 {
        h.hover(at - vec2(0.0, 20.0 * n as f32));
    }
    assert!((h.app.desks[1].s.h - (tall - 100.0)).abs() <= 1.0, "{} from {tall}", h.app.desks[1].s.h);
    h.press(at - vec2(0.0, 100.0), false);
}
