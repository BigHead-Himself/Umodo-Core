//! Drawdoos in their files: there and back, their history, and several programs at once.

use draw_core::file::{self, Open, Saved};
use draw_core::form::{self, Looks, OnPicture};
use draw_core::model::*;
use draw_core::ops::{self, Op, record, stacks};
use fastrand::Rng;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use umodo_formats::schema::Grade;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("draw-core-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn none(_: &Object) -> Option<Looks> {
    None
}

fn round(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k + 0.0
}

/// An object as it is once it was in a file: numbers have fewer digits, and points no names and no times of their own.
fn norm(o: &Object) -> Object {
    let mut o = o.clone();
    let points = |ps: &mut Vec<Point>| {
        for (i, p) in ps.iter_mut().enumerate() {
            (p.id, p.created, p.modified) = (i as Id, 0, 0);
            (p.x, p.y, p.thickness, p.curvature) = (round(p.x, 2), round(p.y, 2), round(p.thickness, 2), round(p.curvature, 3));
            p.round = p.round.map(|x| round(x, 3));
            if let Some(h) = &mut p.handles {
                h.turn = h.turn.map(|t| round(t.to_degrees(), 2));
                h.len = h.len.map(|l| round(l, 3));
            }
        }
    };
    let color = |c: [f64; 4]| form::hsva(form::rgba(c));
    let mut b = o.born.take().map_or(Born { color: o.color, fill: o.fill, points: o.points.clone() }, |b| *b);
    points(&mut b.points);
    (b.color, b.fill) = (color(b.color), b.fill.map(color));
    o.born = Some(Box::new(b));
    points(&mut o.points);
    o.color = color(o.color);
    o.fill = o.fill.map(color);
    if let Some(p) = &mut o.picture {
        // (The file has degrees.)
        p.hsv = [round((p.hsv[0] - 0.5) * 360.0, 2), round(p.hsv[1], 3), round(p.hsv[2], 3)];
        p.opacity = round(p.opacity, 2);
        p.frame = p.frame.map(|f| f.map(|p| p.map(|x| round(x, 2))));
        p.tex = if p.tex.len() == o.points.len() { p.tex.iter().map(|p| p.map(|x| round(x, 2))).collect() } else { vec![] };
    }
    o
}

fn norms(l: &[Object]) -> Vec<Object> {
    l.iter().map(norm).collect()
}

/// An object with what it is called in the file, and what the one that it is in is called. Whoever opens the file again can
/// have other numbers for them.
type Called = (String, Option<String>, Object);

fn called(l: &[Object], open: &Open) -> Vec<Called> {
    let name = |id: Id| open.name(id).unwrap_or("?").to_string();
    l.iter().map(|o| (name(o.id), o.parent.map(name), Object { id: 0, parent: None, ..norm(o) })).collect()
}

/// The history doesn't say when an object of an earlier state was changed last.
fn timeless(l: &[Object], open: &Open) -> Vec<Called> {
    called(l, open).into_iter().map(|(n, p, o)| (n, p, Object { modified: 0, ..o })).collect()
}

/// The first difference, for messages.
fn assert_same<T: std::fmt::Debug + PartialEq>(a: &T, b: &T, what: std::fmt::Arguments) {
    if a != b {
        let (x, y) = (format!("{a:#?}"), format!("{b:#?}"));
        let n = x.lines().zip(y.lines()).take_while(|(a, b)| a == b).count();
        let part = |s: &str| s.lines().skip(n.saturating_sub(12)).take(20).collect::<Vec<_>>().join("\n");
        panic!("{what}: line {n}\n{}\n-------- and\n{}", part(&x), part(&y));
    }
}

fn number(rng: &mut Rng, from: f64, to: f64) -> f64 {
    let x = from + rng.f64() * (to - from);
    // Most are what people set, some are what came out of a calculation.
    if rng.u8(..4) == 0 { x } else { x.round() }
}

fn point(rng: &mut Rng, ids: &mut Ids, t: i64) -> Point {
    let mut p = Point::new(ids.point(), number(rng, -2000.0, 4000.0), number(rng, -900.0, 2000.0), 3.0, 1.0, t);
    if rng.u8(..5) == 0 {
        p.thickness = number(rng, 0.5, 40.0);
    }
    match rng.u8(..8) {
        0 => p.curvature = number(rng, -1.0, 1.0),
        1 => (p.curvature, p.round, p.even) = (0.0, [number(rng, 0.0, 50.0), number(rng, 0.0, 50.0)], rng.bool()),
        2 => p.handles = Some(Handles { turn: [rng.f64() - 0.5, rng.f64() - 0.5], len: [rng.f64() * 2.0, 1.0] }),
        3 => p.hidden = true,
        _ => {}
    }
    p
}

fn color(rng: &mut Rng) -> [f64; 4] {
    [number(rng, 0.0, 359.0), number(rng, 0.0, 100.0), number(rng, 0.0, 100.0), if rng.bool() { 100.0 } else { number(rng, 0.0, 100.0) }]
}

fn object(rng: &mut Rng, ids: &mut Ids, t: i64) -> Object {
    let kind = Kind::ALL[rng.usize(..Kind::ALL.len())];
    let mut o = Object::new(ids.object(), kind, t);
    o.closed = !matches!(kind, Kind::Line | Kind::Arrow | Kind::Free | Kind::Point);
    let n = if kind == Kind::Point { 1 } else { rng.usize(2..9) };
    o.points = (0..n).map(|_| point(rng, ids, t)).collect();
    if rng.bool() {
        o.color = color(rng);
    }
    if o.closed && rng.bool() {
        o.fill = Some(color(rng));
    }
    if kind == Kind::Picture {
        let mut p = Picture::new(format!("pictures/{}.png", rng.u8(..3)), 1200, 800);
        p.tex = o.points.iter().map(|_| [number(rng, 0.0, 1200.0), number(rng, 0.0, 800.0)]).collect();
        o.picture = Some(p);
    }
    if rng.bool() {
        o.born = Some(Box::new(Born { color: o.color, fill: o.fill, points: o.points.clone() }));
    }
    o
}

