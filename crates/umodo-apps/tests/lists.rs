//! The lists of all files are only in memory while somebody needs them. One test in a file, since a process has one core.

mod seen;
use seen::*;
use std::time::Duration;

/// Seconds go by until the lists are out of memory.
fn leave(w: &World, q: &mut Quiet) {
    until(q, "the lists are out of memory", |_| {
        w.core.look_after_index();
        w.core.items().unwrap().is_resting()
    });
    until(q, "nothing of them is left", |_| w.core.items().unwrap().files().count() <= 1);
}

#[test]
fn lists_that_nobody_needs() {
    let w = World::new("lists");
    let c = w.core.clone();
    let all = w.home.join("studio/Harbor Lights");
    let folder = all.to_string_lossy().replace('\\', "/");
    let shows = json!({ "at": folder, "levels": 0, "seek": { "umodo": "seek/1" } });
    let mut q = w.window("explorer", "contents", shows.clone());
    q.size(WIDE, 1000.0);
    until(&mut q, "the folder", |q| !at(q, "Harbor Lights rough cut.mp4").is_empty());
    until(&mut q, "everything is read", |_| c.index().is_some_and(|u| u.to_read() == 0));
    if c.items().unwrap().files().with(|l| l.iter().any(|d| d.about.journal.is_none())) {
        // This disk can't tell later what has changed: then they stay.
        return;
    }
    let full = c.index.memory();
    let events = w.call("calendar", "item.all", json!({ "kinds": ["event"] }));
    assert!(events.as_array().unwrap().len() > 3);

    // Somebody looks at a folder: they stay, however long it takes. They also do if somebody wants that.
    *c.index.stays.lock().unwrap() = Some(Duration::ZERO);
    let stay = |q: &mut Quiet| {
        for _ in 0..3 {
            c.look_after_index();
            rest(q);
        }
        assert!(!c.items().unwrap().is_resting());
    };
    stay(&mut q);
    w.away(&mut q);
    c.settings.set("explorer", "lists-stay", Some(json!(true))).unwrap();
    stay(&mut q);
    c.settings.set("explorer", "lists-stay", None).unwrap();
    leave(&w, &mut q);
    assert!(c.index.memory() < full / 4, "{} of {full}", c.index.memory());

    // Apps have their things all the same, and can say something about them, and nobody needs the lists for that.
    assert_eq!(w.call("calendar", "item.all", json!({ "kinds": ["event"] })), events);
    w.call("calendar", "item.say", json!({ "acts": [{ "is": "event", "set": { "title": "Tea with Mira" } }] }));
    assert_eq!(w.call("calendar", "item.all", json!({ "kinds": ["event"] })).as_array().unwrap().len(), events.as_array().unwrap().len() + 1);
    c.look_after_apps();
    assert!(c.items().unwrap().is_resting());

    // Who looks at the folder again sees it as it is now.
    std::fs::write(all.join("came meanwhile.txt"), "a").unwrap();
    std::fs::rename(all.join("Script"), all.join("Words")).unwrap();
    let mut q = w.window("explorer", "contents", shows);
    q.size(WIDE, 1000.0);
    until(&mut q, "the file that came", |q| !at(q, "came meanwhile.txt").is_empty());
    until(&mut q, "the other name", |q| !at(q, "Words").is_empty() && at(q, "Script").is_empty());

    // Who asks for files waits for them a little, and who asks for a kind of files hears when they are there.
    w.away(&mut q);
    leave(&w, &mut q);
    assert_eq!(w.call("calendar", "item.find", json!({ "find": "name:\"came meanwhile.txt\"" }))["total"], 1);
    leave(&w, &mut q);
    assert!(umodo_core::services::call(&c, "calendar", "item.all", json!({ "kinds": ["video"] })).is_err());
    until(&mut q, "they are there again", |_| !c.items().unwrap().is_resting());
    w.call("calendar", "item.all", json!({ "kinds": ["video"] }));
}
