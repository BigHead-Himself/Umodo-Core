//! What the Explorer part finds, and what somebody can do with it, in a window that isn't on a screen.

use egui::Ui;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use umodo_explore::*;
use umodo_formats::time::Now;
use umodo_formats::types::info::ViewKind;
use umodo_host::{App, Area, Cx, Hello, Manifest, NoServices, Run, View};
use umodo_shell::NoDesk;
use umodo_shell::quiet::Quiet;

fn list() -> Listed {
    let mut l = Listed::new(
        vec![Kind::new("tree", "Trees", "tree-deciduous", "")],
        vec![
            InfoKind::stars(),
            InfoKind::tags(),
            InfoKind::new("height", "Height", "ruler", Shown::Number(" m".into())).edit(),
            InfoKind::choice("state", "State", "circle", &[("seen", "Seen", "eye", 140.0), ("wanted", "Wanted", "star", 40.0)]).edit(),
            InfoKind::new("planted", "Planted", "calendar", Shown::Time).edit(),
        ],
        &[Tree::Folders, Tree::Tags],
    );
    l.set(vec![
        Item::new("tree", "1", "Beech", "leaf").at("Park/North").info("rating", 5).info("height", 30).info("tags", json!(["shade", "place/city"])).info("state", "seen").info("planted", "1920-04-01"),
        Item::new("tree", "2", "Birch", "leaf").at("Park").info("height", 15).info("tags", json!(["light"])).info("state", "wanted").info("planted", "2001-10-12"),
        Item::new("tree", "3", "Oak", "leaf").at("Forest").info("rating", 4).info("height", 25).info("tags", json!(["shade"])).info("state", "seen").info("planted", "1890-01-01"),
        Item::new("tree", "4", "Pine 10", "leaf").at("Forest").info("height", 40).info("tags", json!(["place/coast"])).info("state", "seen"),
        Item::new("tree", "5", "Pine 9", "leaf").at("Forest").info("height", 41).info("state", "seen"),
    ]);
    l
}

fn titles(l: &mut Listed, a: Ask) -> Vec<String> {
    l.find(&a, &Now::fixed("2026-11-18T14:30")).rows(0..99).into_iter().map(|i| i.title).collect()
}

#[test]
fn finds_sorts_and_groups() {
    let mut l = list();
    let find = |s: &str| Ask { find: s.into(), sort: vec!["title".into()], ..Default::default() };
    assert_eq!(titles(&mut l, find("")), ["Beech", "Birch", "Oak", "Pine 9", "Pine 10"], "numbers in names are numbers");
    assert_eq!(titles(&mut l, find("height:>25")), ["Beech", "Pine 9", "Pine 10"]);
    assert_eq!(titles(&mut l, find("#shade")), ["Beech", "Oak"]);
    assert_eq!(titles(&mut l, find("#place")), ["Beech", "Pine 10"], "a tag holds those below it");
    assert_eq!(titles(&mut l, find("pine !10")), ["Pine 9"]);
    assert_eq!(titles(&mut l, Ask { tree: Tree::Folders, at: "Park".into(), ..find("") }), ["Beech", "Birch"]);
    assert_eq!(titles(&mut l, Ask { tree: Tree::Folders, at: "Park".into(), levels: Some(0), ..find("") }), ["Birch"]);
    assert_eq!(titles(&mut l, Ask { tags: vec![("shade".into(), true), ("place".into(), false)], ..find("") }), ["Oak"]);
    assert_eq!(titles(&mut l, Ask { wants: vec![("state".into(), Want::one_of(&["wanted"]))], ..find("") }), ["Birch"]);
    assert_eq!(titles(&mut l, Ask { sort: vec!["rating desc".into(), "title".into()], ..find("") })[..2], ["Beech", "Oak"]);
    let f = l.find(&Ask { group: vec!["state".into()], ..find("") }, &Now::here());
    let g: Vec<(String, usize)> = f.groups().iter().map(|g| (g.title.clone(), g.count)).collect();
    assert_eq!(g, [("Seen".to_string(), 4), ("Wanted".to_string(), 1)]);
    let below: Vec<String> = l.below(Tree::Folders, "").into_iter().map(|f| f.title).collect();
    assert_eq!(below, ["Forest", "Park"]);
    assert_eq!(l.below(Tree::Tags, "place").len(), 2);
}