fn change(rng: &mut Rng, o: &mut Object, ids: &mut Ids, t: i64) {
    o.modified = t;
    let i = rng.usize(..o.points.len());
    match rng.u8(..17) {
        0 => o.points.iter_mut().for_each(|p| (p.x, p.y) = (p.x + 10.0, p.y - 3.5)),
        1 => o.points[i].x = number(rng, 0.0, 900.0),
        2 => o.points.insert(i, point(rng, ids, t)),
        3 if o.points.len() > 2 => drop(o.points.remove(i)),
        4 => o.color = color(rng),
        5 => o.fill = rng.bool().then(|| color(rng)),
        6 => (o.name, o.renamed) = (format!("the {}", rng.u8(..5)), true),
        7 => o.comments.push(format!("a \"comment\" {}\nof two lines", rng.u8(..))),
        8 => o.points_at = (0..rng.usize(..3)).map(|n| PointsAt { by: "end".into(), at: [n as f64, 2.5], window: Some("Notes".into()), ..Default::default() }).collect(),
        9 => o.sticky ^= true,
        10 => o.arrow ^= true,
        11 => o.closed ^= true,
        12 => o.points.reverse(),
        13 => o.points[i].hidden ^= true,
        _ => match &mut o.picture {
            Some(p) => match rng.u8(..7) {
                0 => p.lock_scale ^= true,
                1 => p.selectable ^= true,
                2 => p.hsv = [rng.f64(), 1.0, rng.f64() * 2.0],
                3 => p.opacity = number(rng, 0.0, 100.0),
                4 => (p.mode, p.frame) = (PicMode::Mirror, Some([[1.0, 2.0], [number(rng, 1.0, 900.0), 0.0], [0.0, 80.25]])),
                5 => p.source = Some("https://example.org/a b.png".into()),
                _ => p.parent_here ^= true,
            },
            None => match rng.bool() {
                true => o.parent_here ^= true,
                false => o.lock_aspect ^= true,
            },
        },
    }
    if let Some(p) = o.picture.as_mut().filter(|p| p.tex.len() != o.points.len()) {
        p.tex.clear();
    }
}

/// Something that a user might do.
fn edit(rng: &mut Rng, doc: &mut Doc, t: i64) -> &'static str {
    let n = doc.objects.len();
    let mut ids = doc.ids;
    let what = match rng.u8(..10) {
        _ if n == 0 => "drew",
        0..=2 => "drew",
        3 => "deleted",
        4 => "layer",
        5 => "parent",
        _ => "moved",
    };
    match what {
        "drew" => (0..rng.usize(1..3)).for_each(|_| doc.objects.push(object(rng, &mut ids, t))),
        "deleted" => drop(doc.objects.remove(rng.usize(..n))),
        "layer" => rng.shuffle(&mut doc.objects),
        "parent" => {
            let (a, b) = (rng.usize(..n), rng.usize(..n));
            // One into another one that is in none, so that it never goes round in a circle.
            let free = doc.objects[b].parent.is_none() && !doc.objects.iter().any(|o| o.parent == Some(doc.objects[a].id));
            doc.objects[a].parent = Some(doc.objects[b].id).filter(|_| a != b && free);
        }
        _ => (0..rng.usize(1..4)).for_each(|_| {
            let i = rng.usize(..n);
            change(rng, &mut doc.objects[i], &mut ids, t)
        }),
    }
    // A parent that is gone.
    let there: Vec<Id> = doc.objects.iter().map(|o| o.id).collect();
    doc.objects.iter_mut().for_each(|o| o.parent = o.parent.filter(|p| there.contains(p)));
    doc.ids = ids;
    what
}

/// Undo or redo, as Drawdoo does it.
fn again(doc: &mut Doc, all: &mut Vec<Op>, redo: bool, t: i64) {
    let (u, r) = stacks(all);
    let Some(i) = (if redo { r } else { u }).pop() else { return };
    let op = all[i].clone();
    let (changes, order) = if redo { (op.changes.clone(), op.order.clone()) } else { op.back() };
    let to: Vec<_> = changes.iter().map(|c| (c.id, c.after.clone())).collect();
    doc.apply(&to, order.as_ref().map(|o| &o[1][..]));
    (doc.last_seq, doc.modified) = (doc.last_seq + 1, t);
    let (action, note) = if redo { ("redo", format!("redid: {}", op.note)) } else { ("undo", format!("undid: {}", op.note)) };
    all.push(Op { seq: doc.last_seq, t, action: action.into(), note, changes, order, of: Some(op.seq), ..Op::default() });
}

/// Days of drawing, with undo, saving now and then, and closing and opening again.
#[test]
fn random_sessions() {
    let rounds: u64 = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(60);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() as u64 / 2).max(1);
    std::thread::scope(|s| {
        for n in 0..threads {
            s.spawn(move || (n * rounds / threads..(n + 1) * rounds / threads).for_each(session));
        }
    });
}

