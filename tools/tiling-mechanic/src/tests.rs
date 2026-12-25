//! A pretend mouse on the three kinds of surface.

use super::*;
use crate::grips::{Does, Held, QUICK};
use crate::tmec::{At, axis_of};
use umodo_layout::Axis;

fn slots(s: &Surface) -> usize {
    s.slot.values().filter(|s| !matches!(s.holds, Holds::Panes(_))).count()
}

/// The middle of the first inner edge of that kind.
fn edge(s: &Surface, axis: Axis, f: impl Fn(&At) -> bool) -> (f32, f32) {
    s.place().lines.iter().find(|l| l.axis == axis && f(&l.at)).expect("an edge").rect.center()
}

const ALL: [Kind; 5] = tmec::KINDS;

#[test]
fn a_corner_cuts_as_its_zone_says() {
    for kind in ALL {
        for corner in Corner::ALL {
            for (x, y, axis) in [(0.5, 0.15, Axis::Vertical), (0.5, 0.85, Axis::Vertical), (0.04, 0.5, Axis::Horizontal), (0.96, 0.5, Axis::Horizontal)] {
                let mut s = Surface::new(kind, 420.0, 300.0);
                let one = empty(&s);
                s.apply(&Op::Fill { slot: one, with: Some(if kind == Kind::Menu { "automenu" } else { "inner area" }.into()) }).unwrap();
                let mut q = Script::new(s);
                let r = q.d.s.place().slot(one);
                q.pull(one, corner, (x, y));
                q.hover(r.x + r.w * x, r.y + r.h * y);
                assert_eq!(q.d.last, Some(Ok(())), "{kind:?} {corner:?} {x} {y}");
                let s = &q.d.s;
                assert_eq!(slots(s), 2);
                let line = s.place().lines[0].clone();
                assert_eq!(line.axis, axis, "{kind:?} {corner:?} {x} {y}");
                // The new part is on the side of the corner that was dragged.
                let new = s.place().slot(empty(s));
                assert_eq!(if axis == Axis::Vertical { new.x < 1.0 } else { new.y <= tmec::BAR }, if axis == Axis::Vertical { corner.is_left() } else { corner.is_top() });
            }
        }
    }
}

#[test]
fn a_slot_of_a_row_or_column_has_one_way_only() {
    for (side, axis) in [(Edge::Right, Axis::Horizontal), (Edge::Bottom, Axis::Vertical)] {
        for (x, y) in [(0.5, 0.2), (0.1, 0.5), (0.5, 0.8), (0.9, 0.5)] {
            let mut s = Surface::new(Kind::StaxBox, 600.0, 0.0);
            let one = empty(&s);
            s.apply(&Op::AddSlot { slot: one, side }).unwrap();
            let line = s.pane.values().next().unwrap().line.clone();
            let mut q = Script::new(s);
            let (x, y) = q.pull(one, Corner::TopRight, (x, y));
            q.hover(x, y);
            let Holds::Panes(inside) = &q.d.s.slot[&one].holds else { panic!("the slot should hold two panes") };
            assert_eq!(axis_of(inside), Some(axis));
            // The row or column around it is as it was.
            assert_eq!(q.d.s.pane.values().filter(|p| p.line == line).count(), 1);
        }
    }
}

#[test]
fn a_click_on_a_corner_does_nothing() {
    let mut q = Script::new(a_box());
    let was = q.d.s.clone();
    let slot = empty(&was);
    let (x, y) = q.find(slot, |g| matches!(g, Grip::Corner { .. }));
    q.click(x, y);
    assert_eq!(q.d.s, was);
}

