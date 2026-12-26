//! A pretend mouse on the three kinds of surface.

use super::*;
use crate::grips::{BESIDE, CORNER_REACH, Does, Held, QUICK, REACH};
use crate::tmec::{At, axis_of};
use umodo_layout::Rect;

fn slots(s: &Surface) -> usize {
    s.slot.values().filter(|s| !matches!(s.holds, Holds::Panes(_))).count()
}

/// The middle of the first inner edge of that kind.
fn edge(s: &Surface, axis: Axis, f: impl Fn(&At) -> bool) -> (f32, f32) {
    s.place().lines.iter().find(|l| l.axis == axis && f(&l.at)).expect("an edge").rect.center()
}

const ALL: [Kind; 5] = tmec::KINDS;

/// What the corners of a surface with a single slot can split: without Ctrl, and with it.
fn targets(s: &Surface) -> Vec<Target> {
    let slot = empty(s);
    let outer = if s.kind.rules().groups == tmec::Groups::One { Target::Pane(s.pane_of(slot).unwrap()) } else { Target::Group(s.group_of(slot).unwrap()) };
    vec![outer, Target::Slot(slot)]
}

#[test]
fn a_corner_cuts_as_its_zone_says() {
    for kind in ALL {
        for corner in Corner::ALL {
            for (x, y, axis) in [(0.5, 0.15, Axis::Vertical), (0.5, 0.85, Axis::Vertical), (0.04, 0.5, Axis::Horizontal), (0.96, 0.5, Axis::Horizontal)] {
                for n in 0..2 {
                    let mut s = Surface::new(kind, 420.0, 300.0);
                    let of = targets(&s)[n];
                    let one = empty(&s);
                    s.apply(&Op::Fill { slot: one, with: Some(if kind == Kind::Menu { "automenu" } else { "inner area" }.into()) }).unwrap();
                    let mut q = Script::new(s);
                    q.pull(of, corner, (x, y));
                    assert_eq!(q.ctrl, n == 1, "purple corners need Ctrl, mint ones none");
                    q.drop();
                    assert_eq!(q.d.last, Some(Ok(())), "{kind:?} {of:?} {corner:?} {x} {y}");
                    let s = &q.d.s;
                    assert_eq!(slots(s), 2);
                    assert_eq!(s.group.len(), if matches!(of, Target::Group(_)) { 2 } else { 1 });
                    let placed = s.place();
                    assert_eq!(placed.lines[0].axis, axis, "{kind:?} {of:?} {corner:?} {x} {y}");
                    // The new part is empty, and on the side of the corner that was dragged.
                    let new = placed.slot(empty(s));
                    let old = placed.slot(one);
                    let before = if axis == Axis::Vertical { new.x < old.x } else { new.y < old.y };
                    assert_eq!(before, if axis == Axis::Vertical { corner.is_left() } else { corner.is_top() });
                }
            }
        }
    }
}

#[test]
fn a_mint_corner_splits_a_whole_pane_and_a_purple_one_only_its_slot() {
    for kind in [Kind::Menu, Kind::Page] {
        let mut s = Surface::new(kind, 600.0, 0.0);
        let one = empty(&s);
        s.apply(&Op::AddSlot { slot: one, side: Edge::Right }).unwrap();
        s.apply(&Op::AddSlot { slot: one, side: Edge::Right }).unwrap();
        let pane = s.pane_of(one).unwrap();
        let row = s.pane[&pane].line.clone();
        // On a page, the lower corners are those of the box; the upper ones, below its heading, are the pane's.
        let mut q = Script::new(s.clone());
        q.pull(Target::Pane(pane), Corner::TopLeft, (0.01, 0.5));
        q.drop();
        assert_eq!((q.d.s.pane.len(), slots(&q.d.s)), (2, 4), "{kind:?}: a pane with one slot more");
        assert_eq!(q.d.s.pane[&pane].line, row, "the row is as it was");
        let placed = q.d.s.place();
        assert_eq!(placed.slot(empty(&q.d.s)).w, 600.0, "the new one is as wide as the whole pane");
        let mut q = Script::new(s);
        q.pull(Target::Slot(one), Corner::TopLeft, (0.1, 0.5));
        q.drop();
        assert!(matches!(q.d.s.slot[&one].holds, Holds::Panes(_)));
        assert_eq!(q.d.s.pane[&pane].line, row);
    }
}