fn session(seed: u64) {
    let rng = &mut Rng::with_seed(seed);
    let d = folder(&format!("session-{seed}"));
    let path = file::path_of(&d, "drawdoo-00001");
    let space = Space { on: On::Screen, desktop: [-1920, 0, 2560, 1440], monitors: vec![Monitor { rect: [0, 0, 2560, 1440], work: [0, 0, 2560, 1392], scale: 1.5, primary: true }, Monitor { rect: [-1920, 0, 0, 1080], work: [-1920, 0, 0, 1080], scale: 1.0, primary: false }] };
    let mut t = 1_798_276_323_000;
    let (mut doc, mut open, mut all) = (Doc::new("drawdoo-00001".into(), t, space), Open::new(), Vec::<Op>::new());
    let mut then: Vec<(i64, Vec<Object>)> = vec![(t, vec![])];
    let mut was: Vec<(i64, Vec<Called>)> = vec![];
    let look = |o: &Object| Some(Looks { like: format!("a {}", o.kind.word()), area: [1.0, 2.0, 3.0, 4.0], ..Looks::default() });
    for n in 0..60 {
        t += rng.i64(1..5000);
        let before = doc.objects.clone();
        match rng.u8(..10) {
            0..=1 => again(&mut doc, &mut all, false, t),
            2 => again(&mut doc, &mut all, true, t),
            _ => {
                let what = edit(rng, &mut doc, t);
                if let Some(mut op) = record(&mut doc, &before, if rng.u8(..5) == 0 { "agent:x" } else { "user" }, what, &format!("{what} it"), t) {
                    if what == "drew" {
                        op.path = vec![[1.5, 2.0, 0.0], [3.0, 4.0, 12.0], [5.0, 6.0, 30.0]];
                    }
                    all.push(op);
                }
            }
        }
        then.push((t, doc.objects.clone()));
        if rng.u8(..3) > 0 && n != 59 {
            continue;
        }
        assert_eq!(open.save(&path, &doc, &all, look).unwrap(), Saved::default(), "seed {seed}");
        was.extend(then.drain(..).map(|(t, l)| (t, timeless(&l, &open))));
        if rng.bool() && n != 59 {
            continue;
        }
        let (mut new, mut back) = Open::load(&path).unwrap();
        assert!(!new.problems().iter().any(|p| p.grade == Grade::Wrong), "seed {seed}: {:?}", new.problems());
        let ops = new.ops(&mut back);
        assert_same(&called(&back.objects, &new), &called(&doc.objects, &open), format_args!("seed {seed}, step {n}"));
        assert_eq!((back.last_seq, back.created, back.modified, &back.space, &back.name), (doc.last_seq, doc.created, doc.modified, &doc.space, &doc.name));
        assert_eq!(ops.len(), all.len());
        for (a, b) in ops.iter().zip(&all) {
            assert_eq!((a.seq, a.t, &a.by, &a.action, &a.note, a.of, &a.path), (b.seq, b.t, &b.by, &b.action, &b.note, b.of, &b.path), "seed {seed}");
            // What differs by less than the file says may be missing.
            let real = |op: &Op, open: &Open| {
                let mut l: Vec<_> = op.changes.iter().map(|c| (timeless(c.before.as_slice(), open), timeless(c.after.as_slice(), open))).filter(|(a, b)| a != b).collect();
                l.sort_by_key(|(a, b)| a.first().or(b.first()).map(|x| x.0.clone()));
                l
            };
            assert_same(&real(a, &new), &real(b, &open), format_args!("seed {seed}, op {} {}", a.seq, a.action));
        }
        (open, doc, all) = (new, back, ops);
    }
    for (t, objects) in &was {
        let (then, _) = open.at("drawdoo-00001", *t);
        assert_same(&timeless(&then.objects, &open), objects, format_args!("seed {seed} at {t}"));
        // And the same with the steps as programs have them.
        let mut d = doc.clone();
        ops::rewind(&mut d, &all, *t);
        assert_same(&timeless(&d.objects, &open), objects, format_args!("seed {seed} at {t}, by steps"));
    }
    // Saving again what is there already writes nothing.
    let files = [path.clone(), umodo_formats::history::History::beside(&path)];
    let was = files.clone().map(|p| fs::read_to_string(p).unwrap());
    assert_eq!(open.save(&path, &doc, &all, look).unwrap(), Saved::default());
    assert_eq!(files.map(|p| fs::read_to_string(p).unwrap()), was);
    fs::remove_dir_all(&d).unwrap();
}

fn line(doc: &mut Doc, t: i64) {
    let mut o = Object::new(doc.ids.object(), Kind::Line, t);
    o.points = (0..3).map(|i| Point::new(doc.ids.point(), i as f64 * 10.0, 5.0, 2.0, 0.0, t)).collect();
    doc.objects.push(o);
}

/// Does something and notes it.
fn act(doc: &mut Doc, t: i64, what: &str, f: impl FnOnce(&mut Doc)) -> Vec<Op> {
    let before = doc.objects.clone();
    f(doc);
    record(doc, &before, "user", what, what, t).into_iter().collect()
}

