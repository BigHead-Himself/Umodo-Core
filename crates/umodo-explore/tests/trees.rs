//! Results as a tree, in a window that isn't on a screen: it takes what the one search has found, however many folders there are.

use egui::Ui;
use serde_json::{Value, json};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_explore::*;
use umodo_formats::time::Now;
use umodo_formats::types::info::ViewKind;
use umodo_host::{App, Area, Cx, Hello, How, Manifest, NoServices, View};
use umodo_shell::NoDesk;
use umodo_shell::quiet::Quiet;

const PARTS: usize = 300;
const FOLDERS: usize = 100_000;

/// What was asked of the disk so far: searches, the folders in a folder, and the files right in one.
static FINDS: AtomicUsize = AtomicUsize::new(0);
static BELOW: AtomicUsize = AtomicUsize::new(0);
static RIGHT: AtomicUsize = AtomicUsize::new(0);
/// So many milliseconds the disk takes for the folders in one.
static SLOW: AtomicUsize = AtomicUsize::new(0);
/// How often something has changed.
static MARK: AtomicUsize = AtomicUsize::new(0);
/// The folders that somebody looks at.
static FOLLOWS: Mutex<Vec<String>> = Mutex::new(vec![]);

/// So many of each since the last time.
fn asked() -> (usize, usize, usize) {
    (FINDS.swap(0, Relaxed), BELOW.swap(0, Relaxed), RIGHT.swap(0, Relaxed))
}

/// A disk with 100,000 folders in 300. In each of them are two files, and 2,500 in the very first.
struct Disk;

struct Hits(Vec<Item>);

impl Found for Hits {
    fn total(&self) -> usize {
        self.0.len()
    }
    fn rows(&self, r: Range<usize>) -> Vec<Item> {
        self.0[r.start.min(self.0.len())..r.end.min(self.0.len())].to_vec()
    }
    fn groups(&self) -> Arc<Vec<Group>> {
        Default::default()
    }
}

fn file(at: &str, name: &str) -> Item {
    Item::new("file", format!("{at}/{name}"), name, "file").at(at)
}

fn folder(n: usize) -> Item {
    let mut i = Item::new("folder", format!("D:/part {}/folder {n}", n % PARTS), format!("folder {n}"), "folder").at(format!("D:/part {}", n % PARTS));
    i.folder = true;
    i
}

impl Source for Disk {
    fn kinds(&self) -> Vec<Kind> {
        vec![Kind::new("folder", "Folders", "folder", ""), Kind::new("file", "Files", "file", "")]
    }
    fn infos(&self, _: &str) -> Vec<InfoKind> {
        vec![]
    }
    fn mark(&self) -> u64 {
        MARK.load(Relaxed) as u64
    }
    fn find(&mut self, ask: &Ask, _: &Now) -> Arc<dyn Found> {
        FINDS.fetch_add(1, Relaxed);
        Arc::new(Hits(match ask.find.as_str() {
            "needle" => vec![file("D:/part 7/folder 7", "needle.txt"), file("D:/part 7/folder 307", "a needle.txt"), file("D:/part 9/folder 9/deep/deeper", "needle.png"), folder(77)],
            "many" => (0..5000).map(|n| file(&format!("D:/part {}/folder {}", n % 50, n % 50), &format!("many {n}.txt"))).collect(),
            "" => vec![file("D:/part 0", "x.txt")],
            _ => vec![],
        }))
    }
    fn trees(&self) -> Vec<Tree> {
        vec![Tree::Folders]
    }
    fn below(&mut self, _: Tree, path: &str) -> Vec<Fold> {
        BELOW.fetch_add(1, Relaxed);
        std::thread::sleep(Duration::from_millis(SLOW.load(Relaxed) as u64));
        let fold = |path: String| Fold { title: path.rsplit('/').next().unwrap().into(), icon: "folder".into(), deeper: path.matches('/').count() < 2, path, ..Default::default() };
        match path.split_once("/part ") {
            None if path.is_empty() => vec![Fold { count: Some(FOLDERS * 3), icon: "hard-drive".into(), ..fold("D:".into()) }],
            None => (0..PARTS).map(|n| fold(format!("D:/part {n}"))).collect(),
            Some((_, n)) if !n.contains('/') => (0..FOLDERS).skip(n.parse().unwrap()).step_by(PARTS).map(|k| fold(format!("{path}/folder {k}"))).collect(),
            _ => vec![],
        }
    }
    fn right_in(&mut self, ask: &Ask, most: usize, _: &Now) -> (Vec<Item>, usize) {
        RIGHT.fetch_add(1, Relaxed);
        let n = match ask.at.matches('/').count() { 2 if ask.at.ends_with(" 0") => 2500, 2 => 2 + MARK.load(Relaxed), _ => 0 };
        ((0..n.min(most)).map(|k| file(&ask.at, &format!("text {k}.txt"))).collect(), n.saturating_sub(most))
    }
    fn follow(&mut self, _: Tree, places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        *FOLLOWS.lock().unwrap() = places.to_vec();
        Some(Box::new(|| true))
    }
    fn values(&mut self, _: &Ask, _: &str) -> Vec<(Value, usize)> {
        vec![]
    }
    fn get(&self, id: &str) -> Option<Item> {
        id.rsplit_once('/').map(|(at, name)| file(at, name))
    }
}