#[test]
fn only_a_quick_right_click_in_place_opens_the_menu_of_an_edge() {
    for (seconds, moves, opens) in [(0.05, 0.0, true), (0.2, 3.0, true), (QUICK + 0.1, 0.0, false), (0.1, 12.0, false)] {
        for s in [a_box(), a_window(Kind::Window)] {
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
    let mut q = Script::new(a_box());
    let slot = empty(&q.d.s);
    let was = q.d.s.clone();
    let (x, y) = q.find(slot, |g| matches!(g, Grip::PanePlus { side: Edge::Bottom, .. }));
    q.hover(x, y);
    q.go(x, y, true, false);
    q.go(x + 60.0, y, true, false);
    q.go(x + 60.0, y, false, false);
    assert_eq!(q.d.s, was);
    q.click(x, y);
    assert_eq!(slots(&q.d.s), slots(&was) + 1);
}

#[test]
fn a_pane_plus_adds_beside_one_pane_and_with_ctrl_along_the_whole_side() {
    for whole in [false, true] {
        let mut s = Surface::new(Kind::IdexBox, 500.0, 0.0);
        let one = empty(&s);
        s.apply(&Op::Split { slot: one, axis: Axis::Vertical, new_first: false, frac: 0.5 }).unwrap();
        let was = s.place();
        let mut q = Script::new(s);
        let (x, y) = q.find(one, |g| matches!(g, Grip::PanePlus { side: Edge::Bottom, .. }));
        q.hover(x, y);
        for left in [true, false] {
            q.time += 0.05;
            q.d.step(Mouse { x, y, left, right: false, ctrl: whole, time: q.time });
        }
        let s = &q.d.s;
        let new = *s.slot.keys().last().unwrap();
        assert_eq!(s.place().slot(new).w, if whole { s.w } else { was.slot(one).w });
        assert!(s.h > was.slot(one).h + 40.0, "it grows, and squeezes nothing");
        for (id, r) in &was.slots {
            assert!(s.place().slot(*id).w >= r.w && s.place().slot(*id).h >= r.h);
        }
    }
}

#[test]
fn only_inner_edges_can_be_dragged() {
    for s in [a_menu(), a_box(), a_window(Kind::Window)] {
        let placed = s.place();
        let (w, h) = (s.w, s.h);
        let border: Vec<(f32, f32)> = (0..200).flat_map(|n| {
            let t = n as f32 / 200.0;
            [(w * t, 0.5), (w * t, h - 0.5), (0.5, h * t), (w - 0.5, h * t)]
        }).collect();
        let mut hand = Hand::default();
        for (x, y) in border {
            if let Some(Grip::Line(l)) = hand.over(&s, &placed, x, y).map(|h| h.grip) {
                // Only where an inner edge ends at the border.
                let across = if l.axis == Axis::Vertical { (x - l.rect.center().0).abs() } else { (y - l.rect.center().1).abs() };
                assert!(across < 9.0, "{x} {y} takes {l:?}");
            }
        }
    }
}

#[test]
fn an_edge_dragged_there_and_back_is_where_it_was() {
    for s in [a_menu(), a_box(), a_window(Kind::Window)] {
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
    let mut row = Surface::new(Kind::StaxBox, 600.0, 0.0);
    let one = empty(&row);
    row.apply(&Op::AddSlot { slot: one, side: Edge::Right }).unwrap();
    let at = edge(&row, Axis::Vertical, |_| true);
    assert_eq!(names(&row, (at.0, at.1 - 20.0)), ["Horizontal Split", "Join Right", "Join Left", "Swap"]);
    // One pane at the left, two at the right: those two can't both go.
    let mut bx = Surface::new(Kind::StaxBox, 600.0, 0.0);
    let one = empty(&bx);
    bx.apply(&Op::Split { slot: one, axis: Axis::Vertical, new_first: false, frac: 0.5 }).unwrap();
    let right = empty(&bx);
    bx.apply(&Op::Split { slot: right, axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap();
    let at = edge(&bx, Axis::Vertical, |_| true);
    assert_eq!(names(&bx, (at.0, at.1 + 9.0)), ["Vertical Split", "Horizontal Split", "(Join Right)", "Join Left", "Swap"]);
    let w = a_window(Kind::Window);
    assert_eq!(names(&w, edge(&w, Axis::Vertical, |at| *at == At::Apps)), ["Vertical Split", "Horizontal Split", "Join Right", "Join Left", "Swap"]);
}

#[test]
fn a_cut_from_the_menu_waits_for_a_click() {
    let mut q = Script::new(a_window(Kind::Window));
    let was = q.d.s.clone();
    let (x, y) = edge(&was, Axis::Vertical, |at| *at == At::Apps);
    for (cancel, more) in [(true, 0), (false, 1)] {
        q.right_click(x, y);
        let r = q.d.hand.menu.as_ref().unwrap().rect(1);
        q.click(r.x + 20.0, r.y + 10.0);
        assert!(matches!(q.d.hand.held, Some(Held::Cut { axis: Axis::Horizontal })));
        let at = q.d.s.place().slot(first(&was, "Canvas"));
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
    let r = q.d.s.place().slot(first(&was, "Canvas"));
    assert!((r.h / (q.d.s.h - tmec::BAR) - 0.3).abs() < 0.02, "in a window the cut is where the click was");
}

#[test]
fn joining_the_way_the_menu_says() {
    // "Join Right": the left one stays and grows to the right.
    let mut s = Surface::new(Kind::StaxBox, 600.0, 0.0);
    let one = empty(&s);
    s.apply(&Op::Fill { slot: one, with: Some("text".into()) }).unwrap();
    s.apply(&Op::Split { slot: one, axis: Axis::Vertical, new_first: false, frac: 0.5 }).unwrap();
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
    let app = s.apps.leaves()[0];
    s.apply(&Op::SplitApp { app, axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap();
    assert!(has(&s, Edge::Top) && has(&s, Edge::Bottom) && !has(&s, Edge::Left) && !has(&s, Edge::Right), "two share the left and right sides");
    let was = s.place();
    s.apply(&Op::AddApp { side: Edge::Right }).unwrap();
    assert!(s.w > 1200.0);
    for (id, r) in &was.apps {
        assert_eq!(s.place().app(*id), *r);
    }
    let full = Surface::new(Kind::FullWindow, 1000.0, 600.0);
    assert!(!grips(&full).iter().any(|h| matches!(h.grip, Grip::AppPlus { .. } | Grip::AreaPlus { .. })));
}
