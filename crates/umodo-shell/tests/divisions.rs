//! Panels of several divisions: their buttons, their sizes, how they are closed, and what is kept of them.

use egui::{Pos2, Ui, pos2};
use std::sync::Arc;
use umodo_host::*;
use umodo_shell::NoDesk;
use umodo_shell::layout::SideGeo;
use umodo_shell::model::State;
use umodo_shell::quiet::Quiet;

const NAMES: [&str; 6] = ["Ant", "Bee", "Cat", "Dog", "Eel", "Fox"];

struct Parts(Vec<Panel>);

impl App for Parts {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("parts", "Parts", "square", 40.0, "Has many panels");
        m.areas.push(self.0.iter().cloned().fold(AreaKind::new("main", "Main", "square", "All of it").bare(), AreaKind::panel));
        m.sections = NAMES.iter().map(|n| { let s = Section::new(&n.to_lowercase(), n, "square", "One of six"); if *n == "Fox" { s.rows() } else { s } }).collect();
        m
    }
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        if let Part::Section(name) = v.part {
            ui.label(format!("This is the {name}"));
        }
    }
}

fn open(panels: Vec<Panel>) -> Quiet {
    let mut q = Quiet::new(1000.0, 700.0, Hello::default(), Arc::new(NoDesk));
    let p = panels.clone();
    let start = move |bell| {
        let p = p.clone();
        Ok(umodo_host::start("parts", move || Box::new(Parts(p)), Arc::new(NoServices), bell))
    };
    q.shell.install(Parts(panels).manifest(), Arc::new(start));
    q.shell.open_window("parts");
    q.settle();
    q.at(500.0, 350.0);
    q
}

fn side(q: &Quiet, e: Edge) -> SideGeo {
    q.shell.live[&q.win].geo.inner[0].sides.iter().find(|s| s.edge == e).unwrap().clone()
}

/// How wide its divisions are, or how high at the top and the bottom.
fn sizes(q: &Quiet, e: Edge) -> Vec<f32> {
    side(q, e).divisions.iter().map(|d| if e.upright() { d.rect.width() } else { d.rect.height() }).collect()
}

fn click(q: &mut Quiet, at: Pos2) {
    q.click_at(at.x, at.y);
}

/// Drags the handle by so much away from the edge.
fn pull(q: &mut Quiet, e: Edge, by: f32) {
    let h = side(q, e).handle.unwrap().center();
    let to = match e { Edge::Left => pos2(h.x + by, h.y), Edge::Right => pos2(h.x - by, h.y), Edge::Top => pos2(h.x, h.y + by), Edge::Bottom => pos2(h.x, h.y - by) };
    q.drag((h.x, h.y), (to.x, to.y));
}

fn near(a: &[f32], b: &[f32]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2.0), "{a:?} instead of {b:?}");
}

#[test]
fn every_division_has_its_buttons() {
    for e in Edge::ALL {
        let q = open(vec![Panel::at(e).with(Division::new(100.0, &["ant"])).with(Division::new(140.0, &["bee", "cat"])).with(Division::new(120.0, &["dog"]).hidden(&["eel"]))]);
        let s = side(&q, e);
        assert_eq!(s.divisions.len(), 3);
        for d in &s.divisions {
            let strip = d.strip.as_ref().unwrap_or_else(|| panic!("division {} at the {e:?} has no buttons", d.n));
            assert_eq!(strip.cells.len(), d.sections.len());
            assert!(strip.zone.iter().chain(&strip.cells).chain(&strip.plus).all(|r| d.rect.contains_rect(*r)), "{e:?} {}: {strip:?} in {:?}", d.n, d.rect);
            // The buttons don't lie on each other.
            let all: Vec<_> = strip.zone.iter().chain(&strip.cells).chain(&strip.plus).collect();
            for (n, a) in all.iter().enumerate() {
                assert!(all[n + 1..].iter().all(|b| !a.shrink(0.5).intersects(b.shrink(0.5))), "{e:?} {}: {strip:?}", d.n);
            }
            assert!(strip.plus.is_some(), "a plus: one of the sections is hidden");
        }
    }
}

