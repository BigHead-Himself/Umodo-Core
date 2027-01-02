//! Things that apps bring, and searches for them.

mod common;

use common::*;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;
use umodex::ask::Ask;
use umodex::brought::{Lacks, Thing, Type, Wanted};
use umodex::items::{id_text, new_id};
use umodex::results::Row;
use umodex::{News, Umodex};
use umodo_formats::time::{Now, Time};
use umodo_formats::types::info::Act;
use umodo_formats::value::Kind;

fn kind(app: &str, name: &str, when: &str, infos: &[(&str, Kind)]) -> Type {
    Type { app: app.into(), name: name.into(), when: when.into(), infos: infos.iter().map(|i| (i.0.to_string(), i.1)).collect(), ..Default::default() }
}

fn thing(kind: &str, key: &str, title: &str, infos: Value) -> Thing {
    Thing { key: key.into(), kind: kind.into(), title: title.into(), infos: infos.as_object().unwrap().clone(), ..Default::default() }
}

fn titles(l: &[Row]) -> Vec<&str> {
    l.iter().map(|r| r.title.as_str()).collect()
}

fn named(u: &Umodex, find: &str) -> Vec<String> {
    u.search(find, 0..100).rows.into_iter().map(|r| r.title).collect()
}

fn midnight(day: &str) -> i64 {
    Time::read(day).unwrap().span(&Now::here().zone).from
}

/// Recodoos are folders, so they are found as what they are and as files, and people can say something about them.
#[test]
fn files_of_an_app() {
    let d = Dir::new("brought-files");
    let told = Arc::new(AtomicUsize::new(0));
    let t = told.clone();
    let u = Umodex::open(d.setup("pc"), move |n| {
        if matches!(n, News::Wanted) {
            t.fetch_add(1, Relaxed);
        }
    })
    .unwrap();
    d.write("mindoos/core__menu/_.recodoo", "");
    d.write("mindoos/core__lift/_.recodoo", "");
    assert!(u.wait(Duration::from_secs(60)));
    // Nobody knows what that is.
    let l = u.live("@recodoo", |_| {});
    assert_eq!((l.total(), l.lacks()), (0, Some(Lacks::Unknown(vec!["recodoo".into()]))));
    assert!(u.wanted().is_empty());
    u.types("mindoo", vec![kind("mindoo", "recodoo", "recorded", &[("recorded", Kind::Time), ("length", Kind::Duration), ("status", Kind::Text)])]);
    let w = Wanted { app: "mindoo".into(), kind: "recodoo".into(), ..Default::default() };
    assert_eq!((u.wanted(), l.lacks(), told.load(Relaxed)), (vec![w.clone()], Some(Lacks::Waits(vec!["mindoo".into()])), 1));
    let one = |name: &str, status: &str, when: &str| Thing {
        path: d.path(&format!("mindoos/{name}")),
        look: json!({"hue": 20}),
        ..thing("recodoo", &d.path(&format!("mindoos/{name}")), &name.replace("core__", "The "), json!({"status": status, "recorded": when, "length": 90}))
    };
    u.bring(&w, true, vec![], vec![one("core__menu", "waits", "2026-12-26T10:00"), one("core__lift", "done", "2026-12-27T10:00"), one("core__new", "waits", "2026-12-28T10:00")]);
    // (The files of an open search come a moment later.)
    until("all three are there", || l.total() == 3);
    let rows = l.rows(0..9);
    assert_eq!(titles(&rows), ["The new", "The lift", "The menu"], "the one that isn't a file yet comes first");
    assert_eq!((l.lacks(), rows.iter().filter(|r| r.file.is_some()).count()), (None, 2));
    let (app, t) = rows[1].thing.clone().unwrap();
    assert_eq!((&*app, t.key.as_str(), t.look["hue"].as_i64()), ("mindoo", d.path("mindoos/core__lift").as_str(), Some(20)));
    assert!(u.search("@recodos", 0..9).rows.is_empty());
    // What its infos are is known, in plain searches too.
    assert_eq!(named(&u, "@recodoo status:waits"), ["The new", "The menu"]);
    assert_eq!(named(&u, "@recodoo length:>1m when:2026-12-27"), ["The lift"]);
    assert_eq!(named(&u, "@folder @recodoo"), ["The lift", "The menu"]);
    assert_eq!(named(&u, &format!("@recodoo in:\"{}\"", d.path("mindoos"))), ["The new", "The lift", "The menu"]);
    let by_time = |l: &Ask| titles(&u.search(l.clone(), 0..9).rows).iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(by_time(&Ask::from("@recodoo").sort("when desc").unwrap()), ["The new", "The lift", "The menu"]);
    // Somebody says something about one: it is one of them still.
    let a = u.about(&d.path("mindoos/core__menu")).unwrap();
    u.say(vec![Act { set: act(json!({"set": {"rating": 5}})).set, add: act(json!({"add": {"tag": "ui"}})).add, ..a }]).unwrap();
    assert_eq!(named(&u, "@recodoo #ui rating:5 status:waits"), ["The menu"]);
    // A new one gets its folder.
    d.write("mindoos/core__new/_.recodoo", "");
    until("its folder is known", || l.rows(0..9).iter().filter(|r| r.file.is_some()).count() == 3);
    assert_eq!(titles(&l.rows(0..9)).len(), 3);
    // Changes: one is done, and one is gone.
    u.bring(&w, false, vec![d.path("mindoos/core__lift")], vec![one("core__menu", "done", "2026-12-26T10:00")]);
    assert_eq!(named(&u, "@recodoo status:done"), ["The menu"]);
    until("one is gone", || l.total() == 2);
    assert_eq!(named(&u, "#ui"), ["The menu"]);
    // All of them once more, and less than before.
    u.bring(&w, true, vec![], vec![one("core__menu", "done", "2026-12-26T10:00")]);
    until("only one is left", || titles(&l.rows(0..9)) == ["The menu"]);
    u.cannot_bring(&w, "The folder can't be read");
    assert_eq!((l.total(), l.lacks()), (1, Some(Lacks::Trouble("The folder can't be read".into()))));
    u.bring(&w, true, vec![], vec![one("core__menu", "done", "2026-12-26T10:00")]);
    assert_eq!(l.lacks(), None);
    // Nobody looks any more.
    drop(l);
    until("nothing is wanted", || told.load(Relaxed) == 2);
    assert_eq!(named(&u, "@recodoo"), ["The menu"], "for a while it stays");
    until("it rests", || u.rest());
    u.wake(Duration::from_secs(20));
    assert_eq!(named(&u, "@recodoo"), Vec::<String>::new());
    assert_eq!(named(&u, "#ui"), ["core__menu"], "what was said stays");
}

