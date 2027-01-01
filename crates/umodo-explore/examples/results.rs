//! Pictures of all views: `cargo run -p umodo-explore --example results -- <folder>`

use egui::Ui;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use umodo_explore::*;
use umodo_formats::types::info::ViewKind;
use umodo_host::{App, Area, Cx, Hello, Manifest, NoServices, Run, View};
use umodo_shell::NoDesk;
use umodo_shell::quiet::Quiet;

struct Books {
    list: Shared,
    ex: Explores,
}

const STATES: &[(&str, &str, &str, f32)] = &[("want", "Want to read", "bookmark", 210.0), ("now", "Reading", "book-open", 35.0), ("done", "Read", "check", 140.0), ("left", "Gave up", "x", 0.0)];

fn books() -> Shared {
    let mut l = Listed::new(
        vec![Kind::new("book", "Books", "book", ""), Kind::new("essay", "Essays", "file-text", "")],
        vec![
            InfoKind::text("author", "Author", "user").edit().filter(),
            InfoKind::choice("state", "State", "circle-dot", STATES).edit(),
            InfoKind::stars(),
            InfoKind::tags(),
            InfoKind::new("begun", "Begun", "calendar", Shown::Time).edit(),
            InfoKind::new("ended", "Finished", "calendar-check", Shown::Time).edit(),
            InfoKind::new("pages", "Pages", "hash", Shown::Number(String::new())).edit(),
            InfoKind::new("part", "Progress", "gauge", Shown::Progress),
            InfoKind::text("about", "About", "text").unseen(),
        ],
        &[Tree::Folders, Tree::Tags],
    );
    let names = ["The Long River", "Seven Lamps", "A Map of Salt", "Winter Orchard", "Glass Harbor", "The Quiet Engine", "Paper Mountains", "Night Ferry", "The Beekeeper", "Copper Sky", "Small Gods of Rain", "The Last Cartographer"];
    let authors = ["Ada Lindqvist", "Tomas Reyes", "Mei Okafor", "Jonas Hale"];
    let tags = ["novel", "history", "nature", "travel/sea", "travel/land"];
    l.set((0..60usize).map(|i| {
        let k = (i * 7919 + 13) % 101;
        let day = 1 + (i * 5) % 28;
        let month = 1 + (i * 3) % 11;
        let state = STATES[k % 4].0;
        Item::new(if k % 5 == 0 { "essay" } else { "book" }, format!("b{i}"), if i < 12 { names[i].to_string() } else { format!("{} {}", names[i % 12], i / 12 + 1) }, if k % 5 == 0 { "file-text" } else { "book" })
            .at(["Shelf/Fiction", "Shelf/Facts", "Loans", "Shelf/Fiction/Old"][i % 4])
            .hue((k * 7 % 360) as f32)
            .info("author", authors[k % 4])
            .info("state", state)
            .info("rating", if state == "done" { json!(1 + k % 5) } else { Value::Null })
            .info("tags", json!([tags[k % 5], tags[(k / 5) % 5]].iter().collect::<std::collections::BTreeSet<_>>()))
            .info("begun", format!("2026-{month:02}-{day:02}T{:02}:00", 8 + k % 12))
            .info("ended", if state == "done" { json!(format!("2026-{month:02}-{:02}T20:00", (day + 9).min(28))) } else { Value::Null })
            .info("pages", json!(80 + k * 6))
            .info("part", if state == "now" { json!(k as f64 / 101.0) } else { Value::Null })
            .info("about", if k % 3 == 0 { "A story about people who leave, and about those who stay behind to look after the lights." } else { "" })
    }).collect());
    Rc::new(RefCell::new(l))
}

impl App for Books {
    fn manifest(&self) -> Manifest {
        Manifest {
            areas: vec![area("explore", "Books", "library", "All books", &[Tree::Folders, Tree::Tags], &[]).up()],
            sections: sections(),
            commands: commands(&["explore"]),
            contexts: contexts(),
            ..Manifest::new("books", "Books", "library", 35.0, "Books and essays")
        }
    }
    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.ex.open(a, kind, state);
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.ex.view(ui, cx, v);
        for (_, d) in self.ex.did(cx) {
            if let Did::Set(ids, info, v) = d {
                let mut l: Vec<Item> = self.list.borrow().items().to_vec();
                for i in l.iter_mut().filter(|i| ids.contains(&i.id)) {
                    if info == "title" { i.title = v.as_str().unwrap_or("").into() } else { i.infos.insert(info.clone(), v.clone()); }
                }
                self.list.borrow_mut().set(l);
            }
        }
    }
    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        self.ex.run(cx, r)
    }
}

fn app() -> Box<dyn App> {
    let list = books();
    let l = list.clone();
    let mut ex = Explores::new(&["explore"], move |_, shelf, pics| {
        let mut e = Explorer::new(Box::new(l.clone()), shelf, pics);
        e.new = Some(("New book".into(), "Adds a book".into()));
        e.actions = vec![Action::new("lend", "hand-helping", "Lend…", "")];
        e
    });
    ex.shelve(None, vec![
        Saved::new("Table", "table-2", ViewKind::Table, "", "").about("All books").sort("title"),
        Saved::new("By state", "square-kanban", ViewKind::Board, "", "author;rating;tags").group("state"),
        Saved::new("Authors", "user", ViewKind::Table, "", "state;rating;pages").group("author").sort("rating desc"),
        Saved::new("Covers", "layout-grid", ViewKind::Icons, "", ""),
        Saved::new("Cards", "gallery-thumbnails", ViewKind::Cards, "", "author;state;rating"),
        Saved::new("Bricks", "layout-dashboard", ViewKind::Bricks, "", "author;tags"),
        Saved::new("When", "chart-gantt", ViewKind::Lanes, "", "").group("author").axes("begun", "ended"),
        Saved::new("Per month", "chart-column", ViewKind::Bars, "", "").axes("begun", "count").color("state"),
        Saved::new("Days", "grid-3x3", ViewKind::HeatMap, "", "").axes("begun", "pages"),
        Saved::new("Shares", "chart-pie", ViewKind::Pie, "", "").group("author;state"),
        Saved::new("Map", "layout-panel-left", ViewKind::Treemap, "", "").group("author").axes("", "pages"),
        Saved::new("Tree", "list-tree", ViewKind::Tree, "", "author;rating"),
        Saved::new("Tiles", "grid-2x2", ViewKind::Tiles, "", "author;rating"),
        Saved::new("Bubbles", "chart-scatter", ViewKind::Bubbles, "", "").axes("pages", "rating").color("author"),
    ]);
    Box::new(Books { list, ex })
}

fn main() {
    let to = std::env::args().nth(1).expect("a folder for the pictures");
    let which: Vec<String> = std::env::args().skip(2).collect();
    std::fs::create_dir_all(&to).unwrap();
    let mut q = Quiet::new(1400.0, 640.0, Hello { now: Some("2026-11-18T14:30".into()), ..Default::default() }, Arc::new(NoDesk));
    q.shell.add(Arc::new(NoServices), app);
    q.shell.open_window("books");
    q.settle();
    let mut n = 0;
    for name in ["Table", "By state", "Authors", "Covers", "Cards", "Bricks", "When", "Per month", "Days", "Shares", "Map", "Tree", "Tiles", "Bubbles"] {
        n += 1;
        if !which.is_empty() && !which.iter().any(|w| w == name) {
            continue;
        }
        q.click(name);
        if name == "Tree" {
            q.click("Shelf");
        }
        if name == "Table" {
            q.click("Glass Harbor");
        }
        q.settle();
        q.save(&format!("{to}/{n:02} {name}.png"));
    }
}
