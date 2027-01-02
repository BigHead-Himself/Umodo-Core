//! Searches with a thread of their own: whoever shows a list never waits, sees the last one until there is another, and is told then.

mod common;

use common::{Dir, act, say, until};
use seekore::hurry::hurry;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use umodex::ask::Ask;
use umodex::live::{Live, Seen};
use umodo_formats::arrange::What;

const LONG: Duration = Duration::from_secs(20);

fn titles(s: &Seen) -> Vec<String> {
    s.rows(0..999).unwrap().into_iter().map(|r| if r.title.is_empty() { r.file.unwrap().name } else { r.title }).collect()
}

/// What is shown comes to be this.
fn shows(l: &Live, want: &[&str]) {
    until(&format!("{want:?}"), || l.seen().is_some_and(|s| s.rows(0..0).is_some() && titles(&s) == want));
}

#[test]
fn lists_come_by_themselves() {
    let d = Dir::new("soon");
    for n in ["b.txt", "a.txt", "c.png", "Songs/one.flac", "Songs/two.flac"] {
        d.write(n, "x");
    }
    let u = d.open("pc");
    let told = Arc::new(AtomicUsize::new(0));
    let t = told.clone();
    let l = u.live_soon("ext:txt", move |_| _ = t.fetch_add(1, Relaxed));
    assert!(l.wait(LONG));
    until("it was told", || told.load(Relaxed) > 0);
    let was = l.seen().unwrap();
    assert_eq!((was.total(), titles(&was), was.place(&d.path("b.txt"))), (2, vec!["a.txt".into(), "b.txt".into()], Some(1)));
    // The same as for whoever asks and waits.
    assert_eq!(was.rows(0..9), Some(u.live("ext:txt", |_| {}).rows(0..9)));
    // Something else is there, and who has the last list keeps it.
    d.write("aa.txt", "x");
    shows(&l, &["a.txt", "aa.txt", "b.txt"]);
    let now = l.seen().unwrap();
    assert!(!now.is(&was) && was.total() == 2 && titles(&was) == ["a.txt", "b.txt"]);

    // What is said about a thing stands in its row, and can change the order, the groups and what there is at all.
    let songs = u.live_soon(Ask::from("ext:flac").sort("rating desc; name").unwrap().group("rating").unwrap(), |_| {});
    shows(&songs, &["one.flac", "two.flac"]);
    say(&u, &d.path("Songs/two.flac"), json!({"is": "song", "set": {"rating": 5}}));
    shows(&songs, &["two.flac", "one.flac"]);
    let s = songs.seen().unwrap();
    assert_eq!(s.groups().iter().map(|g| (g.title.clone(), g.count)).collect::<Vec<_>>(), [("5".to_string(), 1), (String::new(), 1)]);
    let sum = s.numbers(&What::read("rating").unwrap(), true).unwrap();
    assert_eq!((sum.all, sum.have), (vec![5.0], 1));
    let rated = u.live_soon("rating:>3", |_| {});
    shows(&rated, &["two.flac"]);
    say(&u, &d.path("Songs/one.flac"), json!({"is": "song", "set": {"rating": 4}}));
    shows(&rated, &["one.flac", "two.flac"]);

    // Nobody looks: nothing is made anew. When somebody does again, it comes.
    rated.look(false);
    let (was, n) = (rated.seen().unwrap(), told.load(Relaxed));
    say(&u, &d.path("Songs/one.flac"), json!({"set": {"rating": 1}}));
    until("the others know it", || u.live("rating:>3", |_| {}).total() == 1);
    d.write("z.txt", "x");
    until("they are told", || told.load(Relaxed) > n);
    assert!(rated.settle(LONG) && rated.seen().unwrap().is(&was));
    rated.look(true);
    shows(&rated, &["two.flac"]);
}

/// A thing that only comes up later: then the same words mean something else.
#[test]
fn words_come_to_mean_something_else() {
    let d = Dir::new("soon-words");
    d.write("a.txt", "x");
    let u = d.open("pc");
    let l = u.live_soon("@plant", |_| {});
    assert!(l.wait(LONG) && l.seen().unwrap().total() == 0);
    let id = umodex::items::id_text(umodex::items::new_id(umodo_formats::time::now()));
    u.say(vec![act(json!({"item": id, "is": "plant", "set": {"title": "Fern"}}))]).unwrap();
    shows(&l, &["Fern"]);
    assert_eq!(l.seen().unwrap().place(&id), Some(0));
}

/// Long lists, while files come all the time and things are said: nobody who shows one waits for anybody.
#[test]
fn nobody_waits_in_front_of_a_long_list() {
    let d = Dir::new("soon-many");
    for n in 0..200 {
        std::fs::create_dir_all(d.path(&format!("f{n}"))).unwrap();
        (0..50).for_each(|k| _ = d.write(&format!("f{n}/{k}.txt"), &"x".repeat(k)));
    }
    let u = d.open("pc");
    let l = u.live_soon(Ask::from("ext:txt").sort("size desc").unwrap(), |_| {});
    assert!(l.wait(LONG));
    assert_eq!(l.seen().unwrap().total(), 10_000);
    until("all of it is in order", || l.seen().unwrap().is_ready(0..usize::MAX));
    let (begin, mut longest, mut n) = (Instant::now(), Duration::ZERO, 0);
    std::thread::scope(|s| {
        s.spawn(|| {
            for k in 0..40 {
                d.write(&format!("new/{k}.txt"), "y");
                say(&u, &d.path(&format!("f{k}/1.txt")), json!({"set": {"rating": k % 5}}));
            }
        });
        while begin.elapsed() < Duration::from_secs(2) {
            let start = Instant::now();
            hurry(|| {
                let s = l.seen().unwrap();
                let at = fastrand::usize(..s.total() - 100);
                // (None: there is another list in a moment.)
                assert!(!s.is_ready(at..at + 100) || s.rows(at..at + 100).is_none_or(|r| r.len() == 100));
                s.version();
            });
            (longest, n) = (longest.max(start.elapsed()), n + 1);
        }
    });
    println!("{n} times a hundred rows, the longest took {longest:?}");
    assert!(longest < Duration::from_millis(400), "{longest:?}");
    until("all are there", || l.seen().unwrap().total() == 10_040);
    // Somebody types on: what nobody waits for any more ends, and the index can close meanwhile.
    let more: Vec<_> = (0..20).map(|n| u.live_soon(format!("{n} ext:txt").as_str(), |_| {})).collect();
    more.iter().for_each(|l| l.give_up());
    let start = Instant::now();
    drop(u);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(more.iter().all(|l| l.settle(LONG)) && l.seen().unwrap().rows(0..1).is_none());
}