/// What a tracker has recorded, and the times of events: only as much as somebody looks at.
#[test]
fn things_of_a_stretch_of_time() {
    let d = Dir::new("brought-times");
    let u = d.open("pc");
    let times = [("from", Kind::Time), ("to", Kind::Time)];
    u.types("tracker", vec![Type { until: "to".into(), timed: true, usual: "2026-12-26".into(), ..kind("tracker", "activity", "from", &times) }]);
    u.types("calendar", vec![Type { until: "length".into(), timed: true, ..kind("calendar", "event", "start", &[("start", Kind::Time), ("length", Kind::Duration)]) }]);
    u.types("mofoods", vec![kind("mofoods", "meal", "time", &[("time", Kind::Time), ("kcal", Kind::Number)])]);
    let event = id_text(new_id(1));
    u.say(vec![act(json!({"item": event, "is": "event", "set": {"title": "Training", "start": "2026-12-21T18:00"}, "add": {"tag": "sport"}}))]).unwrap();
    let day = |from: &str, to: &str| (Some(midnight(from)), Some(midnight(to)));
    let want = |app: &str, kind: &str, (from, to)| Wanted { app: app.into(), kind: kind.into(), from, to };
    // Whole days are wanted, whatever part of them somebody looks at.
    let spans = want("tracker", "activity", day("2026-12-26", "2026-12-27"));
    let l = u.live("@activity when:2026-12-26T10:00..2026-12-26T11:59", |_| {});
    let usual = u.live("@activity", |_| {});
    assert_eq!(u.wanted(), vec![spans.clone()]);
    let span = |from: &str, to: &str, title: &str| thing("activity", &format!("{from}-{to}"), title, json!({"from": format!("2026-12-26T{from}"), "to": format!("2026-12-26T{to}")}));
    u.bring(&spans, true, vec![], vec![span("09:00", "10:00", "Mail"), span("09:30", "10:30", "Code"), span("11:00", "11:20", "Talk"), span("12:00", "13:00", "Lunch")]);
    assert_eq!(titles(&l.rows(0..9)), ["Code", "Talk"]);
    assert_eq!((usual.total(), l.lacks()), (4, None));
    assert!(u.search("Talk", 0..9).rows.is_empty(), "they aren't among the items");
    // Without a time, there are only the events themselves.
    assert_eq!(named(&u, "@event"), ["Training"]);
    // All sorts of things in one list.
    let all = u.live(Ask::from("<@event | @meal> when:2026-12-21..2027-01-03").sort("when").unwrap().group("when by day").unwrap(), |_| {});
    let events = want("calendar", "event", day("2026-12-21", "2027-01-04"));
    let meals = want("mofoods", "meal", (None, None));
    assert_eq!(u.wanted(), vec![events.clone(), meals.clone(), spans.clone()]);
    let at = |t: &str| Thing { of: event.clone(), ..thing("event", &format!("{event}@{t}"), "Training", json!({"start": t, "length": 3600})) };
    u.bring(&events, true, vec![], vec![at("2026-12-21T18:00"), at("2026-12-28T18:00")]);
    assert_eq!((all.total(), all.lacks()), (2, Some(Lacks::Waits(vec!["mofoods".into()]))));
    u.bring(&meals, true, vec![], vec![
        thing("meal", "1", "Soup", json!({"time": "2026-12-28T12:00", "kcal": 320})),
        thing("meal", "2", "Bread", json!({"time": "2026-11-28T12:00", "kcal": 200})),
    ]);
    let p = all.page(0..9);
    assert_eq!(titles(&p.rows), ["Training", "Soup", "Training"]);
    assert_eq!(p.groups.iter().map(|g| (g.title.as_str(), g.count)).collect::<Vec<_>>(), [("2026-12-21", 1), ("2026-12-28", 2)]);
    assert_eq!(all.lacks(), None);
    // The tags of the event hold for its times. So does what is said later.
    let few = u.live("<@event | @meal> when:2026-12-21..2027-01-03 #sport", |_| {});
    assert_eq!(few.total(), 2);
    let soup = p.rows[1].id.map(id_text).unwrap();
    u.say(vec![act(json!({"item": soup, "add": {"tag": "sport"}, "set": {"rating": 4}}))]).unwrap();
    assert_eq!(few.total(), 3);
    assert_eq!(few.rows(0..9).iter().find(|r| r.title == "Soup").unwrap().infos["rating"], json!(4));
    u.say(vec![act(json!({"item": event, "set": {"place": "Gym"}}))]).unwrap();
    assert_eq!(few.rows(0..9).iter().filter(|r| r.infos.get("place").is_some()).count(), 2);
    assert_eq!(u.row_of(&soup).unwrap().infos["kcal"], json!(320));
    let later = p.rows[2].id.map(id_text).unwrap();
    assert_eq!(u.row_of(&later).unwrap().infos["start"], json!("2026-12-28T18:00"), "what is only in a table is found by its ID");
    // A meal is among the items as well.
    assert_eq!(named(&u, "@meal kcal:>300"), ["Soup"]);
    assert_eq!(named(&u, "@meal"), ["Bread", "Soup"]);
    // One span grows, one goes.
    u.bring(&spans, false, vec!["11:00-11:20".into()], vec![Thing { key: "09:00-10:00".into(), ..span("09:00", "10:40", "Mail") }]);
    assert_eq!(titles(&l.rows(0..9)), ["Code", "Mail"]);
    // What was said about a meal is known without the app: after the next start, it says what it is.
    drop((l, usual, all, few));
    drop(u);
    let u = d.open("pc");
    let r = &u.search("#sport rating:4", 0..9).rows[0];
    assert_eq!((r.title.as_str(), r.kind.as_str(), r.infos["thing"].as_str()), ("Soup", "meal", Some("mofoods/meal/1")));
}