fn read(p: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

fn change_file(p: &Path, f: impl FnOnce(&mut Value)) {
    let mut v = read(p);
    f(&mut v);
    fs::write(p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// What this version doesn't know stays, also with an object that was deleted and brought back.
#[test]
fn unknown_things_stay() {
    let d = folder("unknown");
    let path = file::path_of(&d, "a");
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), 1000, Space::default()));
    let mut all = act(&mut doc, 2000, "drew", |d| (0..3).for_each(|_| line(d, 2000)));
    open.save(&path, &doc, &all, none).unwrap();
    change_file(&path, |v| {
        v["x-mine"] = json!({"a": [1, 2]});
        v["objects"][1]["glow"] = json!({"size": 3});
        v["objects"][1]["text"] = json!(["Hello"]);
        v["objects"][1]["color"] = json!("accent");
        v["objects"].as_array_mut().unwrap().insert(1, json!({"object": "spiral", "id": "zzzz", "turns": 5}));
        v["objects"].as_array_mut().unwrap().push(json!({"object": "line", "points": [[1, 2], [3, 4]]}));
    });
    let (o, mut back) = Open::load(&path).unwrap();
    open = o;
    all = open.ops(&mut back);
    doc = back;
    assert_eq!(doc.objects.len(), 4, "the spiral isn't shown");
    assert_eq!((doc.objects[1].color, doc.objects[3].id, doc.objects[3].name.as_str()), (DEFAULT_COLOR, 4, "line-4"));
    let ids: Vec<Value> = read(&path)["objects"].as_array().unwrap().iter().map(|o| o["id"].clone()).collect();
    assert!(ids[4].is_null());

    // The object with the unknown things is moved, deleted and brought back, and the order is changed.
    all.extend(act(&mut doc, 3000, "moved", |d| d.objects[1].points[0].x = 77.0));
    all.extend(act(&mut doc, 4000, "deleted", |d| drop(d.objects.remove(1))));
    open.save(&path, &doc, &all, none).unwrap();
    assert_eq!(read(&path)["objects"].as_array().unwrap().len(), 4);
    // Whoever opens it anew can still take it back.
    let (o, mut back) = Open::load(&path).unwrap();
    open = o;
    all = open.ops(&mut back);
    doc = back;
    again(&mut doc, &mut all, false, 5000);
    all.extend(act(&mut doc, 6000, "layer", |d| d.objects.reverse()));
    open.save(&path, &doc, &all, none).unwrap();
    let v = read(&path);
    assert_eq!(v["x-mine"], json!({"a": [1, 2]}));
    let l = v["objects"].as_array().unwrap();
    assert_eq!((l.len(), l.iter().position(|o| o["id"] == "zzzz")), (5, Some(4)), "it stays behind the first line: {l:#?}");
    let o = l.iter().find(|o| o["id"] == ids[2]).unwrap();
    assert_eq!((&o["glow"], &o["text"], &o["color"], &o["points"][0]), (&json!({"size": 3}), &json!(["Hello"]), &json!("accent"), &json!([77, 5])));
    fs::remove_dir_all(&d).unwrap();
}

/// Two programs have the same drawdoo open.
#[test]
fn two_programs() {
    let d = folder("two");
    let path = file::path_of(&d, "a");
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), 1000, Space::default()));
    let mut all = act(&mut doc, 2000, "drew", |d| (0..2).for_each(|_| line(d, 2000)));
    open.save(&path, &doc, &all, none).unwrap();

    let (mut other, mut theirs) = Open::load(&path).unwrap();
    let mut their_ops = other.ops(&mut theirs);
    // Here a line gets another color, there it is moved, and both draw a new one.
    all.extend(act(&mut doc, 3000, "colour", |d| d.objects[0].color = [0.0, 100.0, 100.0, 100.0]));
    all.extend(act(&mut doc, 5000, "drew", |d| line(d, 5000)));
    their_ops.extend(act(&mut theirs, 4000, "moved", |d| d.objects[0].points[1].y = 50.0));
    their_ops.extend(act(&mut theirs, 6000, "drew", |d| line(d, 6000)));
    assert_eq!(open.save(&path, &doc, &all, none).unwrap(), Saved::default());
    assert!(other.save(&path, &theirs, &their_ops, none).unwrap().joined);
    let mut now = other.doc("a");
    let ops = other.ops(&mut now);
    assert_eq!(now.objects.len(), 4);
    assert_eq!((now.objects[0].color, now.objects[0].points[1].y), ([0.0, 100.0, 100.0, 100.0], 50.0));
    assert_eq!(ops.iter().map(|o| (o.seq, o.t, o.action.as_str())).collect::<Vec<_>>(), [(1, 2000, "drew"), (2, 3000, "colour"), (3, 4000, "moved"), (4, 5000, "drew"), (5, 6000, "drew")]);
    // Both had called theirs line-3. In each program they have numbers of their own, and going back works in the order in
    // which all of it was done.
    assert_eq!(now.objects.iter().map(|o| o.id).collect::<std::collections::HashSet<_>>().len(), 4);
    for (t, n, y) in [(5500, 3, 50.0), (4500, 2, 50.0), (3500, 2, 5.0)] {
        let (then, _) = other.at("a", t);
        assert_eq!((then.objects.len(), then.objects[0].points[1].y), (n, y), "at {t}");
    }
    // The first one goes on, and gets to know it as well.
    all.extend(act(&mut doc, 7000, "comment", |d| d.objects[1].comments.push("ok".into())));
    assert!(open.save(&path, &doc, &all, none).unwrap().joined);
    let mut both = open.doc("a");
    assert_eq!((both.objects.len(), open.ops(&mut both).len()), (4, 6));
    let (mut last, mut l) = Open::load(&path).unwrap();
    assert_eq!((norms(&l.objects).len(), last.ops(&mut l).len()), (4, 6));

    // An editor for text leaves no steps. Whoever saves next writes one for it, so that it can be taken back too.
    change_file(&path, |v| {
        v["objects"][1]["width"] = json!(30);
        v["objects"].as_array_mut().unwrap().push(json!({"object": "point", "points": [[9, 9]]}));
    });
    let more = act(&mut both, 8000, "moved", |d| d.objects[0].points[0].x = -5.0);
    assert!(open.save(&path, &both, &more, none).unwrap().joined);
    let mut both = open.doc("a");
    let mut all = open.ops(&mut both);
    assert_eq!((both.objects.len(), both.objects[1].points[0].thickness, both.objects[0].points[0].x), (5, 30.0, -5.0));
    let by: Vec<_> = all[all.len() - 2..].iter().map(|o| (o.by.as_deref(), o.changes.len())).collect();
    assert_eq!(by, [(None, 1), (Some("unknown"), 2)]);
    again(&mut both, &mut all, false, 9000);
    assert_eq!((both.objects.len(), both.objects[1].points[0].thickness, both.objects[0].points[0].x), (4, 2.0, -5.0));
    assert_eq!(open.save(&path, &both, &all, none).unwrap(), Saved::default());
    fs::remove_dir_all(&d).unwrap();
}