#[test]
fn in_the_lower_corners_of_a_box_its_panes_have_none() {
    let s = a_page();
    let placed = s.place();
    let all = handles(&s, &placed, None);
    let at = |of: Target, corner: Corner| all.iter().any(|h| h.grip == Grip::Corner { of, corner });
    let trip = s.groups.leaves()[0];
    let upper = s.pane_of(first(&s, "text")).unwrap();
    let lower = s.pane_of(first(&s, "picture")).unwrap();
    assert!(Corner::ALL.iter().all(|c| at(Target::Group(trip), *c) && at(Target::Pane(upper), *c)));
    assert!(at(Target::Pane(lower), Corner::TopLeft) && !at(Target::Pane(lower), Corner::BottomLeft) && !at(Target::Pane(lower), Corner::BottomRight));
}

#[test]
fn ctrl_switches_between_the_two_sets_at_once() {
    for kind in ALL {
        let s = Surface::new(kind, 500.0, 300.0);
        let r = s.place().slot(empty(&s));
        let mut q = Script::new(s);
        // Right in the lower corner, without moving the mouse.
        for ctrl in [false, true, false] {
            q.ctrl = ctrl;
            q.hover(r.right() - 3.0, r.bottom() - 3.0);
            let Some(Grip::Corner { of, .. }) = q.d.over.as_ref().map(|h| h.grip.clone()) else { panic!("{kind:?}, Ctrl {ctrl}: no corner") };
            assert_eq!(matches!(of, Target::Slot(_)), ctrl);
        }
    }
}

#[test]
fn a_corner_shows_only_as_the_mouse_comes_close() {
    let s = a_page();
    let trip = s.groups.leaves()[0];
    let r = s.place().group(trip);
    let mut q = Script::new(s);
    let mut shows = |far: f32| {
        q.hover(r.x + far, r.y);
        let near = q.d.hand.near.unwrap();
        handles(&q.d.s, &q.d.s.place(), Some(&near)).iter().filter(|h| matches!(h.grip, Grip::Corner { .. })).map(|h| h.show).fold(0.0, f32::max)
    };
    assert_eq!(shows(CORNER_REACH + 1.0), 0.0);
    let (far, close, there) = (shows(20.0), shows(12.0), shows(1.0));
    assert!(0.0 < far && far < close && close < there && there == 1.0, "{far} {close} {there}");
}

/// Hue aside: the value that a color picker reads.
fn value(c: egui::Color32) -> f32 {
    c.r().max(c.g()).max(c.b()) as f32 / 255.0 * 100.0
}

#[test]
fn borders_have_the_brightness_that_was_asked_for() {
    for c in [look::MINT_LINE, look::PURPLE_LINE] {
        assert_eq!(value(c).round(), 66.0);
    }
    for kind in ALL {
        let (quiet, active) = (look::neutral(look::quiet(kind)), look::neutral(look::quiet(kind) + look::ACTIVE));
        assert!((value(active) - value(quiet) - 15.0).abs() < 0.5, "{kind:?}");
    }
    assert_eq!(REACH, 15.0);
}

#[test]
fn a_slot_of_a_row_or_column_has_one_way_only() {
    for (side, axis) in [(Edge::Right, Axis::Horizontal), (Edge::Bottom, Axis::Vertical)] {
        for (x, y) in [(0.5, 0.2), (0.1, 0.5), (0.5, 0.8), (0.9, 0.5)] {
            let mut s = Surface::new(Kind::Page, 600.0, 0.0);
            let one = empty(&s);
            s.apply(&Op::AddSlot { slot: one, side }).unwrap();
            let line = s.pane.values().next().unwrap().line.clone();
            let mut q = Script::new(s);
            q.pull(Target::Slot(one), Corner::TopRight, (x, y));
            q.drop();
            let Holds::Panes(inside) = &q.d.s.slot[&one].holds else { panic!("the slot should hold two panes") };
            assert_eq!(axis_of(inside), Some(axis));
            // The row or column around it is as it was.
            assert_eq!(q.d.s.pane.values().filter(|p| p.line == line).count(), 1);
        }
    }
}