/// A search that is made once waits for the app.
#[test]
fn searching_once() {
    let d = Dir::new("brought-once");
    let u = Arc::new(d.open("pc"));
    u.types("mofoods", vec![kind("mofoods", "meal", "time", &[])]);
    assert_eq!(u.search_waiting("@meal", 0..9, Duration::from_millis(50)).total, 0, "nobody answers");
    let app = u.clone();
    let t = std::thread::spawn(move || {
        // (`News::Wanted` only comes if the first search was over before the second one began.)
        until("somebody wants it", || !app.wanted().is_empty());
        std::thread::sleep(Duration::from_millis(50));
        app.bring(&app.wanted()[0], true, vec![], vec![thing("meal", "1", "Soup", json!({}))]);
    });
    assert_eq!(titles(&u.search_waiting("@meal", 0..9, Duration::from_secs(20)).rows), ["Soup"]);
    t.join().unwrap();
}

/// Words find all that an app says, its words can have an order of their own, and the values of its infos are counted.
#[test]
fn what_an_app_says() {
    let d = Dir::new("brought-words");
    let u = d.open("pc");
    d.write("mindoos/core__menu/_.recodoo", "");
    assert!(u.wait(Duration::from_secs(60)));
    let infos = [("status", Kind::Choice), ("about", Kind::Text), ("project", Kind::Text), ("recorded", Kind::Time)];
    let order = ["waits", "work", "done"].map(String::from).to_vec();
    u.types("mindoo", vec![Type { orders: vec![("status".into(), order)], ..kind("mindoo", "recodoo", "recorded", &infos) }]);
    u.types("tracker", vec![Type { timed: true, usual: "2026-12-26".into(), ..kind("tracker", "activity", "from", &[("from", Kind::Time), ("project", Kind::Text)]) }]);
    let l = u.live(Ask::from("@recodoo").sort("status").unwrap().group("status").unwrap(), |_| {});
    let one = |name: &str, status: &str, about: &str| thing("recodoo", name, name, json!({"status": status, "about": about, "project": "Core", "recorded": "2026-12-26T10:00", "people": ["Ann"]}));
    let file = Thing { path: d.path("mindoos/core__menu"), ..one("Menu", "waits", "Radial menus that stay") };
    u.bring(&u.wanted()[0], true, vec![], vec![one("Old", "done", "Tiling of windows"), file, one("New", "work", "A tiling demo"), one("Odd", "asleep", "")]);
    until("the folder is known", || l.total() == 4);
    let p = l.page(0..9);
    assert_eq!(titles(&p.rows), ["Menu", "New", "Old", "Odd"]);
    assert_eq!(p.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["waits", "work", "done", "asleep"]);
    // (Two at once, and one that is a folder on a disk.)
    let sorted = |find: &str| { let mut l = named(&u, find); l.sort(); l };
    assert_eq!(sorted("@recodoo tiling"), ["New", "Old"]);
    assert_eq!(sorted("@recodoo radial"), ["Menu"]);
    assert_eq!(sorted("@recodoo core ann !tiling"), ["Menu", "Odd"]);
    assert_eq!(sorted("@recodoo 2026"), Vec::<String>::new(), "times are no words");
    assert!(sorted("tiling").is_empty(), "only who looks for things of the app gets that");
    let values = |find: &str, info: &str| u.values(find, info).into_iter().map(|(v, n)| (v.as_str().unwrap_or("?").to_string(), n)).collect::<Vec<_>>();
    assert_eq!(values("@recodoo tiling", "project"), [("Core".to_string(), 2)]);
    assert_eq!(values("@recodoo", "tags"), []);
    // (There are items of this kind too: it doesn't matter here.)
    u.say(vec![act(json!({"item": id_text(new_id(7)), "is": "project", "set": {"title": "Core"}}))]).unwrap();
    assert_eq!(values("@recodoo status:done;work", "project"), [("Core".to_string(), 2)]);
    let s = u.live("@activity", |_| {});
    let w = s.wants()[0].clone();
    u.bring(&w, true, vec![], vec![thing("activity", "1", "Mail", json!({"from": "2026-12-26T10:00", "project": "Home"})), thing("activity", "2", "Code", json!({"from": "2026-12-26T11:00", "project": "Core"}))]);
    assert_eq!(values("@activity home", "project"), [("Home".to_string(), 1)]);
    assert_eq!(values("@activity", "project").len(), 2);
    let one = u.thing("tracker", "activity", "2").unwrap();
    assert_eq!((one.title.as_str(), s.place_of("tracker", "activity", "2"), s.place_of("tracker", "activity", "3")), ("Code", Some(0), None));
    // What is an item anyway is asked of nobody.
    u.types("training", vec![Type { items: true, ..kind("training", "exercise", "", &[("sets", Kind::Number)]) }]);
    let e = u.live("@exercise", |_| {});
    assert_eq!((e.total(), e.wants().len(), e.lacks()), (0, 0, None));
}

