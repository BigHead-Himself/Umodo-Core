//! Editing pages, as one does by typing and with the buttons of boxes.

use boxcore::flat::Flat;
use boxcore::md;
use boxcore::page::{Block, Do, Kind, Page, Sel, Spot, TableDo};
use umodo_formats::fold::Exact;
use umodo_formats::types::text::{Line, PageHead, Style};

/// One line each: "0 title", "1 Costs" for boxes, "- point", "text".
fn page(l: &[&str]) -> Page {
    let mut b = vec![];
    for s in l {
        let (a, t) = s.split_once(' ').unwrap_or((s, ""));
        b.push(match a {
            _ if a.parse::<u32>().is_ok() => { let mut b = Block::new(Kind::Box, t); b.line.level = a.parse().ok(); b }
            "-" => Block::new(Kind::Bullet, t),
            "##" => Block::new(Kind::Title, t),
            "[pic]" => { let mut b = Block::new(Kind::Embed, t); b.line = Line { file: Some("a.png".into()), ..Default::default() }; b }
            _ => Block::new(Kind::Text, *s),
        });
    }
    Page::new(PageHead::default(), b)
}

fn show(p: &Page) -> Vec<String> {
    p.blocks
        .iter()
        .map(|b| match b.kind {
            Kind::Box => format!("{} {}", b.level(), b.text.text()).trim_end().to_string(),
            Kind::Bullet => format!("{}- {}", "  ".repeat(b.level() as usize - 1), b.text.text()),
            Kind::Title => format!("## {}", b.text.text()),
            Kind::Embed => format!("[pic] {}", b.text.text()),
            Kind::Table => b.cells.iter().map(|r| r.iter().map(Flat::text).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join("/"),
            Kind::Text => b.text.text().to_string(),
            k => format!("{k:?} {}", b.text.text()),
        })
        .collect()
}

fn at(p: &Page, block: usize, at: usize) -> Sel {
    Spot::new(p.blocks[block].key, at).into()
}

fn write(p: &mut Page, mut s: Sel, text: &str) -> Sel {
    for c in text.chars() {
        s = if c == '\n' { p.does(s, Do::Enter { soft: false }) } else { p.does(s, Do::Type(c.into(), None)) };
        if let Some(h) = p.habits(s.to) {
            s = h.into();
        }
    }
    s
}

#[test]
fn typing_makes_boxes_and_lists() {
    let mut p = page(&["0 Trip", "text"]);
    let s = at(&p, 1, 4);
    let s = write(&mut p, s, " here\n- a\nb\n\n## Too deep\nmore **strong** words\n# Costs\nx");
    assert_eq!(show(&p), ["0 Trip", "text here", "- a", "- b", "1 Too deep", "more strong words", "1 Costs", "x"]);
    assert!(p.blocks[5].text.has(5..11, Style::Bold) && !p.blocks[5].text.has(4..12, Style::Bold));
    assert_eq!(s.to.at, 1);
    // The first step back gives the typed "# " back, not the words before it.
    let mut p = page(&["0 Trip", "text", ""]);
    let s = at(&p, 2, 0);
    let s = write(&mut p, s, "# ");
    assert_eq!(show(&p), ["0 Trip", "text", "1"]);
    let (what, s) = p.go_back(false, s).unwrap();
    assert_eq!((what.as_str(), show(&p).last().unwrap().as_str(), s.to.at), ("New box", "# ", 2));
    p.go_back(true, s).unwrap();
    assert_eq!(show(&p), ["0 Trip", "text", "1"]);
    // In a box with nothing in it, it is the title of that box.
    let mut p = page(&["0", ""]);
    let s = at(&p, 1, 0);
    let s = write(&mut p, s, "# Boats\nthree");
    assert_eq!(show(&p), ["0 Boats", "three"]);
    p.go_back(false, s).unwrap();
    let mut p = page(&["0", "Boats"]);
    let s = at(&p, 1, 0);
    let s = write(&mut p, s, "# ");
    assert_eq!((show(&p), s.to.at), (vec!["0 Boats".to_string(), String::new()], 0));
}

#[test]
fn boxes_have_parents_by_order_and_level() {
    let p = page(&["0 T", "1 A", "a", "2 A1", "4 A1a", "1 B", "2 B1"]);
    let b = p.boxes();
    let numbers: Vec<String> = b.iter().map(|b| b.number.iter().map(usize::to_string).collect::<Vec<_>>().join(".")).collect();
    assert_eq!(numbers, ["", "1", "1.1", "1.1.1", "2", "2.1"]);
    assert_eq!((b[1].own.clone(), b[1].end), (1..3, 5));
    assert_eq!(b[5].parent, Some(4));
}

#[test]
fn boxes_move_with_what_is_under_them() {
    let mut p = page(&["0 T", "1 A", "a", "2 A1", "1 B", "b", "1 C"]);
    let s = at(&p, 4, 0);
    p.does(s, Do::MoveBox { up: true });
    assert_eq!(show(&p), ["0 T", "1 B", "b", "1 A", "a", "2 A1", "1 C"]);
    // B can't go into anything: it is the first. A can, with A1.
    let s = at(&p, 1, 0);
    p.does(s, Do::BoxLevel(1));
    assert_eq!(show(&p)[1], "1 B");
    let s = at(&p, 4, 0);
    p.does(s, Do::BoxLevel(1));
    assert_eq!(show(&p), ["0 T", "1 B", "b", "2 A", "a", "3 A1", "1 C"]);
    // Out again, behind what else is in B.
    let mut p = page(&["0 T", "1 B", "2 X", "2 Y", "1 C"]);
    let s = at(&p, 2, 0);
    p.does(s, Do::BoxLevel(-1));
    assert_eq!(show(&p), ["0 T", "1 B", "2 Y", "1 X", "1 C"]);
    let (y, c) = (p.blocks[2].key, p.blocks[4].key);
    p.does(Spot::new(c, 0).into(), Do::Under { parent: y, at: 0 });
    assert_eq!(show(&p), ["0 T", "1 B", "2 Y", "3 C", "1 X"]);
    // Not below itself.
    let b = p.blocks[1].key;
    p.does(Spot::new(b, 0).into(), Do::Under { parent: y, at: 0 });
    assert_eq!(show(&p)[1], "1 B");
}

#[test]
fn dividing_and_merging() {
    let mut p = page(&["0 T", "1 A", "one two", "three", "2 A1"]);
    let s = at(&p, 2, 4);
    let s = p.does(s, Do::Divide);
    // A box under A follows, so the new one is under A too: A1 keeps its parent.
    assert_eq!(show(&p), ["0 T", "1 A", "one ", "2", "two", "three", "2 A1"]);
    let s = write(&mut p, s, "New");
    let s = p.does(at(&p, 3, 0).to.into(), Do::Back { word: false }).to.at + s.to.at;
    assert_eq!(s, 3);
    assert_eq!(show(&p), ["0 T", "1 A", "one ", "## New", "two", "three", "2 A1"]);
    let s = at(&p, 3, 0);
    p.does(s, Do::Divide);
    assert_eq!(show(&p)[3], "2 New");
    let s = at(&p, 1, 0);
    p.does(s, Do::NewBox(Box::default()));
    assert_eq!(show(&p), ["0 T", "1 A", "one ", "2", "2 New", "two", "three", "2 A1"]);
    p.does(at(&p, 1, 0), Do::RemoveBox);
    assert_eq!(show(&p), ["0 T", "1", "1 New", "two", "three", "1 A1"]);
}

#[test]
fn what_is_selected_goes_and_comes_back() {
    let mut p = page(&["0 T", "hello world", "[pic] a", "- point", "last line"]);
    let sel = Sel { from: at(&p, 4, 5).to, to: at(&p, 1, 6).to };
    let copied = p.copy(sel);
    assert_eq!(md::export(&copied, 0), "world\n\n![a](a.png)\n\n- point\n\nlast");
    let s = p.does(sel, Do::Remove);
    assert_eq!(show(&p), ["0 T", "hello line"]);
    assert_eq!(s.to.at, 6);
    let s = p.does(s, Do::Paste(copied));
    assert_eq!(show(&p), ["0 T", "hello world", "[pic] a", "- point", "last line"]);
    assert_eq!(s.to.at, 5);
    p.go_back(false, s);
    p.go_back(false, s);
    assert_eq!(show(&p)[4], "last line");
    // Backspace at a line below a picture takes the picture first into sight, then away.
    let s = p.does(at(&p, 3, 0), Do::Back { word: false });
    let s = p.does(s, Do::Back { word: false });
    assert_eq!(show(&p)[3], "point");
    let s = p.does(s, Do::Back { word: false });
    assert_eq!(show(&p), ["0 T", "hello world", "point", "last line"]);
    let _ = s;
}

#[test]
fn tables() {
    let mut t = Block::new(Kind::Table, "");
    t.cells = vec![vec!["a".into(), "b".into()], vec!["c".into(), "d".into()]];
    let mut p = Page::new(PageHead::default(), vec![Block::new(Kind::Box, "T"), t]);
    let key = p.blocks[1].key;
    let s = Spot { block: key, cell: 3, at: 1 };
    let s = p.does(s.into(), Do::Enter { soft: false });
    write(&mut p, s, "new");
    assert_eq!(show(&p)[1], "a|b/c|d/|new");
    let s = p.does(Spot { block: key, cell: 1, at: 0 }.into(), Do::Table(TableDo::Column { after: false }));
    assert_eq!((show(&p)[1].as_str(), s.to.cell), ("a||b/c||d/||new", 1));
    let s = p.does(s, Do::Table(TableDo::RemoveColumn));
    p.does(s, Do::Table(TableDo::RemoveRow));
    assert_eq!(show(&p)[1], "c|d/|new");
}

#[test]
fn words_are_found_in_any_case() {
    let p = page(&["0 Straße", "Two words, two WORDS", "- two"]);
    let f = |w: &str, whole| p.find(w, Exact::default(), whole).iter().map(|f| (p.index(f.0.block).unwrap(), f.0.at, f.1)).collect::<Vec<_>>();
    assert_eq!(f("two", false), [(1, 0, 3), (1, 11, 3), (2, 0, 3)]);
    assert_eq!(f("word", true), []);
    assert_eq!(f("words", true).len(), 2);
    assert_eq!(p.word_count(None), 6);
}