#[test]
fn a_click_on_a_corner_does_nothing() {
    let mut q = Script::new(a_page());
    let was = q.d.s.clone();
    let slot = empty(&was);
    for purple in [false, true] {
        q.press(slot, |g| matches!(g, Grip::Corner { .. }) && g.purple() == Some(purple));
        assert_eq!(q.d.s, was);
    }
}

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
fn in_a_menu_a_right_drag_moves_the_edge_also_under_a_plus_button() {
    let mut s = filled(Kind::Menu, 240.0, 0.0, &["item"]);
    let one = first(&s, "item");
    s.apply(&Op::AddSlot { slot: one, side: Edge::Right }).unwrap();
    let mut q = Script::new(s);
    // The plus between the two slots lies right on the edge: the left button takes the plus, the right one the edge.
    let (x, y) = q.find(one, |g| matches!(g, Grip::SlotPlus { side: Edge::Right, .. }));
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
fn a_plus_needs_the_button_to_be_let_go_on_it() {
    let mut q = Script::new(a_page());
    let slot = empty(&q.d.s);
    let was = q.d.s.clone();
    let (x, y) = q.find(slot, |g| matches!(g, Grip::BoxPlus { side: Edge::Bottom, .. }));
    q.hover(x, y);
    q.go(x, y, true, false);
    q.go(x + 60.0, y, true, false);
    q.go(x + 60.0, y, false, false);
    assert_eq!(q.d.s, was);
    q.click(x, y);
    assert_eq!(q.d.s.group.len(), was.group.len() + 1);
}

fn mint(q: &Script) -> Vec<Handle> {
    let Some(near) = q.d.hand.near else { return vec![] };
    handles(&q.d.s, &q.d.s.place(), Some(&near)).into_iter().filter(|h| h.grip.is_plus() && h.grip.purple() == Some(false)).collect()
}

#[test]
fn a_mint_plus_shows_near_its_edge_only_and_there_is_one_per_edge() {
    // Two panes side by side share the upper and lower edges of a menu.
    let mut menu = Surface::new(Kind::Menu, 300.0, 0.0);
    let one = empty(&menu);
    menu.apply(&Op::Split { of: Target::Slot(one), axis: Axis::Vertical, new_first: false, frac: 0.5 }).unwrap();
    for s in [menu, a_window(Kind::Window)] {
        let (w, h, window) = (s.w, s.h, s.kind == Kind::Window);
        let mut q = Script::new(s);
        for x in [0.1, 0.25, 0.6, 0.9] {
            q.hover(w * x, h - 4.0);
            let plus = mint(&q);
            assert_eq!(plus.len(), 1, "{x}");
            // At a quarter of the whole edge, wherever along it the mouse is.
            assert_eq!(plus[0].rect.center().0, w * 0.25);
            // A window can't draw outside of itself, and doesn't see the mouse there.
            assert_eq!(plus[0].rect.bottom() < h, window);
            q.hover(w * x, h + 20.0);
            assert_eq!(mint(&q).len(), if window { 0 } else { 1 });
            q.hover(w * x, h + 60.0);
            assert_eq!(mint(&q).len(), 0, "far below");
            q.hover(w * x, h + 60.0);
            assert!(q.d.hand.near.is_none());
        }
        // It adds along the whole edge, and squeezes nothing.
        let was = q.d.s.place();
        let one = q.slot_in(Target::Group(*q.d.s.group.keys().next().unwrap()));
        q.press(one, |g| matches!(g, Grip::PanePlus { side: Edge::Bottom, .. } | Grip::AppPlus { side: Edge::Bottom }));
        let s = &q.d.s;
        assert_eq!(s.place().slot(empty(s)).w, s.w);
        assert!(s.h > h && s.w == w);
        for (id, r) in &was.slots {
            assert_eq!(s.place().slot(*id), *r);
        }
    }
}

#[test]
fn purple_plus_buttons_need_ctrl_and_are_those_of_the_active_pane() {
    let mut q = Script::new(a_page());
    let slot = empty(&q.d.s);
    let pane = q.d.s.pane_of(slot).unwrap();
    let (x, y) = q.d.s.place().slot(slot).center();
    q.hover(x, y);
    let shown = |q: &Script| handles(&q.d.s, &q.d.s.place(), q.d.hand.near.as_ref()).into_iter().filter(|h| h.grip.is_plus()).map(|h| h.grip).collect::<Vec<_>>();
    assert_eq!(shown(&q), []);
    q.ctrl = true;
    q.hover(x, y);
    let all = shown(&q);
    assert_eq!(all.len(), 4, "three slots in a row have one at each end and two between them");
    assert!(all.iter().all(|g| matches!(g, Grip::SlotPlus { slot, .. } if q.d.s.pane_of(*slot) == Some(pane))));
    // In a window, the second one of an edge that one app area takes up alone.
    let mut q = Script::new(a_window(Kind::Window));
    let (x, y) = q.d.s.place().slot(first(&q.d.s, "Canvas")).center();
    q.hover(x, y);
    assert_eq!(shown(&q), []);
    q.ctrl = true;
    q.hover(x, y);
    assert_eq!(shown(&q), [Grip::AreaPlus { group: newest(&q.d.s), side: Edge::Right }]);
}

// ----- the boxes of a page ---------------------------------------------------------------------------------------------

/// Number, title or what is in it, and level of each box, in reading order.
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
    let group = menu.groups.leaves()[0];
    menu.apply(&Op::AddPane { group, side: Edge::Right }).unwrap();
    let all = [menu, a_page(), a_window(Kind::Window)];
    file::save(&folder, &all.iter().collect::<Vec<_>>()).unwrap();
    let read = file::open(&folder, &[&a_menu(), &a_page(), &a_window(Kind::Window)]).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    for (a, b) in all.iter().zip(&read) {
        assert_eq!((a.w, a.h), (b.w, b.h));
        assert_eq!(file::seen(a), file::seen(b));
        assert_eq!(file::outline(a), file::outline(b));
    }
}

