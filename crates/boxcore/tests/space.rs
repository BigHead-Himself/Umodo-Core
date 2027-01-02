//! What is wired on a canvas is one page on disk, and cutting a wire gives the files back.

use boxcore::page::{Block, Do, Kind, Spot};
use boxcore::space::{Docs, Place, Sort, Space};
use std::path::{Path, PathBuf};
use umodo_formats::types::canvas::{LineType, Thing};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let p = std::env::temp_dir().join(format!("umodo-space-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Space::make(&p).unwrap();
        Folder(p)
    }
    fn write(&self, n: &str, t: &str) {
        let p = self.0.join(n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    }
    fn read(&self, n: &str) -> String {
        std::fs::read_to_string(self.0.join(n)).unwrap_or_default()
    }
    /// All files that a person would call theirs.
    fn all(&self) -> Vec<String> {
        fn go(p: &Path, at: &str, out: &mut Vec<String>) {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let n = format!("{at}{}", e.file_name().to_string_lossy());
                if n == "_space" || n.ends_with(".tcore") {
                    continue;
                }
                if e.path().is_dir() { go(&e.path(), &format!("{n}/"), out) } else { out.push(n) }
            }
        }
        let mut out = vec![];
        go(&self.0, "", &mut out);
        out.sort();
        out
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn boxy(title: &str, text: &str) -> String {
    format!("{{\"umodo\":\"boxy/1\",\"title\":\"{title}\",\"rows\":[{{\"text\":\"{text}\"}}]}}")
}

fn place(docs: &mut Docs, f: &Folder, n: &str, k: usize) -> Place {
    let page = docs.get(&f.0.join(n)).unwrap();
    let key = page.borrow().doc.page.boxes()[k].key;
    Place { page, key }
}

fn names(s: &Space) -> Vec<String> {
    s.entries.iter().map(|e| e.name.clone()).collect()
}

fn trash(p: &Path) -> Result<(), String> {
    std::fs::remove_file(p).map_err(|e| e.to_string())
}

#[test]
fn a_folder_is_read_as_boxes() {
    let f = Folder::new("scan");
    f.write("Mara.boxy", &boxy("Mara", "Light keeper"));
    f.write("fog.png", "x");
    f.write("fog.png.boxy", "{}");
    f.write("Trip/_.stak", "{\"umodo\":\"stak/1\",\"title\":\"Trip\"}\n{\"text\":\"Lisbon\"}\n");
    f.write("Trip/budget.csv", "a,b\n1,2\n");
    f.write("Trip/new.csv", "a,b\n1,2\n");
    f.write("References/one.png", "x");
    f.write("Other/_space/id.json", "{}");
    f.write("Other/in it.md", "x");
    f.write("~$Sheet.xlsx", "x");
    f.write("Thumbs.db", "x");
    let s = Space::open(&f.0).unwrap();
    assert_eq!(names(&s), ["fog.png", "Mara.boxy", "Other", "References/one.png", "Trip/_.stak"]);
    assert_eq!(s.entries[2].what, Sort::Space);
    // Files that somebody put in the folder of a stak are boxes at its end.
    let mut docs = Docs::default();
    let p = docs.get(&f.0.join("Trip")).unwrap();
    let l = p.borrow();
    let t: Vec<String> = l.doc.page.boxes().iter().map(|b| l.doc.page.blocks[b.own.start].text.text().to_string()).collect();
    assert_eq!(t, ["Trip", "budget", "new"]);
}

#[test]
fn wires_make_pages_and_cuts_take_them_apart() {
    let f = Folder::new("wires");
    f.write("Mara.boxy", &boxy("Mara", "Light keeper"));
    f.write("Otto.boxy", &boxy("Otto", "Fisherman"));
    f.write("fog.png", "picture");
    let before = f.all();
    let mut docs = Docs::default();
    let mut s = Space::open(&f.0).unwrap();
    s.change("Move", |c| {
        Space::place(c, "Mara.boxy", None, |t| t.at = Some([10.0, 20.0]));
        Space::place(c, "Otto.boxy", None, |t| t.at = Some([400.0, 20.0]));
        Space::place(c, "fog.png", None, |t| t.at = Some([800.0, 20.0]));
    });
    s.wire("Otto.boxy", "fog.png", LineType::Link).unwrap();
    // Two pages become one stak. The box lies where it lay, and the other wire holds on to it.
    let (a, b) = (place(&mut docs, &f, "Mara.boxy", 0), place(&mut docs, &f, "Otto.boxy", 0));
    s.join(&a, &b).unwrap();
    assert_eq!(f.all(), ["Mara.stak", "fog.png"]);
    let otto = {
        let l = a.page.borrow();
        let p = &l.doc.page;
        assert_eq!(p.boxes().len(), 2);
        assert_eq!(p.boxes()[1].level, 1);
        p.blocks[p.boxes()[1].own.start].line.id.clone().unwrap()
    };
    let t = s.thing("Mara.stak", Some(&otto)).unwrap();
    assert_eq!(t.at, Some([400.0, 20.0]));
    assert_eq!(s.thing("Mara.stak", None).unwrap().at, Some([10.0, 20.0]));
    assert_eq!(s.canvas().wires.good().next().unwrap().from, otto);
    // A picture under it makes a folder of it.
    let c = place(&mut docs, &f, "fog.png", 0);
    let a = place(&mut docs, &f, "Mara.stak", 0);
    s.join(&a, &c).unwrap();
    assert_eq!(f.all(), ["Mara/_.stak", "Mara/fog.png"]);
    assert_eq!(names(&s), ["Mara/_.stak"]);
    assert!(f.read("Mara/_.stak").contains("\"file\":\"fog.png\""), "{}", f.read("Mara/_.stak"));
    assert_eq!(s.thing("Mara/_.stak", Some(&otto)).unwrap().at, Some([400.0, 20.0]));
    // Cut again, it is a file as it was.
    let c = place(&mut docs, &f, "Mara", 2);
    assert_eq!(s.cut(&mut docs, &c).unwrap(), "fog.png");
    assert_eq!(f.read("fog.png"), "picture");
    assert_eq!(s.thing("fog.png", None).unwrap().at, Some([800.0, 20.0]));
    let c = Place { page: a.page.clone(), key: a.page.borrow().doc.page.boxes()[1].key };
    assert_eq!(s.cut(&mut docs, &c).unwrap(), "Otto.boxy");
    let now = f.all();
    assert!(now.contains(&"Otto.boxy".to_string()) && now.contains(&"fog.png".to_string()), "{now:?}");
    assert_eq!(s.thing("Otto.boxy", None).unwrap().at, Some([400.0, 20.0]));
    assert_eq!(s.canvas().wires.good().next().unwrap().from, "Otto.boxy");
    // All of it can be taken back, one after the other.
    for _ in 0..4 {
        s.go_back(false, &mut docs).unwrap();
    }
    assert_eq!(f.all(), before);
    assert_eq!(s.canvas().wires.good().next().unwrap().from, "Otto.boxy");
    assert!(f.read("Otto.boxy").contains("Fisherman"));
    // And forth again.
    s.go_back(true, &mut docs).unwrap();
    assert_eq!(f.all(), ["Mara.stak", "fog.png"]);
}

#[test]
fn a_branch_moves_whole() {
    let f = Folder::new("branch");
    f.write("Trip/_.stak", "{\"umodo\":\"stak/1\",\"title\":\"Trip\"}\n{\"text\":\"Start\"}\n{\"box\":\"Costs\",\"id\":\"c0st\",\"level\":1}\n{\"embed\":\"budget\",\"file\":\"budget.csv\"}\n{\"box\":\"Flights\",\"id\":\"fly1\",\"level\":2}\n{\"text\":[\"See \",{\"link\":\"Mara\",\"to\":\"../Mara.boxy\"}]}\n{\"box\":\"Food\",\"id\":\"f00d\",\"level\":1}\n{\"text\":\"Fish\"}\n");
    f.write("Trip/budget.csv", "a,b\n1,2\n");
    f.write("Mara.boxy", &boxy("Mara", "Light keeper"));
    let mut docs = Docs::default();
    let mut s = Space::open(&f.0).unwrap();
    let c = place(&mut docs, &f, "Trip", 1);
    s.quietly(|c| Space::place(c, "Trip/_.stak", Some("fly1"), |t| t.at = Some([5.0, 6.0])));
    let n = s.cut(&mut docs, &c).unwrap();
    assert_eq!(n, "Costs/_.stak");
    assert_eq!(f.all(), ["Costs/_.stak", "Costs/budget.csv", "Mara.boxy", "Trip.stak"]);
    // Its links still point to the same thing.
    let t = f.read("Costs/_.stak");
    assert!(t.contains("\"to\":\"../Mara.boxy\""), "{t}");
    assert_eq!(s.canvas().things.good().find(|t| t.r#box.as_deref() == Some("Costs/_.stak") && t.id.is_some()).unwrap().at, Some([5.0, 6.0]));
    // Under a page that is a single file: from there, the way is another one.
    let (a, b) = (place(&mut docs, &f, "Mara.boxy", 0), place(&mut docs, &f, "Trip.stak", 1));
    s.join(&a, &b).unwrap();
    assert_eq!(f.all(), ["Costs/_.stak", "Costs/budget.csv", "Mara.stak", "Trip.boxy"]);
    s.go_back(false, &mut docs).unwrap();
    s.go_back(false, &mut docs).unwrap();
    assert_eq!(f.all(), ["Mara.boxy", "Trip/_.stak", "Trip/budget.csv"]);
}

#[test]
fn deleted_boxes_come_back() {
    let f = Folder::new("delete");
    f.write("Trip/_.stak", "{\"umodo\":\"stak/1\",\"title\":\"Trip\"}\n{\"box\":\"Costs\",\"id\":\"c0st\",\"level\":1}\n{\"embed\":\"budget\",\"file\":\"budget.csv\"}\n{\"box\":\"Food\",\"id\":\"f00d\",\"level\":1}\n{\"text\":\"Fish\"}\n");
    f.write("Trip/budget.csv", "a,b\n1,2\n");
    f.write("Mara.boxy", &boxy("Mara", "Light keeper"));
    let was = f.all();
    let mut docs = Docs::default();
    let mut s = Space::open(&f.0).unwrap();
    s.quietly(|c| Space::place(c, "Mara.boxy", None, |t| t.at = Some([1.0, 2.0])));
    s.wire("Mara.boxy", "c0st", LineType::Relation).unwrap();
    assert!(s.wire("c0st", "Mara.boxy", LineType::Relation).is_err());
    let l = [place(&mut docs, &f, "Trip", 1), place(&mut docs, &f, "Mara.boxy", 0)];
    s.delete(&l, &trash).unwrap();
    assert_eq!(f.all(), ["Trip.stak"]);
    assert_eq!(s.canvas().wires.good().count(), 0);
    assert!(s.thing("Mara.boxy", None).is_none());
    s.go_back(false, &mut docs).unwrap();
    assert_eq!(f.all(), was);
    assert_eq!(f.read("Trip/budget.csv"), "a,b\n1,2\n");
    assert!(s.thing("Mara.boxy", None).is_some());
    assert_eq!(s.canvas().wires.good().count(), 1);
    // The page that was changed is the old one again, for those who show it.
    assert_eq!(l[0].page.borrow().doc.page.boxes().len(), 3);
}

#[test]
fn what_is_renamed_keeps_its_place() {
    let f = Folder::new("rename");
    f.write("Mara.boxy", &boxy("Mara", "Light keeper"));
    f.write("a/one.md", "# One");
    let mut s = Space::open(&f.0).unwrap();
    s.change("Move", |c| Space::place(c, "a/one.md", None, |t| t.at = Some([7.0, 8.0])));
    assert!(s.save(true).unwrap());
    std::fs::rename(f.0.join("a/one.md"), f.0.join("a/two.md")).unwrap();
    assert!(s.look(true));
    assert_eq!(s.thing("a/two.md", None).unwrap().at, Some([7.0, 8.0]));
    s.save(true).unwrap();
    let again = Space::open(&f.0).unwrap();
    assert_eq!(again.thing("a/two.md", None).unwrap().at, Some([7.0, 8.0]));
    // A page of its own gets a box under itself without any files moving.
    let mut docs = Docs::default();
    let p = place(&mut docs, &f, "Mara.boxy", 0);
    p.page.borrow_mut().doc.page.does(Spot::new(p.key, 0).into(), Do::NewBox(Box::new(Block::new(Kind::Box, "Lamp"))));
    p.page.borrow_mut().doc.save().unwrap();
    assert_eq!(f.all(), ["Mara.stak", "a/two.md"]);
}

#[test]
fn a_screen_goes_with_what_was_drawn_over_it() {
    let f = Folder::new("screen");
    f.write("Mara.boxy", &boxy("Mara", "Light keeper"));
    f.write("Plan.draw", "{\"umodo\":\"draw/1\",\"space\":{\"on\":\"screen\"},\"objects\":[]}\n");
    let mut s = Space::open(&f.0).unwrap();
    let th = Thing { screen: Some("Plan.draw".into()), id: Some("s9k4".into()), at: Some([0.0, 0.0]), size: Some([1920.0, 1080.0]), placed: true, ..Default::default() };
    s.change("Screen", |c| c.things.0.push(umodo_formats::types::common::Thing::Good(th)));
    s.wire("Mara.boxy", "s9k4", LineType::Relation).unwrap();
    s.save(true).unwrap();
    let on = |s: &Space| s.canvas().things.good().filter_map(|t| t.screen.clone()).collect::<Vec<_>>();
    std::fs::rename(f.0.join("Plan.draw"), f.0.join("Map.draw")).unwrap();
    assert!(s.look(true));
    assert_eq!(on(&s), ["Map.draw"]);
    s.save(true).unwrap();
    assert_eq!(on(&Space::open(&f.0).unwrap()), ["Map.draw"]);
    // Deleted with its file, the wires to it go too. All of it comes back.
    let mut docs = Docs::default();
    let page = docs.get(&f.0.join("Map.draw")).unwrap();
    let key = page.borrow().doc.page.blocks[0].key;
    s.delete(&[Place { page, key }], &trash).unwrap();
    assert!(on(&s).is_empty() && s.canvas().wires.good().count() == 0);
    assert_eq!(f.all(), ["Mara.boxy"]);
    s.go_back(false, &mut docs).unwrap();
    assert!(on(&s) == ["Map.draw"] && s.canvas().wires.good().count() == 1);
    assert_eq!(f.all(), ["Map.draw", "Mara.boxy"]);
}

/// Another device, or a program that writes files, puts a box on a canvas that is open here.
#[test]
fn what_others_write_stays() {
    let f = Folder::new("others");
    let ican = "_space/idex/_.ican";
    let at = |n: &str, x: i32| format!("{{\"id\":\"{n}\",\"box\":\"{n}\",\"at\":[{x},0],\"size\":[200,100]}}");
    let canvas = |l: &[String]| format!("{{\"umodo\":\"ican/1\",\"things\":[{}]}}", l.join(","));
    f.write(ican, &canvas(&[at("one", 0)]));
    let mut s = Space::open(&f.0).unwrap();
    let boxes = |s: &Space| s.canvas().things.good().map(|t| (t.r#box.clone().unwrap(), t.at.unwrap()[0])).collect::<Vec<_>>();
    assert_eq!(boxes(&s), [("one".to_string(), 0.0)]);

    std::thread::sleep(std::time::Duration::from_millis(30));
    f.write(ican, &canvas(&[at("one", 0), at("two", 300)]));
    let was = s.version;
    s.reread();
    assert_eq!(boxes(&s), [("one".to_string(), 0.0), ("two".to_string(), 300.0)]);
    assert!(s.version > was && !s.is_changed());
    // What is done here then is added to it.
    s.change("Move", |c| c.things.good_mut().next().unwrap().at = Some([50.0, 0.0]));
    assert!(s.save(true).unwrap());
    assert!(f.read(ican).contains("\"two\""), "{}", f.read(ican));

    // Both change it at once.
    s.change("Move", |c| c.things.good_mut().next().unwrap().at = Some([70.0, 0.0]));
    std::thread::sleep(std::time::Duration::from_millis(30));
    f.write(ican, &canvas(&[at("one", 50), at("two", 300), at("three", 600)]));
    s.reread();
    assert_eq!(boxes(&s).len(), 2, "what isn't written down yet comes first");
    assert!(s.save(true).unwrap());
    let all = Space::open(&f.0).unwrap();
    assert_eq!(boxes(&all), [("one".to_string(), 70.0), ("two".to_string(), 300.0), ("three".to_string(), 600.0)]);

    // Somebody has only written a part of it so far.
    std::thread::sleep(std::time::Duration::from_millis(30));
    let whole = canvas(&[at("one", 10)]);
    f.write(ican, &whole[..whole.len() - 30]);
    s.reread();
    assert_ne!(boxes(&s)[0].1, 10.0);
    f.write(ican, &whole);
    s.reread();
    assert_eq!(boxes(&s), [("one".to_string(), 10.0)]);
}