struct Files(Explores);

impl App for Files {
    fn manifest(&self) -> Manifest {
        Manifest { areas: vec![area("files", "Files", "files", "", &[Tree::Folders], &[]).up()], sections: sections(), commands: commands(&["files"]), contexts: contexts(), ..Manifest::new("files", "Files", "files", 120.0, "") }
    }
    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.0.open(a, kind, state);
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.0.view(ui, cx, v);
        self.0.did(cx);
    }
    fn run(&mut self, cx: &mut Cx, r: &umodo_host::Run) -> bool {
        self.0.run(cx, r)
    }
}

fn app() -> Box<dyn App> {
    let mut ex = Explores::new(&["files"], |_, shelf, pics| Explorer::new(Box::new(Disk), shelf, pics));
    ex.shelve(None, vec![Saved::new("As a tree", "list-tree", ViewKind::Tree, "", "")]);
    Box::new(Files(ex))
}

fn window() -> Quiet {
    let mut q = Quiet::new(1400.0, 1000.0, Hello { now: Some("2027-01-01T14:30".into()), ..Default::default() }, Arc::new(NoDesk));
    q.shell.add(Arc::new(NoServices), app);
    q.shell.open_window("files");
    q.settle();
    q
}

/// The titles in the tree, from the top to the bottom, each as far in as it stands.
fn rows(q: &Quiet) -> Vec<String> {
    let is_title = |s: &str| ["part ", "folder ", "text ", "deep", "many ", "needle.", "a needle."].iter().any(|a| s.starts_with(a)) || s == "D:" || s.ends_with(" more");
    let mut l: Vec<(f32, f32, String)> = q.stage.texts.iter().filter(|t| is_title(&t.0) && t.1.min.x > 250.0).map(|t| (t.1.min.y, t.1.min.x, t.0.clone())).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let left = l.iter().map(|t| t.1).fold(f32::MAX, f32::min);
    l.into_iter().map(|(_, x, s)| format!("{}{s}", "  ".repeat(((x - left) / metalcore::outline::STEP).round() as usize))).collect()
}

/// Opens or closes a folder of the tree: others with this name can stand at the side and in the address.
fn turn(q: &mut Quiet, title: &str) {
    let p = q.stage.texts.iter().filter(|t| t.0 == title && t.1.min.x > 250.0 && t.1.min.y > 100.0).map(|t| t.1.center()).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or_else(|| panic!("no {title} in {:?}", rows(q)));
    q.click_at(p.x, p.y);
    q.settle();
}

fn down_to(q: &mut Quiet, title: &str) {
    q.at(700.0, 500.0);
    for _ in 0..200 {
        if q.says(title) {
            q.settle();
            return;
        }
        q.wheel(-800.0);
    }
    panic!("no {title} in {:?}", rows(q));
}

fn seek(q: &mut Quiet, text: &str) {
    q.hot("Ctrl+F");
    q.settle();
    q.hot("Ctrl+A");
    if text.is_empty() { q.hot("Delete") } else { q.write(text) };
    q.settle();
}