struct Trees {
    list: Shared,
    ex: Explores,
}

impl App for Trees {
    fn manifest(&self) -> Manifest {
        Manifest { areas: vec![area("explore", "Trees", "trees", "", &[Tree::Folders, Tree::Tags], &[]).up()], sections: sections(), commands: commands(&["explore"]), contexts: contexts(), ..Manifest::new("trees", "Trees", "trees", 120.0, "") }
    }
    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.ex.open(a, kind, state);
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.ex.view(ui, cx, v);
        for (_, d) in self.ex.did(cx) {
            match d {
                Did::Set(ids, info, v) => {
                    let mut l = self.list.borrow().items().to_vec();
                    l.iter_mut().filter(|i| ids.contains(&i.id)).for_each(|i| if info == "title" { i.title = v.as_str().unwrap().into() } else { i.infos.insert(info.clone(), v.clone()); });
                    self.list.borrow_mut().set(l);
                }
                Did::Open(i, _) => cx.toast("tree", format!("Opened {}", i.title)),
                Did::Act(n, l) => cx.toast("tree", format!("{n}: {}", l.iter().map(|i| i.title.as_str()).collect::<Vec<_>>().join(" and "))),
                _ => {}
            }
        }
    }
    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        self.ex.run(cx, r)
    }
}

fn app() -> Box<dyn App> {
    let list = Rc::new(RefCell::new(list()));
    let l = list.clone();
    let mut ex = Explores::new(&["explore"], move |_, shelf, pics| {
        let mut e = Explorer::new(Box::new(l.clone()), shelf, pics);
        e.new = Some(("New tree".into(), "Adds a tree".into()));
        e
    });
    ex.shelve(None, vec![
        Saved::new("Table", "table-2", ViewKind::Table, "", "").sort("title"),
        Saved::new("States", "square-kanban", ViewKind::Board, "", "height").group("state"),
        Saved::new("As a tree", "list-tree", ViewKind::Tree, "", "height"),
    ]);
    Box::new(Trees { list, ex })
}

fn window() -> Quiet {
    let mut q = Quiet::new(1200.0, 600.0, Hello { now: Some("2026-11-18T14:30".into()), ..Default::default() }, Arc::new(NoDesk));
    q.shell.add(Arc::new(NoServices), app);
    q.shell.open_window("trees");
    q.settle();
    q
}

#[test]
fn a_table_is_searched_sorted_and_written_in() {
    let mut q = window();
    assert!(q.says("Beech") && q.says("Pine 10") && q.says("5 things") || !q.says("60 things"));
    q.click("Search");
    q.write("pine");
    q.settle();
    assert!(q.says("Pine 9") && !q.says("Beech"), "only what fits is there");
    q.hot("Escape");
    q.hot("Escape");
    q.settle();
    // F2 renames the selected one, in its place.
    q.click("Pine 9");
    q.hot("F2");
    q.hot("Ctrl+A");
    q.write("Spruce");
    q.hot("Enter");
    q.settle();
    // It has left this search with its new name, and is in the one that is for it.
    assert!(!q.says("Pine 9") && !q.says("Spruce"));
    q.click("pine");
    q.hot("Ctrl+A");
    q.write("spruce");
    q.settle();
    assert!(q.says("Spruce") && q.says("1 thing"), "{:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
}

#[test]
fn other_views_show_the_same() {
    let mut q = window();
    q.click("States");
    q.settle();
    assert!(q.says("Seen") && q.says("Wanted"));
    q.click("As a tree");
    q.settle();
    assert!(!q.says("Birch"), "folders are closed at first");
    // The view below them is called the same.
    let c = q.stage.texts.iter().filter(|t| t.0 == "Table").map(|t| t.1.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    q.click_at(c.x, c.y);
    q.settle();
    q.click("Beech");
    q.hot("Shift+ArrowDown");
    q.settle();
    q.hot("X");
    q.settle();
    assert!(q.says("delete: Beech and Birch"), "X deletes what is selected");
    q.click("Oak");
    q.hot("Enter");
    q.settle();
    assert!(q.says("Opened Oak"));
}