fn written(p: &Path, seconds_ago: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds_ago);
    fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
}

fn told(ops: &[Op]) -> Vec<(u64, Option<&str>, &str, usize)> {
    ops.iter().map(|o| (o.seq, o.by.as_deref(), o.action.as_str(), o.changes.len())).collect()
}

/// Somebody with an editor for text, or an AI, changes the file by hand, and leaves the history alone.
#[test]
fn by_hand() {
    let d = folder("hand");
    let path = file::path_of(&d, "a");
    let beside = umodo_formats::history::History::beside(&path);
    let now = umodo_formats::time::now() / 1000;
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), now - 90_000, Space::default()));
    let mut all = act(&mut doc, now - 80_000, "drew", |d| (0..2).for_each(|_| line(d, now - 80_000)));
    open.save(&path, &doc, &all, none).unwrap();

    // While it is open, and before the program does something itself: that is what is taken back first.
    change_file(&path, |v| v["objects"][0]["color"] = json!("#ff8800"));
    written(&path, 60);
    all.extend(act(&mut doc, now - 50_000, "drew", |d| line(d, now - 50_000)));
    assert!(open.save(&path, &doc, &all, none).unwrap().joined);
    doc = open.doc("a");
    all = open.ops(&mut doc);
    assert_eq!(told(&all), [(1, None, "drew", 2), (2, Some("unknown"), "changed", 1), (3, None, "drew", 1)]);
    assert_eq!((all[1].t / 1000 - now / 1000 + 60).abs() / 3, 0);
    again(&mut doc, &mut all, false, now - 40_000);
    assert_eq!((doc.objects.len(), doc.objects[0].color[0].round()), (2, 32.0));
    assert_eq!(open.save(&path, &doc, &all, none).unwrap(), Saved::default());

    // While nobody has it open.
    change_file(&path, |v| {
        v["objects"][1]["points"][0] = json!([-7, 7]);
        v["objects"].as_array_mut().unwrap().remove(0);
        v["objects"].as_array_mut().unwrap().push(json!({"object": "circle", "points": [[0, 0], [9, 9], [0, 18]], "closed": true}));
    });
    written(&beside, 30);
    written(&path, 20);
    for _ in 0..2 {
        (open, doc) = Open::load(&path).unwrap();
        all = open.ops(&mut doc);
        assert_eq!((told(&all[4..]), doc.last_seq), (vec![(5, Some("unknown"), "changed", 3)], 5));
    }
    let mut then = doc.clone();
    again(&mut then, &mut all.clone(), false, now);
    assert_eq!((then.objects.len(), then.objects[0].color[0].round(), then.objects[1].points[0].x), (2, 32.0, 0.0));
    all.extend(act(&mut doc, now, "comment", |d| d.objects[0].comments.push("ok".into())));
    assert_eq!(open.save(&path, &doc, &all, none).unwrap(), Saved::default());
    // It is noted once, also if somebody only touches the file.
    written(&beside, 30);
    let (mut open, mut doc) = Open::load(&path).unwrap();
    assert_eq!(told(&open.ops(&mut doc)[4..]), [(5, Some("unknown"), "changed", 3), (6, None, "comment", 1)]);

    // A drawdoo that an AI made. What it holds is told by a first step, which can't be taken back.
    let path = file::path_of(&d, "b");
    fs::write(&path, r#"{"umodo": "draw/1", "made": "2026-12-01T10:00:00Z", "objects": [{"object": "line", "points": [[0, 0], [5, 5]]}, {"object": "point", "points": [[1, 1]]}]}"#).unwrap();
    let (mut open, mut doc) = Open::load(&path).unwrap();
    let mut all = open.ops(&mut doc);
    assert_eq!((told(&all), doc.last_seq, all[0].t), (vec![(1, Some("unknown"), "found", 2)], 1, form::read_time("2026-12-01T10:00:00Z").unwrap()));
    assert_eq!((stacks(&all), open.at("b", all[0].t - 1).0.objects.len()), ((vec![], vec![]), 0));
    all.extend(act(&mut doc, now, "moved", |d| d.objects[1].points[0].x = 3.0));
    assert_eq!(open.save(&path, &doc, &all, none).unwrap(), Saved::default());
    let (mut open, mut doc) = Open::load(&path).unwrap();
    assert_eq!(told(&open.ops(&mut doc)), [(1, Some("unknown"), "found", 2), (2, None, "moved", 1)]);
    // Right after it was saved.
    change_file(&path, |v| v["objects"][0]["width"] = json!(9));
    let (mut open, mut doc) = Open::load(&path).unwrap();
    assert_eq!(told(&open.ops(&mut doc)[2..]), [(3, Some("unknown"), "changed", 1)]);
    fs::remove_dir_all(&d).unwrap();
}

/// Three programs have the same drawdoo open, and somebody changes it by hand as well. In the end all have the same, and the
/// steps tell all of it.
#[test]
fn many_at_once() {
    let rounds: u64 = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(24);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() as u64 / 2).max(1);
    std::thread::scope(|s| {
        for n in 0..threads {
            s.spawn(move || (n * rounds / threads..(n + 1) * rounds / threads).for_each(together));
        }
    });
}

#[test]
#[ignore = "one round: SEED=307"]
fn one_round() {
    together(std::env::var("SEED").unwrap().parse().unwrap());
}