#[test]
fn a_tree_of_many_folders() {
    let mut q = window();
    q.click("As a tree");
    q.settle();
    assert_eq!(rows(&q), ["D:"], "nothing is open at first, and no files stand beside disks");
    println!("{:?}", asked());

    // What was searched is there at once, below the folders that it is in, and nobody goes through the others.
    let start = Instant::now();
    seek(&mut q, "needle");
    let took = start.elapsed();
    assert_eq!(rows(&q), [
        "D:",
        "  part 7",
        "    folder 7",
        "      needle.txt",
        "    folder 307",
        "      a needle.txt",
        "  part 9",
        "    folder 9",
        "      deep",
        "        deeper",
        "          needle.png",
        "  part 77",
        "    folder 77",
    ]);
    let (finds, below, right) = asked();
    println!("{took:?}, {finds} searches, {below} {right}");
    assert!(finds == 1 && below <= 2 && right == 0 && took < Duration::from_secs(3), "{finds} {below} {right} {took:?}");
    // Nothing more is asked as long as nothing changes.
    (0..30).for_each(|_| _ = q.frame());
    assert_eq!(asked(), (0, 0, 0));

    // Folders can be closed meanwhile, until something else is asked for.
    turn(&mut q, "part 7");
    assert_eq!(rows(&q)[..3], ["D:", "  part 7", "  part 9"]);
    turn(&mut q, "part 7");
    assert_eq!(rows(&q).len(), 13);
    turn(&mut q, "D:");
    assert_eq!(rows(&q), ["D:"]);
    assert_eq!(asked().0, 0, "it is still the same search");
    seek(&mut q, "nothing like that");
    assert!(rows(&q).is_empty() && q.says("Nothing fits"));
    seek(&mut q, "needle");
    assert_eq!(rows(&q).len(), 13);

    // Many hits: as many as somebody can look at, and the others on demand.
    seek(&mut q, "many");
    down_to(&mut q, "2000 more");
    assert_eq!(rows(&q).last().unwrap(), "2000 more");
    asked();
    turn(&mut q, "2000 more");
    assert!(!q.says("2000 more") && asked().0 == 0);
    q.wheel(1e7);

    // Without a search, folders are opened one by one, and only what is open is read.
    seek(&mut q, "");
    assert_eq!(rows(&q), ["D:"]);
    asked();
    for f in ["D:", "part 0", "folder 0"] {
        turn(&mut q, f);
    }
    let l = rows(&q);
    assert_eq!(l[..5], ["D:", "  part 0", "    folder 0", "      text 0.txt", "      text 1.txt"], "{l:?}");
    let (finds, below, right) = asked();
    assert!(finds == 0 && below < 30 && right < 30, "{finds} {below} {right}");
    assert_eq!(*FOLLOWS.lock().unwrap(), ["", "D:", "D:/part 0", "D:/part 0/folder 0"]);
    // A folder with very much in it.
    down_to(&mut q, "1500 more");
    turn(&mut q, "1500 more");
    assert!(!q.says("1500 more") && q.says("text 1001.txt"));
    q.wheel(1e7);
    turn(&mut q, "folder 0");
    turn(&mut q, "folder 300");
    assert_eq!(rows(&q)[3..6], ["    folder 300", "      text 0.txt", "      text 1.txt"]);

    // Something comes into a folder that is open. After a quiet moment, it is there at once.
    std::thread::sleep(Duration::from_millis(900));
    asked();
    MARK.fetch_add(1, Relaxed);
    q.at(720.0, 520.0);
    q.settle();
    assert!(q.says("text 2.txt"), "{:?}", rows(&q));
    let (finds, below, right) = asked();
    assert!(finds == 1 && below < 12 && right < 12, "{finds} {below} {right}");

    // With all levels open, it ends after so many folders, and goes on if somebody wants more. They are read a second time once
    // changes in them are heard of.
    q.shell.open("files", "files", How::Window, None, json!({ "seek": { "umodo": "seek/1", "view": { "as": "tree", "options": { "open": 10 } } } }));
    let first = q.win;
    q.win = q.shell.windows.last().unwrap().id;
    asked();
    q.settle();
    let (finds, below, right) = asked();
    println!("all levels: {finds} {below} {right}");
    assert!(rows(&q).len() > 20 && (4000..=8100).contains(&below) && right <= 8100, "{below} {right}");

    // A slow disk would take half a minute for that. Nobody waits for it once the window is closed.
    SLOW.store(8, Relaxed);
    q.shell.apps.patient = false;
    MARK.fetch_add(1, Relaxed);
    std::thread::sleep(Duration::from_secs(1));
    asked();
    q.at(720.0, 540.0);
    // It takes a moment to begin, which is longer while other tests keep the computer busy.
    for _ in 0..2000 {
        q.frame();
        std::thread::sleep(Duration::from_millis(5));
        if BELOW.load(Relaxed) > 20 {
            break;
        }
    }
    assert!(q.shell.busy() && asked().1 > 20);
    let start = Instant::now();
    q.shell.close_window(q.win);
    q.shell.tell();
    q.win = first;
    while q.shell.busy() {
        q.frame();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed() < Duration::from_secs(8), "it still works for the window that was closed");
    }
    assert!(asked().1 < 60, "it has gone on with the folders");
}
