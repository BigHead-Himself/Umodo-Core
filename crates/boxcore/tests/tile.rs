//! Boxes, panes and slots as `tmec` has them, and back into the lines of a page.

use boxcore::page::{Block, Kind, Page};
use boxcore::tile::Plan;
use std::collections::{BTreeMap, HashMap};
use umodo_formats::types::text::Line;
use tmec::{Edge, Holds, Op, Surface, Target};

const TRIP: &str = r#"{"umodo":"stak/1","title":"Trip","boxes":{"stacked":["c7k2",{"beside":["t5m8","h3n6"],"widths":[0.55,0.45]},"z9z9"]}}
{"text":"What we need."}
{"box":"Route","id":"c7k2","level":1}
{"text":"From the gate"}
{"text":"to the mill."}
{"panes":{"beside":[{"row":["a","b"],"widths":[0.3,0.7]},{"stacked":["c","d"]}]}}
{"embed":"map.png","slot":"a"}
{"text":"The map","slot":"b"}
{"bullet":"and more of it","slot":"b"}
{"text":"below","slot":"c"}
{"empty":true,"slot":"d"}
{"table":[["Who","What"],["Mara","tea"]],"header":true}
{"box":"Food","id":"t5m8","level":2}
{"text":"Bread"}
{"box":"Drinks","id":"h3n6","level":2}
{"text":"Water"}
{"box":"Last","id":"z9z9","level":1}
"#;

fn read(t: &str) -> Page {
    let mut rows = t.lines();
    let head = serde_json::from_str(rows.next().unwrap()).unwrap();
    let mut all = vec![Block::new(Kind::Box, "Trip")];
    all.extend(rows.map(|l| {
        let line: Line = serde_json::from_str(l).unwrap();
        Block::from(line)
    }));
    Page::new(head, all)
}

fn text(p: &Page) -> String {
    let rows = p.blocks.iter().skip(1).map(|b| serde_json::to_string(&b.to_line()).unwrap());
    std::iter::once(serde_json::to_string(&p.head).unwrap()).chain(rows).collect::<Vec<_>>().join("\n")
}

fn plan(p: &Page) -> Plan {
    let all = p.boxes();
    Plan::read(p, tmec::Kind::Page, &all[1..], p.head.boxes.as_ref(), 760.0, &HashMap::new(), &|_| false, &Default::default())
}

/// Does something with it, and gives the page then.
fn done(p: &mut Page, f: impl FnOnce(&Plan, &mut Surface)) -> String {
    let l = plan(p);
    let mut s = l.s.clone();
    f(&l, &mut s);
    s.check().unwrap();
    let (lines, lie) = l.write(&s, p, &BTreeMap::new());
    let all = p.boxes();
    p.laid("Tile", None, Default::default(), all[1].own.start..p.blocks.len(), lines, Some(lie));
    text(p)
}

fn slot(l: &Plan, p: &Page, text: &str) -> u64 {
    let key = p.blocks.iter().find(|b| b.text.text() == text).unwrap().key.to_string();
    *l.s.slot.iter().find(|(_, s)| s.holds == Holds::Content(key.clone())).unwrap().0
}

#[test]
fn as_it_was() {
    let mut p = read(TRIP);
    let was = text(&p);
    assert_eq!(done(&mut p, |_, _| ()), was);
    assert!(was.contains(r#""beside":["t5m8","h3n6"],"widths":[0.55,0.45]"#), "{was}");
}

#[test]
fn slots_panes_and_boxes_are_added() {
    // A slot beside a text that is a pane by itself makes a row of two.
    let mut p = read(TRIP);
    let q = read(TRIP);
    let t = done(&mut p, |l, s| s.apply(&Op::Add { by: Target::Slot(slot(l, &q, "From the gate")), side: Edge::Right }).unwrap());
    let i = p.blocks.iter().position(|b| b.text.text() == "From the gate").unwrap();
    assert_eq!((p.blocks[i - 1].kind, p.blocks[i + 2].kind), (Kind::Panes, Kind::Empty), "{t}");
    assert!(p.blocks[i].line.slot.is_some() && p.blocks[i + 1].line.slot == p.blocks[i].line.slot, "{t}");
    // Another box below a whole row, which stays beside each other.
    let t = done(&mut p, |l, s| {
        let g = l.boxes.iter().find(|b| p_name(&q, b.1) == "Drinks").unwrap().0;
        s.apply(&Op::Add { by: Target::Group(g), side: Edge::Bottom }).unwrap();
    });
    assert!(t.contains(r#"{"beside":["t5m8","h3n6"],"widths":[0.55,0.45]}"#), "{t}");
    assert_eq!(p.boxes().len(), 6);
    // And one beside, which shares the room with both.
    let t = done(&mut p, |l, s| {
        let g = l.boxes.iter().find(|b| p_name(&q, b.1) == "Drinks").unwrap().0;
        s.apply(&Op::Add { by: Target::Group(g), side: Edge::Right }).unwrap();
    });
    assert_eq!(p.head.boxes.as_ref().map(|b| serde_json::to_string(b).unwrap().matches("beside").count()), Some(1), "{t}");
    assert_eq!(p.boxes().len(), 7);
    // All of it is taken back, one step after the other.
    for _ in 0..3 {
        p.go_back(false, Default::default());
    }
    assert_eq!(text(&p), text(&read(TRIP)));
}

fn p_name(p: &Page, key: u64) -> String {
    p.get(key).map(|b| b.text.text().to_string()).unwrap_or_default()
}

#[test]
fn boxes_that_move_leave_their_row() {
    let mut p = read(TRIP);
    let k = p.boxes()[2].key;
    // Out of its parent, behind the other: the row is one no more.
    p.does(boxcore::page::Spot::new(k, 0).into(), boxcore::page::Do::MoveBox { up: false });
    let t = text(&p);
    assert!(!t.contains("beside\":[\"t5m8\""), "{t}");
    // Without the second one, neither.
    let mut p = read(TRIP);
    let k = p.boxes()[3].key;
    p.does(boxcore::page::Spot::new(k, 0).into(), boxcore::page::Do::RemoveBox);
    assert!(p.head.boxes.is_none(), "{:?}", p.head.boxes);
}