fn together(seed: u64) {
    let rng = &mut Rng::with_seed(seed);
    let d = folder(&format!("many-{seed}"));
    let path = file::path_of(&d, "a");
    let now = || umodo_formats::time::now() / 1000;
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), now(), Space::default()));
    let all = act(&mut doc, now(), "drew", |d| (0..3).for_each(|_| line(d, 1)));
    open.save(&path, &doc, &all, none).unwrap();
    let mut programs: Vec<(Open, Doc, Vec<Op>)> = (0..3)
        .map(|_| {
            let (mut open, mut doc) = Open::load(&path).unwrap();
            let ops = open.ops(&mut doc);
            (open, doc, ops)
        })
        .collect();
    let mut by_hand = 0;
    let save = |(open, doc, all): &mut (Open, Doc, Vec<Op>)| {
        let joined = open.save(&path, doc, all, none).unwrap().joined;
        if joined {
            *doc = open.doc("a");
            *all = open.ops(doc);
        }
        joined
    };
    for _ in 0..80 {
        let who = rng.usize(..programs.len());
        match rng.u8(..10) {
            0 => {
                change_file(&path, |v| {
                    let l = v["objects"].as_array_mut().unwrap();
                    match rng.u8(..4) {
                        0 if !l.is_empty() => drop(l.remove(rng.usize(..l.len()))),
                        1 => l.push(json!({"object": "point", "points": [[rng.i32(..99), 9]]})),
                        2 => rng.shuffle(l),
                        _ => l.iter_mut().for_each(|o| o["width"] = json!(rng.u8(1..9))),
                    }
                });
                by_hand += 1;
            }
            1 => {
                let (_, doc, all) = &mut programs[who];
                let n = all.len();
                again(doc, all, rng.bool(), now());
                all[n..].iter_mut().for_each(|o| o.by = [None, Some("agent:x"), Some("app:y")][who].map(Into::into));
            }
            2..=5 => drop(save(&mut programs[who])),
            _ => {
                let (_, doc, all) = &mut programs[who];
                let before = doc.objects.clone();
                let what = edit(rng, doc, now());
                all.extend(record(doc, &before, ["user", "agent:x", "app:y"][who], what, what, now()));
            }
        }
    }
    // Everybody saves, and then again until there is nothing new for anybody.
    programs.iter_mut().for_each(|p| {
        save(p);
    });
    let mut n = 0;
    while programs.iter_mut().map(&save).filter(|j| *j).count() > 0 {
        n += 1;
        assert!(n < 9, "seed {seed}: it never ends");
    }
    // (What a program did itself can hold a change that is smaller than what the file says.)
    programs.iter_mut().for_each(|(open, doc, all)| *all = open.ops(doc));
    let (first, others) = programs.split_first().unwrap();
    for (i, p) in others.iter().enumerate() {
        assert_same(&called(&p.1.objects, &p.0), &called(&first.1.objects, &first.0), format_args!("seed {seed}, program {}", i + 2));
        assert_same(&told(&p.2), &told(&first.2), format_args!("seed {seed}, program {}", i + 2));
    }
    let unknown = first.2.iter().filter(|o| o.by.as_deref() == Some("unknown")).count();
    assert!(unknown <= by_hand, "seed {seed}: {unknown} steps for {by_hand} changes by hand: {:#?}", told(&first.2));
    // The steps lead to what is there.
    written(&umodo_formats::history::History::beside(&path), 60);
    let (mut open, mut doc) = Open::load(&path).unwrap();
    let ops = open.ops(&mut doc);
    assert_same(&told(&ops), &told(&first.2), format_args!("seed {seed}, opened again"));
    fs::remove_dir_all(&d).unwrap();
}

/// The history is written before the drawdoo. If the program dies in between, nothing is lost.
#[test]
fn a_crash_between_both() {
    let d = folder("crash");
    let path = file::path_of(&d, "a");
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), 1000, Space::default()));
    let mut all = act(&mut doc, 2000, "drew", |d| line(d, 2000));
    open.save(&path, &doc, &all, none).unwrap();
    let old = fs::read_to_string(&path).unwrap();
    all.extend(act(&mut doc, 3000, "drew", |d| line(d, 3000)));
    all.extend(act(&mut doc, 4000, "moved", |d| d.objects[0].points[1].y = 50.0));
    open.save(&path, &doc, &all, none).unwrap();
    // What if somebody put back an old copy of the drawdoo? Then it is what they want.
    fs::write(&path, &old).unwrap();
    let at = |secs| fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(secs) - std::time::Duration::from_secs(60)).unwrap();
    at(90);
    assert_eq!(Open::load(&path).unwrap().1.objects.len(), 1);
    at(0);
    let (mut open, mut back) = Open::load(&path).unwrap();
    assert_eq!(norms(&back.objects), norms(&doc.objects).into_iter().map(|o| Object { modified: o.created, ..o }).collect::<Vec<_>>());
    assert_eq!(open.ops(&mut back).len(), 3);
    open.save(&path, &back, &[], none).unwrap();
    assert_eq!((read(&path)["objects"].as_array().unwrap().len(), &read(&path)["seq"]), (2, &json!(3)));
    fs::remove_dir_all(&d).unwrap();
}

