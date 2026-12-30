//! What a page holds decides which file it is, and nobody has to think of it.

use boxcore::file::{Doc, Form, page_at};
use boxcore::page::{Block, Do, Kind, Spot};
use std::path::{Path, PathBuf};
use umodo_formats::types::common::Link;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let p = std::env::temp_dir().join(format!("umodo-boxcore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
    fn all(&self) -> Vec<String> {
        fn go(p: &Path, at: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let n = format!("{at}{}", e.file_name().to_string_lossy());
                if e.path().is_dir() { go(&e.path(), &format!("{n}/"), out) } else if !n.ends_with(".tcore") { out.push(n) }
            }
        }
        let mut out = vec![];
        go(&self.0, "", &mut out);
        out.sort();
        out
    }
    fn read(&self, n: &str) -> String {
        std::fs::read_to_string(self.0.join(n)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn embed(f: &str) -> Block {
    let mut b = Block::new(Kind::Embed, f);
    b.line.file = Some(Link::At(f.into()));
    b
}

#[test]
fn a_page_becomes_what_it_holds() {
    let f = Folder::new("forms");
    let mut d = Doc::new(&f.0);
    d.save().unwrap();
    assert_eq!(f.all(), Vec::<String>::new());
    let s = d.page.first();
    let text = d.page.blocks[1].key;
    d.page.does(Spot::new(text, 0).into(), Do::Type("Lisbon and Porto, in three weeks: a plan".into(), None));
    let _ = s;
    d.save().unwrap();
    assert_eq!(f.all(), ["Lisbon and Porto in three weeks a plan.boxy"].map(|s| s.replace("Porto in", "Porto, in")));
    // Its title gives it another name.
    let title = d.page.blocks[0].key;
    d.page.does(Spot::new(title, 0).into(), Do::Type("Trip".into(), None));
    d.save().unwrap();
    assert!(d.name_after_title().unwrap());
    assert_eq!(f.all(), ["Trip.boxy"]);
    // A second box makes a stak of it, a file of its own a folder.
    let s = d.page.does(Spot::new(text, 0).into(), Do::NewBox(Box::new(Block::new(Kind::Box, "Costs"))));
    d.save().unwrap();
    assert_eq!(f.all(), ["Trip.stak"]);
    std::fs::write(f.0.join("budget.csv"), "a,b").unwrap();
    d.page.does(s, Do::Insert(vec![embed("budget.csv")]));
    d.save().unwrap();
    assert_eq!(f.all(), ["Trip/_.stak", "Trip/budget.csv"]);
    let id = d.page.blocks[2].line.id.clone().unwrap();
    let t = f.read("Trip/_.stak");
    assert!(t.starts_with("{\"umodo\":\"stak/1\",\"title\":\"Trip\"}\n{\"text\":\"Lisbon"), "{t}");
    assert!(t.contains(&format!("{{\"box\":\"Costs\",\"id\":\"{id}\",\"level\":1}}\n{{\"embed\":\"budget.csv\",\"file\":\"budget.csv\"}}")), "{t}");
    // Read again, it is the same, and it knows how it came to be.
    let again = Doc::open(&f.0.join("Trip")).unwrap();
    assert_eq!(again.page.blocks.len(), d.page.blocks.len());
    assert!(again.history().steps.len() >= 3);
    let first = again.as_it_was(1);
    assert_eq!((first.blocks.len(), first.title().as_str()), (2, ""));
    // Without the file it is one file again.
    let e = d.page.blocks.iter().find(|b| b.kind == Kind::Embed).unwrap().key;
    d.page.does(Spot::new(e, 0).into(), Do::Delete { word: false });
    std::fs::remove_file(f.0.join("Trip/budget.csv")).unwrap();
    d.save().unwrap();
    assert_eq!(f.all(), ["Trip.stak"]);
}

#[test]
fn a_file_with_a_word_about_it() {
    let f = Folder::new("beside");
    std::fs::write(f.0.join("photo.png"), "no picture").unwrap();
    let mut d = Doc::open(&f.0.join("photo.png")).unwrap();
    assert_eq!(d.form, Form::Shown);
    d.save().unwrap();
    assert_eq!(f.all(), ["photo.png"]);
    let e = d.page.blocks[1].key;
    d.page.does(Spot::new(e, 0).into(), Do::Type("The harbor".into(), None));
    d.save().unwrap();
    assert_eq!(f.all(), ["photo.png", "photo.png.boxy"]);
    assert_eq!(page_at(&f.0.join("photo.png")), f.0.join("photo.png.boxy"));
    std::fs::write(f.0.join("second.png"), "").unwrap();
    let e = d.page.blocks[1].key;
    d.page.does(Spot::new(e, 0).into(), Do::Insert(vec![embed("second.png")]));
    d.save().unwrap();
    assert_eq!(f.all(), ["photo/_.boxy", "photo/photo.png", "photo/second.png"]);
}

#[test]
fn others_may_write_too() {
    let f = Folder::new("others");
    let p = f.0.join("Plan.stak");
    let text = "{\"umodo\":\"stak/1\",\"title\":\"Plan\"}\n{\"text\":\"one\"}\n{\"box\":\"A\",\"id\":\"aaaa\",\"level\":1}\n{\"mindoo:x\":1}\nnot a line\n{\"text\":\"two\"}\n";
    std::fs::write(&p, text).unwrap();
    let mut d = Doc::open(&p).unwrap();
    // Nothing is written if nothing has changed, and what can't be read stays.
    d.save().unwrap();
    assert_eq!(f.read("Plan.stak"), text);
    let one = d.page.blocks[1].key;
    d.page.does(Spot::new(one, 3).into(), Do::Type("!".into(), None));
    // Meanwhile, somebody adds a line at the end.
    std::fs::write(&p, format!("{text}{{\"text\":\"three\"}}\n")).unwrap();
    d.save().unwrap();
    assert_eq!(f.read("Plan.stak"), text.replace("one", "one!") + "{\"text\":\"three\"}\n");
    assert_eq!(d.page.blocks.last().unwrap().text.text(), "three");
    assert_eq!(d.page.blocks[1].key, one);
    // Markdown: only the changed line.
    let m = f.0.join("note.md");
    std::fs::write(&m, "# T\r\n\r\n* a\r\n* b\r\n").unwrap();
    let mut d = Doc::open(&m).unwrap();
    let b = d.page.blocks[3].key;
    d.page.does(Spot::new(b, 1).into(), Do::Type("c".into(), None));
    d.save().unwrap();
    assert_eq!(f.read("note.md"), "# T\r\n\r\n* a\r\n- bc\r\n");
    let s = Spot::new(b, 2).into();
    d.page.does(s, Do::Enter { soft: false });
    d.save().unwrap();
    assert_eq!(d.page.blocks.len(), 5);
}