#[test]
fn the_handle_sizes_all_that_are_not_fixed() {
    for e in Edge::ALL {
        // One that is fixed, and those between it and the edge, stay as they are.
        let mut q = open(vec![Panel::at(e).with(Division::new(70.0, &["ant"])).with(Division::new(80.0, &["bee"]).fixed()).with(Division::new(120.0, &["cat"])).with(Division::new(60.0, &["dog"]))]);
        near(&sizes(&q, e), &[70.0, 80.0, 120.0, 60.0]);
        pull(&mut q, e, 90.0);
        near(&sizes(&q, e), &[70.0, 80.0, 180.0, 90.0]);
        pull(&mut q, e, -60.0);
        near(&sizes(&q, e), &[70.0, 80.0, 140.0, 70.0]);
        // The line between two shares what they have.
        let l = side(&q, e).divisions[2].line.unwrap().center();
        let to = match e { Edge::Left => pos2(l.x - 30.0, l.y), Edge::Right => pos2(l.x + 30.0, l.y), Edge::Top => pos2(l.x, l.y - 30.0), Edge::Bottom => pos2(l.x, l.y + 30.0) };
        q.drag((l.x, l.y), (to.x, to.y));
        near(&sizes(&q, e), &[70.0, 80.0, 110.0, 100.0]);
        assert!(side(&q, e).divisions[..2].iter().all(|d| d.line.is_none()), "nothing to drag at one that is fixed");
    }
}

#[test]
fn a_division_is_closed_and_brought_back() {
    let mut q = open(vec![Panel::at(Edge::Left).with(Division::new(150.0, &["ant"])).with(Division::new(160.0, &["bee"]))]);
    let x = side(&q, Edge::Left).divisions[1].strip.clone().unwrap().zone[1].center();
    click(&mut q, x);
    q.click("Close it and hide its section");
    assert!(q.says("This is the ant") && !q.says("This is the bee"));
    near(&sizes(&q, Edge::Left), &[150.0]);
    // The plus of the one that is left knows about it.
    let plus = side(&q, Edge::Left).divisions[0].strip.clone().unwrap().plus.expect("a plus").center();
    click(&mut q, plus);
    q.click("Bee");
    assert!(q.says("This is the ant") && q.says("This is the bee"));
    // The last one closes the panel, and comes back with it.
    let x = side(&q, Edge::Left).divisions[0].strip.clone().unwrap().zone[1].center();
    click(&mut q, x);
    q.click("Close the panel");
    assert!(!side(&q, Edge::Left).open);
    q.at(500.0, 350.0).hot("`+A");
    assert!(q.says("This is the ant"));
}

#[test]
fn a_section_of_rows_shows_whole_rows() {
    let mut q = open(vec![Panel::at(Edge::Top).with(Division::new(0.0, &["fox"]))]);
    let one = sizes(&q, Edge::Top)[0];
    assert!((20.0..45.0).contains(&one), "one row at first: {one}");
    pull(&mut q, Edge::Top, 12.0);
    near(&sizes(&q, Edge::Top), &[one]);
    pull(&mut q, Edge::Top, 30.0);
    let two = sizes(&q, Edge::Top)[0];
    assert!((one + 20.0..one + 40.0).contains(&two), "two rows: {one}, {two}");
}

#[test]
fn it_is_kept() {
    let mut q = open(vec![Panel::at(Edge::Left).with(Division::new(150.0, &["ant"])).with(Division::new(160.0, &["bee"]).inactive(&["cat"])).with(Division::new(90.0, &["dog"]).hidden(&["eel"]))]);
    pull(&mut q, Edge::Left, 40.0);
    let x = side(&q, Edge::Left).divisions[2].strip.clone().unwrap().zone[1].center();
    click(&mut q, x);
    q.click("Close it and hide its section");
    let work = q.shell.window(q.win).unwrap().now().clone();
    let known: std::collections::BTreeMap<String, Manifest> = q.shell.apps.known.iter().map(|(n, k)| (n.clone(), k.manifest.clone())).collect();
    let text = serde_json::to_string(&umodo_shell::model::write(&work, &|n: &str| known.get(n).cloned())).unwrap();
    let again = q.shell.make(|m| m.read(&serde_json::from_str(&text).unwrap()));
    let of = |w: &umodo_shell::model::Work| w.inner.values().next().unwrap().now().panels.side(Edge::Left).divisions.iter().map(|d| (d.size.round(), d.sections.iter().map(|s| (s.name.clone(), s.state)).collect::<Vec<_>>())).collect::<Vec<_>>();
    let (a, b) = (of(&work), of(&again));
    assert_eq!(a[..2], b[..2], "{text}");
    let shut = |l: &[(f32, Vec<(String, State)>)]| { let mut l: Vec<String> = l.iter().flat_map(|d| &d.1).filter(|s| s.1 == State::Hidden).map(|s| s.0.clone()).collect(); l.sort(); l };
    assert_eq!(shut(&a), ["cheat-sheet", "dog", "eel"]);
    assert_eq!(shut(&b), ["cheat-sheet", "dog", "eel"], "{text}");
}