/// A type that is an item anyway: the app only says what it has worked out, and what people say counts more.
#[test]
fn items_with_worked_out_infos() {
    let d = Dir::new("brought-items");
    let u = d.open("pc");
    let (rice, beans) = (id_text(new_id(1)), id_text(new_id(2)));
    u.say(vec![
        act(json!({"item": rice, "is": "food", "set": {"title": "Rice", "kcal": 130}})),
        act(json!({"item": beans, "is": "food", "set": {"title": "Beans", "kcal": 90}})),
    ])
    .unwrap();
    u.types("mofoods", vec![kind("mofoods", "food", "", &[("eaten", Kind::Number)])]);
    let l = u.live(Ask::from("@food").sort("eaten desc").unwrap(), |_| {});
    u.bring(&u.wanted()[0], true, vec![], vec![thing("food", &beans, "", json!({"eaten": 12, "kcal": 1})), thing("food", &rice, "", json!({"eaten": 3}))]);
    let r = l.rows(0..9);
    assert_eq!(titles(&r), ["Beans", "Rice"]);
    assert_eq!((r[0].infos["kcal"].clone(), r[0].infos["eaten"].clone()), (json!(1), json!(12)), "the app knows better what its things are like");
    u.say(vec![act(json!({"item": rice, "set": {"title": "Basmati"}})), act(json!({"item": beans, "set": {"kcal": 91}}))]).unwrap();
    assert_eq!(l.rows(0..1)[0].infos["kcal"], json!(91), "until somebody says something else");
    assert_eq!(titles(&l.rows(0..9)), ["Beans", "Basmati"]);
    // The app itself gets them as they were said.
    let mut said = u.said(&["food"]);
    said.sort_by(|a, b| b.title.cmp(&a.title));
    assert_eq!(said.iter().map(|r| (r.title.as_str(), r.infos["kcal"].as_i64(), r.infos.contains_key("eaten"), r.thing.is_some())).collect::<Vec<_>>(), [("Beans", Some(91), false, false), ("Basmati", Some(130), false, false)]);
    assert_eq!(l.rows(0..1)[0].infos["eaten"], json!(12), "nothing else has changed");
    assert_eq!((u.thing("mofoods", "food", &beans).unwrap().title, l.place_of("mofoods", "food", &rice)), ("Beans".into(), Some(1)));
    u.say(vec![act(json!({"item": beans, "gone": true}))]).unwrap();
    assert_eq!(titles(&l.rows(0..9)), ["Basmati"]);
    u.types("mofoods", vec![]);
    assert_eq!(l.rows(0..9)[0].infos.get("eaten"), None, "an app that is removed takes along what it brought");
    assert_eq!(l.total(), 1);
}