/// The example of the format, and what an AI might write.
#[test]
fn written_by_others() {
    let d = folder("others");
    // On another device, `UMODO_FORMATS` says where a copy of the folder lies.
    let examples = std::env::var_os("UMODO_FORMATS").map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formats"), Into::into).join("examples");
    let path = d.join("Timeline.draw");
    for n in ["Timeline.draw", "Timeline.draw.tcore"] {
        fs::copy(examples.join(n), d.join(n)).unwrap();
    }
    let text = fs::read_to_string(&path).unwrap();
    let (mut open, mut doc) = Open::load(&path).unwrap();
    let ops = open.ops(&mut doc);
    assert!(doc.objects.len() > 4 && !ops.is_empty() && open.problems().is_empty(), "{:?}", open.problems());
    assert_eq!(doc.objects[3].name, "the train");
    open.save(&path, &doc, &ops, none).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text, "nothing was changed");
    let steps = act(&mut doc, 1_798_300_000_000, "colour", |d| d.objects[0].color = [0.0, 100.0, 100.0, 100.0]);
    open.save(&path, &doc, &steps, none).unwrap();
    let new = fs::read_to_string(&path).unwrap();
    let old: Vec<&str> = text.lines().collect();
    let differ: Vec<_> = new.lines().filter(|l| !old.contains(l)).map(str::trim).collect();
    assert_eq!(differ, [r##""changed": "2026-12-26T15:46:40Z","##, r##""seq": 10,"##, r##""color": "#ff0000","##, r##""first": {"color": "#9aa0b4"}"##], "only what was changed: {new}");

    let bare = d.join("b.draw");
    fs::write(&bare, "{\n  // a triangle\n  objects: [{object: 'triangle', points: [[0, 0], [100, 0], [50, 80]], closed: true, color: '#0f0', in: 'nobody'}, {object: 'line', points: []},]\n}").unwrap();
    let (mut open, doc) = Open::load(&bare).unwrap();
    assert_eq!((doc.objects.len(), doc.objects[0].name.as_str(), doc.objects[0].parent), (1, "triangle-1", None));
    open.save(&bare, &doc, &[], none).unwrap();
    let v = read(&bare);
    assert_eq!((&v["umodo"], &v["objects"][0]["in"], v["objects"].as_array().unwrap().len()), (&json!("draw/1"), &json!("nobody"), 2));
    assert!(v["objects"][0]["id"].as_str().is_some_and(|i| i.len() == 5));

    // Of a newer version: it can be looked at, and isn't written.
    fs::write(&bare, r#"{"umodo": "draw/2", "space": {"on": "screen"}, "objects": [{"object": "line", "points": [[0, 0], [1, 1]]}]}"#).unwrap();
    let (mut open, doc) = Open::load(&bare).unwrap();
    assert_eq!(doc.objects.len(), 1);
    assert!(open.only_look().is_some() && open.save(&bare, &doc, &[], none).is_err());
    fs::remove_dir_all(&d).unwrap();
}

/// Pictures are found again when the drawdoo is taken to another space: by the space that the path starts from, and by a
/// fingerprint. And names: a drawdoo is renamed with all that belongs to it.
#[test]
fn spaces_pictures_and_names() {
    let d = folder("spaces");
    let space = d.join("space-00001");
    fs::create_dir_all(space.join("pictures")).unwrap();
    fs::create_dir_all(space.join("Drawdoos")).unwrap();
    fs::write(space.join("pictures").join("a.png"), "not really a picture").unwrap();
    let made = file::write_space(&space, Some("a"), None).unwrap();
    assert_eq!((made.id.len(), file::write_space(&space, Some("a"), None).unwrap().id), (36, made.id.clone()));
    let path = file::path_of(&space.join("Drawdoos"), "a");
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), 1000, Space::default()));
    let mut all = act(&mut doc, 2000, "drew", |d| {
        let mut o = Object::new(d.ids.object(), Kind::Picture, 2000);
        o.points = (0..4).map(|i| Point::new(d.ids.point(), i as f64, 5.0, 2.0, 0.0, 2000)).collect();
        o.picture = Some(Picture::new("pictures/a.png".into(), 40, 30));
        d.objects.push(o);
        line(d, 2000);
        d.objects[1].parent = Some(1);
    });
    let looks = |o: &Object| Some(Looks { like: format!("a {}", o.kind.word()), area: [0.0, 0.0, 9.0, 9.0], length: None, on: (o.id == 2).then(|| OnPicture { picture: 1, area: [1.0, 2.0, 3.04, 4.0], points: vec![[1.0, 2.0], [4.04, 6.0]] }) });
    open.save(&path, &doc, &all, looks).unwrap();
    let v = read(&path);
    let (pic, on) = (&v["objects"][0], &v["objects"][1]);
    assert_eq!((&pic["media"]["file"]["file"], &pic["media"]["file"]["space-id"]), (&json!("pictures/a.png"), &json!(made.id)));
    assert_eq!(pic["media"]["file"]["hash"], json!(format!("blake3:{}", blake3::hash(b"not really a picture").to_hex())));
    assert_eq!((&on["in"], &on["looks"]["on"], &on["looks"]["on-area"], &on["looks"]["on-points"]), (&pic["id"], &pic["id"], &json!([1, 2, 3, 4]), &json!([[1, 2], [4, 6]])));
    // What it looks like isn't part of its history, and goes when it is no longer true.
    assert!(!fs::read_to_string(umodo_formats::history::History::beside(&path)).unwrap().contains("looks"));
    all.extend(act(&mut doc, 3000, "moved", |d| d.objects[1].points[0].x = 30.0));
    open.save(&path, &doc, &all, none).unwrap();
    assert!(read(&path)["objects"][1].get("looks").is_none() && read(&path)["objects"][0].get("looks").is_some());
    // As it was before that, to be kept somewhere else.
    let then: Value = serde_json::from_str(&open.text_at("a", 2500, path.parent().unwrap(), |o, doc| looks(o).filter(|_| doc.objects.len() == 2))).unwrap();
    assert_eq!((&then["umodo"], &then["seq"], &then["changed"]), (&json!("draw/1"), &json!(1), &json!("1970-01-01T00:00:02Z")));
    assert_eq!((&then["objects"][1]["points"][0], &then["objects"][1]["id"], &then["objects"][1]["looks"]["like"]), (&json!([0, 5]), &v["objects"][1]["id"], &json!("a line")));
    assert_eq!(then["objects"][0]["media"]["file"]["file"], space.join("pictures/a.png").to_string_lossy().replace('\\', "/"));
    let none_yet: Value = serde_json::from_str(&open.text_at("a", 500, path.parent().unwrap(), |_, _| None)).unwrap();
    assert_eq!((&none_yet["seq"], &none_yet["objects"]), (&json!(0), &json!([])));

    let to = path.with_file_name("the plan.draw");
    fs::write(path.with_file_name("a.draw.jinfo"), "{}").unwrap();
    fs::write(path.with_file_name("a.drawing"), "").unwrap();
    file::rename(&path, &to).unwrap();
    let mut names: Vec<_> = fs::read_dir(space.join("Drawdoos")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["a.drawing", "the plan.draw", "the plan.draw.jinfo", "the plan.draw.tcore"]);
    assert_eq!((Open::load(&to).unwrap().1.name.as_str(), file::name_of(&to), file::name_of(&path.with_file_name("a.drawing"))), ("the plan", Some("the plan"), None));
    fs::write(path.with_file_name("b.draw"), "{objects: []}").unwrap();
    assert!(file::rename(&to, &path.with_file_name("b.draw")).unwrap_err().contains("there already"));
    assert_eq!(file::drawdoos(&space.join("Drawdoos")).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["the plan", "b"]);
    assert_eq!(file::current(&space.join("Drawdoos")).unwrap().file_name().unwrap(), "b.draw");
    let copy = file::write_space(&space, None, Some(&made.id)).unwrap();
    assert_eq!((copy.copy_of.as_deref(), copy.id == made.id, copy.draw.as_deref()), (Some(made.id.as_str()), false, Some("a.draw")));

    // Through the clipboard.
    let text = Open::text_of(&doc, &space, looks);
    let back = Open::read_text(&text, "b").unwrap();
    assert_eq!((norms(&back.objects), back.on_disk), (norms(&doc.objects), false));
    fs::remove_dir_all(&d).unwrap();
}