#[test]
fn a_box_gets_neighbors_on_all_sides() {
    let one = |side: Edge| {
        let mut q = Script::new(Surface::new(Kind::Page, 600.0, 0.0));
        let slot = empty(&q.d.s);
        q.press(slot, |g| matches!(g, Grip::Offer { with: "text", .. }));
        q.press(slot, |g| matches!(g, Grip::BoxPlus { side: x, .. } if *x == side));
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
    let mut s = Surface::new(Kind::Page, 632.0, 0.0);
    let by = newest(&s);
    s.apply(&Op::AddBox { by, side: Edge::Right }).unwrap();
    s.apply(&Op::AddBox { by, side: Edge::Right }).unwrap();
    let w = |s: &Surface| s.place().groups.iter().map(|g| g.1.w).collect::<Vec<_>>();
    assert_eq!(w(&s), [200.0, 200.0, 200.0]);
    s.apply(&Op::Move { at: At::Groups, path: vec![], index: 0, by: 100.0 }).unwrap();
    assert_eq!(w(&s), [300.0, 100.0, 200.0]);
    s.apply(&Op::AddBox { by, side: Edge::Left }).unwrap();
    let now = w(&s);
    assert!((now[1] / now[2] - 3.0).abs() < 0.05 && (now[1] / now[3] - 1.5).abs() < 0.05, "{now:?}");
}

#[test]
fn below_a_row_the_plus_adds_along_all_of_it() {
    let s = a_page();
    let order = s.groups.leaves();
    let was = s.place();
    // From each box of the row: the left one, the lower of the two small ones, and the right one.
    for n in [1, 3, 4] {
        let mut q = Script::new(s.clone());
        let slot = q.slot_in(Target::Group(order[n]));
        q.press(slot, |g| matches!(g, Grip::BoxPlus { side: Edge::Bottom, .. }));
        let r = q.d.s.place().group(newest(&q.d.s));
        assert_eq!((r.x, r.w), (0.0, s.w));
        assert!(r.y > was.group(order[4]).bottom());
        assert_eq!(outline(&q.d.s), said(&[("1", 1), ("1.1", 2), ("1.2", 2), ("1.3", 2), ("1.4", 2), ("1.5", 2), ("2", 1)]));
    }
    // Between the two small ones, it stays in their column.
    let mut q = Script::new(s.clone());
    let slot = q.slot_in(Target::Group(order[2]));
    q.press(slot, |g| matches!(g, Grip::BoxPlus { side: Edge::Bottom, .. }));
    assert_eq!(q.d.s.place().group(newest(&q.d.s)).w, was.group(order[2]).w);
}

#[test]
fn a_small_box_can_be_a_parent_and_own_bigger_ones() {
    // 1 and 2 side by side. The left one gets a box below it, in its own column, and then that one is its child.
    let mut q = Script::new(Surface::new(Kind::Page, 700.0, 0.0));
    let left = empty(&q.d.s);
    q.press(left, |g| matches!(g, Grip::BoxPlus { side: Edge::Right, .. }));
    let right = empty(&q.d.s);
    let of = Target::Group(q.d.s.group_of(left).unwrap());
    q.pull(of, Corner::BottomRight, (0.04, 0.5));
    q.drop();
    let child = empty(&q.d.s);
    q.press(child, |g| matches!(g, Grip::Level { deeper: true, .. }));
    assert_eq!(outline(&q.d.s), said(&[("1", 1), ("1.1", 2), ("2", 1)]));
    assert_eq!(q.d.s.parent(q.d.s.group_of(child).unwrap()), q.d.s.group_of(left));
    // A box below the whole row can be a child of the right one, which is half as wide: it is the one before it.
    q.press(right, |g| matches!(g, Grip::BoxPlus { side: Edge::Bottom, .. }));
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
        next.apply(&Op::AddBox { by: order[0], side }).unwrap();
        assert_eq!(order.iter().map(|g| next.parent(*g)).collect::<Vec<_>>(), parents, "{side:?}");
        // Between a parent and its children there is only room for another child.
        assert_eq!(next.group[&newest(&next)].level, if side.comes_first() { 1 } else { 2 }, "{side:?}");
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
    let mut s = a_page();
    let order = s.groups.leaves();
    // The first box and the row below it: the box goes.
    s.apply(&Op::Join { at: At::Groups, path: vec![], index: 0, keep_before: false }).unwrap();
    assert_eq!(s.groups.leaves(), order[1..]);
    assert_eq!(outline(&s), said(&[("1", 1), ("2", 1), ("3", 1), ("4", 1), ("5", 1)]));
    s.check().unwrap();
}

#[test]
fn the_plus_beside_a_box_stays_clear_of_the_scroll_bar() {
    let area = egui::Rect::from_min_size(pos2(500.0, 70.0), vec2(580.0, 700.0));
    let (track, thumb) = scroll_bar(area, 1000.0, 120.0);
    let page = (area.min.x + ROOM.0, area.max.x - ROOM.1);
    let button = grips::BESIDE + 8.0 + 1.5;
    assert!(page.1 + button < track.min.x - 4.0, "the button is between the box and the scroll bar");
    assert!(page.0 - button > area.min.x);
    assert!(track.contains_rect(thumb) && thumb.height() < track.height());
    // From the box to the button, the mouse doesn't lose it.
    assert!(BESIDE + 8.0 < grips::EDGE_REACH.1);
    let mut q = Script::new(a_page());
    let slot = empty(&q.d.s);
    let (x, y) = q.find(slot, |g| matches!(g, Grip::BoxPlus { side: Edge::Right, .. }));
    assert!(x > q.d.s.w);
    for n in 0..30 {
        q.hover(q.d.s.w - 4.0 + n as f32 / 29.0 * (x + 8.0 - q.d.s.w), y);
        assert!(mint(&q).iter().any(|h| matches!(h.grip, Grip::BoxPlus { side: Edge::Right, .. })), "step {n}");
    }
}

#[test]
fn only_inner_edges_can_be_dragged() {
    for s in [a_menu(), a_page(), a_window(Kind::Window)] {
        let placed = s.place();
        let (w, h) = (s.w, s.h);
        let border: Vec<(f32, f32)> = (0..200).flat_map(|n| {
            let t = n as f32 / 200.0;
            [(w * t, 0.5), (w * t, h - 0.5), (0.5, h * t), (w - 0.5, h * t)]
        }).collect();
        let mut hand = Hand::default();
        for (x, y) in border {
            if let Some(Grip::Line(l)) = hand.over(&s, &placed, &Mouse { x, y, ..Default::default() }).map(|h| h.grip) {
                // Only where an inner edge ends at the border.
                let across = if l.axis == Axis::Vertical { (x - l.rect.center().0).abs() } else { (y - l.rect.center().1).abs() };
                assert!(across < 12.0, "{x} {y} takes {l:?}");
            }
        }
    }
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
    row.apply(&Op::AddSlot { slot: one, side: Edge::Right }).unwrap();
    let at = edge(&row, Axis::Vertical, |_| true);
    assert_eq!(names(&row, (at.0, at.1 - 20.0)), ["Horizontal Split", "Join Right", "Join Left", "Swap"]);
    // One pane at the left, two at the right: those two can't both go.
    let mut bx = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&bx);
    bx.apply(&Op::Split { of: Target::Slot(one), axis: Axis::Vertical, new_first: false, frac: 0.5 }).unwrap();
    let right = empty(&bx);
    bx.apply(&Op::Split { of: Target::Slot(right), axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap();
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
fn joining_the_way_the_menu_says() {
    // "Join Right": the left one stays and grows to the right.
    let mut s = Surface::new(Kind::Page, 600.0, 0.0);
    let one = empty(&s);
    s.apply(&Op::Fill { slot: one, with: Some("text".into()) }).unwrap();
    s.apply(&Op::Split { of: Target::Slot(one), axis: Axis::Vertical, new_first: false, frac: 0.5 }).unwrap();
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

#[test]
fn a_window_grows_at_a_quarter_and_at_three_quarters() {
    let mut s = Surface::new(Kind::Window, 1000.0, 600.0);
    let grips = |s: &Surface| handles(s, &s.place(), None);
    let has = |s: &Surface, side: Edge| grips(s).iter().any(|h| matches!(h.grip, Grip::AreaPlus { side: x, .. } if x == side));
    assert!(Edge::ALL.iter().all(|e| has(&s, *e)), "one app area takes every side alone");
    let app = s.groups.leaves()[0];
    s.apply(&Op::Split { of: Target::Group(app), axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap();
    assert!(has(&s, Edge::Top) && has(&s, Edge::Bottom) && !has(&s, Edge::Left) && !has(&s, Edge::Right), "two share the left and right sides");
    let was = s.place();
    s.apply(&Op::AddApp { side: Edge::Right }).unwrap();
    assert!(s.w > 1200.0);
    for (id, r) in &was.groups {
        assert_eq!(s.place().group(*id), *r);
    }
    let full = Surface::new(Kind::FullWindow, 1000.0, 600.0);
    assert!(!grips(&full).iter().any(|h| h.grip.is_plus()));
}

// ----- the whole window -----------------------------------------------------------------------------------------------------

/// The program without a window: what egui would hand to it comes from here.
struct Head {
    app: App,
    ctx: egui::Context,
    time: f64,
    ctrl: bool,
}

impl Head {
    fn step(&mut self, mut events: Vec<egui::Event>) {
        self.time += 0.1;
        let modifiers = egui::Modifiers { ctrl: self.ctrl, command: self.ctrl, ..Default::default() };
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1500.0, 860.0))), time: Some(self.time), events, focused: true, ..Default::default() };
        let app = &mut self.app;
        let _ = self.ctx.run_ui(raw, |ui| app.step(ui.ctx()));
    }
    fn press(&mut self, at: Pos2, pressed: bool) {
        self.step(vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
}

fn window() -> Head {
    let mut h = Head { app: App::new(), ctx: egui::Context::default(), time: 0.0, ctrl: false };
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
fn in_the_window_the_side_plus_of_a_box_is_clicked_and_ctrl_changes_what_shows() {
    let mut h = window();
    let v = h.app.places(full())[1].v;
    let s = h.app.desks[1].s.clone();
    let trip = s.groups.leaves()[0];
    let r = s.place().group(trip);
    let at = v.at + vec2(r.right() + BESIDE, r.y + r.h * 0.25);
    // Pressing Ctrl without moving the mouse changes what it can take.
    for (ctrl, plus) in [(false, true), (true, false), (false, true)] {
        h.ctrl = ctrl;
        h.step(vec![egui::Event::PointerMoved(at)]);
        assert_eq!(matches!(h.app.desks[1].over.as_ref().map(|o| &o.grip), Some(Grip::BoxPlus { side: Edge::Right, .. })), plus);
    }
    h.press(at, true);
    h.press(at, false);
    assert_eq!(h.app.desks[1].s.group.len(), s.group.len() + 1);
    assert_eq!(h.app.desks[1].s.w, s.w, "the page is as wide as before");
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
    let by = newest(&h.app.desks[1].s);
    h.app.desks[1].act(&Op::AddBox { by, side: Edge::Right });
    let saved = all(&h);
    hit(&mut h, egui::Key::S);
    let app = newest(&h.app.desks[2].s);
    h.app.desks[2].act(&Op::Split { of: Target::Group(app), axis: Axis::Horizontal, new_first: true, frac: 0.5 });
    h.app.desks[1].act(&Op::AddBox { by, side: Edge::Bottom });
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