#[test]
fn items_that_take_place_again_and_again() {
    let d = Dir::new("brought-again");
    let u = d.open("pc");
    let (swim, trip) = (id_text(new_id(1)), id_text(new_id(2)));
    u.say(vec![
        act(json!({"item": swim, "is": "event", "set": {"title": "Swimming", "calendar": "x1", "rating": 5}})),
        act(json!({"item": trip, "is": "event", "set": {"title": "Trip", "calendar": "x2"}})),
    ])
    .unwrap();
    u.types("calendar", vec![Type { timed: true, ..kind("calendar", "event", "from", &[("from", Kind::Time), ("calendar", Kind::Text)]) }]);
    // Without a time, each of them is there once, and the items are there before the app says more of them.
    let all = u.live(Ask::from("@event").sort("title").unwrap(), |_| {});
    let once = u.wanted();
    assert_eq!((once.len(), once[0].from, once[0].to, titles(&all.rows(0..9))), (1, None, None, vec!["Swimming", "Trip"]));
    u.bring(&once[0], true, vec![], vec![thing("event", &swim, "", json!({"calendar": "Sports", "from": "2026-12-01T10:00:00Z"})), thing("event", &trip, "", json!({"calendar": "Holidays", "from": "2026-12-26T10:00:00Z"}))]);
    assert_eq!(u.search("@event calendar:sports", 0..9).total, 1);
    assert_eq!(all.total(), 2);
    // With one, each time of them is a thing of its own, and what was said about the item holds for all of them.
    let days = u.live(Ask::from("@event when:2026-12").sort("from").unwrap(), |_| {});
    let w = u.wanted().into_iter().find(|w| w.is_timed()).unwrap();
    let at = |id: &str, day: &str| Thing { of: id.into(), ..thing("event", &format!("{id}@{day}"), "Swimming", json!({"from": format!("{day}T10:00:00Z")})) };
    u.bring(&w, true, vec![], vec![at(&swim, "2026-12-01"), at(&swim, "2026-12-08")]);
    let r = days.rows(0..9);
    assert_eq!((r.len(), r[1].infos["rating"].clone(), all.total()), (2, json!(5), 2));
    drop(days);
    until("only the items are wanted", || u.wanted() == once);
    // Whoever looks for what belongs to one of them looks for the item, and not for its times.
    let near = u.live("parent(@event)", |_| {});
    assert_eq!((near.wants(), near.lacks()), (once, None));
    u.types("tracker", vec![Type { timed: true, usual: "today".into(), ..kind("tracker", "activity", "from", &[]) }]);
    assert!(u.live("parent(@activity)", |_| {}).wants().is_empty());
}