/// Folders from before 0.4.0, when a space was called an idek.
#[test]
fn folders_with_an_older_name() {
    let d = folder("older-names");
    let old = d.join("_idek").join("id.json");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, r#"{"umodo": "idek/1", "id": "0193f2a0", "draw": "a.draw", "mine:x": 1}"#).unwrap();
    let path = file::path_of(&d, "a");
    let text = r#"{"umodo": "draw/1", "space": {"on": "canvas"}, "objects": [{"object": "picture", "id": "a1b2c", "points": [[0, 0], [9, 0], [9, 9], [0, 9]], "media": {"file": {"file": "a.png", "idek": "0193f2a0", "hash": "blake3:1"}, "size": [9, 9]}}]}"#;
    fs::write(&path, text).unwrap();
    assert_eq!((file::space_of(&path).unwrap().1.id.as_str(), file::current(&d)), ("0193f2a0", Some(path.clone())));

    // It stays where it is, with all that is in it.
    assert_eq!(file::write_space(&d, Some("b"), None).unwrap().id, "0193f2a0");
    let v = read(&old);
    assert_eq!((&v["umodo"], &v["draw"], &v["mine:x"], d.join("_space").exists()), (&json!("space/1"), &json!("b.draw"), &json!(1), false));
    let (mut open, mut doc) = Open::load(&path).unwrap();
    let all = act(&mut doc, 3000, "moved", |d| d.objects[0].points[0].x = 5.0);
    open.save(&path, &doc, &all, none).unwrap();
    assert_eq!(read(&path)["objects"][0]["media"]["file"], json!({"file": "a.png", "space-id": "0193f2a0", "hash": "blake3:1"}));
    // A new one has the new name.
    fs::create_dir_all(d.join("new")).unwrap();
    file::write_space(&d.join("new"), None, None).unwrap();
    assert!(d.join("new/_space/id.json").exists());
    fs::remove_dir_all(&d).unwrap();
}

/// A large one: 2,000 objects of 12 points, each drawn by itself.
#[test]
fn speed() {
    let d = folder("speed");
    let path = file::path_of(&d, "a");
    let rng = &mut Rng::with_seed(7);
    let (mut open, mut doc) = (Open::new(), Doc::new("a".into(), 1000, Space::default()));
    let mut all = vec![];
    let time = |what: &str, t: Instant| println!("{what}: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    for i in 0..2000 {
        let mut o = object(rng, &mut doc.ids, 2000 + i);
        o.points = (0..12).map(|_| point(rng, &mut doc.ids, 2000)).collect();
        doc.objects.push(o.clone());
        doc.last_seq += 1;
        all.push(Op { seq: doc.last_seq, t: 2000 + i, action: "drew".into(), changes: vec![ops::Change { id: o.id, before: None, after: Some(o) }], ..Op::default() });
        if i == 0 || i == 1999 {
            let t = Instant::now();
            open.save(&path, &doc, &all, none).unwrap();
            time(&format!("saved after {} steps", i + 1), t);
        }
    }
    for i in 0..3 {
        all.extend(act(&mut doc, 9000 + i, "moved", |d| d.objects[700].points[1].x += 5.0));
        let t = Instant::now();
        open.save(&path, &doc, &all, none).unwrap();
        time("one moved and saved", t);
    }
    let t = Instant::now();
    let (mut open, mut back) = Open::load(&path).unwrap();
    time("read", t);
    let t = Instant::now();
    assert_eq!(open.ops(&mut back).len(), 2003);
    time("the steps", t);
    let t = Instant::now();
    assert_eq!(open.at("a", 2999).0.objects.len(), 1000);
    time("as it was in the middle", t);
    println!("{} kB, history {} kB", fs::metadata(&path).unwrap().len() / 1000, fs::metadata(umodo_formats::history::History::beside(&path)).unwrap().len() / 1000);
    fs::remove_dir_all(&d).unwrap();
}
