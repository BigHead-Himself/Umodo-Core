//! The preview as people use it: sounds play in it, with a strip of buttons and with hotkeys; what is kept in it stays; several
//! things are a small grid; and an area of its own goes from one result to the next. One test, since a process has one core.
//! UMODO_FILM: a film to try too.

use serde_json::json;
use std::time::{Duration, Instant};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, run, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

fn click(q: &mut Quiet, text: &str) {
    q.click(text);
    rest(q);
}

fn press(q: &mut Quiet, name: &str) {
    let c = icon(q, name).center();
    q.click_at(c.x, c.y);
    rest(q);
}

/// Where a file is among the results.
fn at(q: &Quiet, name: &str) -> egui::Pos2 {
    q.stage.texts.iter().find(|t| t.0 == name && t.1.min.x > 215.0 && t.1.max.x < 1090.0 && t.1.min.y > 190.0).unwrap_or_else(|| panic!("no {name:?} among the results")).1.center()
}

fn pick(q: &mut Quiet, name: &str) {
    let c = at(q, name);
    q.click_at(c.x, c.y);
    rest(q);
}

fn over(q: &mut Quiet, name: &str) {
    let c = at(q, name);
    q.at(c.x, c.y);
    rest(q);
}

/// So many seconds of a quiet tone.
fn tone(at: &std::path::Path, seconds: u32) {
    let n = 8000 * seconds;
    let mut b = vec![];
    for x in [b"RIFF".as_slice(), &(36 + n * 2).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &8000u32.to_le_bytes(), &16000u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &(n * 2).to_le_bytes()] {
        b.extend_from_slice(x);
    }
    b.extend((0..n).flat_map(|i| (((i as f64 / 80.0).sin() * 4000.0) as i16).to_le_bytes()));
    std::fs::write(at, b).unwrap();
}

/// What the clock of the strip says: "0:03 of 1:05" is 3.
fn clock(q: &Quiet) -> Option<u32> {
    let s = q.stage.texts.iter().find(|t| t.0.contains(" of ") && t.0.starts_with(|c: char| c.is_ascii_digit()) && t.0.contains(':'))?.0.clone();
    let (m, s) = s.split(" of ").next()?.split_once(':')?;
    Some(m.parse::<u32>().ok()? * 60 + s.parse::<u32>().ok()?)
}

/// A text in the panel at the right, and where it is.
fn side(q: &Quiet, text: &str) -> Option<egui::Pos2> {
    q.stage.texts.iter().find(|t| t.0 == text && t.1.min.x > 1100.0 && t.1.min.y > 80.0).map(|t| t.1.center())
}

/// What is known of a thing: it can be found, added and changed there, also for several things at once, and be kept.
fn infos(q: &mut Quiet, area: u64) {
    q.shell.section(area, "spy", Some(true));
    rest(q);
    until(q, "nothing is selected", |q| q.says("Nothing is selected") || side(q, "Sounds").is_some());
    pick(q, "Bell.wav");
    until(q, "its infos", |q| side(q, "Rating").is_some() && side(q, "Bell.wav").is_some());
    look(q, "spy");
    // One is added with a name and a value of one's own.
    q.click_at(1379.0, 157.0);
    rest(q);
    click(q, "Name of a new info");
    q.write("Mood");
    click(q, "Its value");
    q.write("calm");
    look(q, "spy-add");
    q.hot("Enter");
    until(q, "the new info", |q| side(q, "Mood").is_some() && side(q, "calm").is_some());
    assert!(side(q, "Open").is_some(), "the preview below is still unfolded: a click in what pops up over its header isn't for the header");
    // It is found by its name and by its value.
    for find in ["calm", "mood"] {
        q.click_at(1200.0, 157.0);
        q.hot("Ctrl+A");
        q.write(find);
        rest(q);
        assert!(side(q, "Mood").is_some() && side(q, "Rating").is_none(), "{find}: only what fits");
    }
    // Two clicks change it.
    q.double_click("Mood");
    rest(q);
    look(q, "spy-edit");
    q.hot("Ctrl+A");
    q.write("loud");
    q.hot("Enter");
    until(q, "another value", |q| side(q, "loud").is_some() && side(q, "calm").is_none());
    // With several things: what is different says so, and a change is one for all of them.
    pick(q, "Bell.wav");
    q.hot("Shift+Down");
    until(q, "both", |q| side(q, "2 things").is_some() && side(q, "Different").is_some());
    look(q, "spy-two");
    q.double_click("Mood");
    rest(q);
    q.write("soft");
    q.hot("Enter");
    until(q, "one value for both", |q| side(q, "soft").is_some() && side(q, "Different").is_none());
    pick(q, "Drum.wav");
    until(q, "the second one has it too", |q| side(q, "Drum.wav").is_some() && side(q, "soft").is_some());
    // Kept, whatever else is clicked.
    let lock = |q: &mut Quiet| {
        let c = q.stage.texts.iter().filter(|t| t.1.min.x > 1340.0 && t.1.center().y > 88.0 && t.1.center().y < 105.0).map(|t| t.1.center()).next().expect("the padlock of the infos");
        q.click_at(c.x, c.y);
        rest(q);
    };
    lock(q);
    look(q, "spy-kept");
    pick(q, "Read me.txt");
    look(q, "spy-kept2");
    assert!(side(q, "Drum.wav").is_some() && side(q, "soft").is_some(), "it stays");
    lock(q);
    until(q, "it follows again", |q| side(q, "Read me.txt").is_some() && side(q, "soft").is_none());
    q.click_at(1200.0, 157.0);
    q.hot("Ctrl+A");
    q.hot("Delete");
    rest(q);
    q.shell.section(area, "spy", Some(false));
    rest(q);
}

/// What a note is linked with is a tree, and a click on one of those goes there.
fn linked(w: &World) {
    let notes = w.home.join("studio/Notes");
    let u = w.core.index().unwrap();
    let path = |name: &str| notes.join(name).to_string_lossy().replace('\\', "/");
    // Somebody has said that these two belong together.
    let (mut a, mut b) = (u.about(&path("ideas.md")).unwrap(), u.about(&path("to do this week.md")).unwrap());
    b.set.0.insert("rating".into(), json!(4).into());
    a.ties.insert("relative".into(), b.item.clone().unwrap().into());
    a.time = String::new();
    b.time = String::new();
    u.say(vec![b, a]).unwrap();
    let mut q = w.window("explorer", "contents", json!({"path": notes.to_string_lossy().replace('\\', "/")}));
    until(&mut q, "the notes", |q| q.says("ideas.md"));
    let area = area(&q);
    q.shell.section(area, "preview", Some(false));
    q.shell.section(area, "spy", Some(true));
    rest(&mut q);
    pick(&mut q, "ideas.md");
    until(&mut q, "its infos and what it is linked with", |q| side(q, "Rating").is_some() && side(q, "Parents").is_some() && side(q, "Links").is_some() && side(q, "to do this week.md").is_some());
    look(&q, "spy-linked");
    // The arrow shows what is known of it, right there.
    let c = side(&q, "to do this week.md").unwrap();
    let x = q.stage.texts.iter().filter(|t| t.1.min.x > 1100.0 && (t.1.center().y - c.y).abs() < 6.0).map(|t| t.1.center().x).fold(f32::MAX, f32::min);
    q.click_at(x, c.y);
    rest(&mut q);
    look(&q, "spy-linked-open");
    let ratings = |q: &Quiet| q.stage.texts.iter().filter(|t| t.0 == "Rating" && t.1.min.x > 1100.0).count();
    assert_eq!(ratings(&q), 2, "its own and that of the other note");
    // One link away is only what it is linked with, nearer nothing but its own infos.
    let depth = q.stage.texts.iter().find(|t| t.0 == "2" && t.1.min.x > 1300.0 && t.1.center().y < 170.0).expect("the depth").1.center();
    q.click_at(depth.x, depth.y);
    q.click_at(depth.x, depth.y);
    q.hot("Ctrl+A");
    q.write("1");
    q.hot("Enter");
    rest(&mut q);
    look(&q, "spy-near");
    assert!(side(&q, "Parents").is_none() && side(&q, "Links").is_none() && ratings(&q) == 1, "only its own");
    q.click_at(depth.x, depth.y);
    q.click_at(depth.x, depth.y);
    q.hot("Ctrl+A");
    q.write("2");
    q.hot("Enter");
    until(&mut q, "its links again", |q| side(q, "Links").is_some());
    // Where an info comes from, if somebody wants to know.
    assert!(side(&q, "From").is_none());
    let c = side(&q, "Value").unwrap();
    q.right_click_at(c.x, c.y);
    rest(&mut q);
    click(&mut q, "From");
    q.hot("Esc");
    rest(&mut q);
    look(&q, "spy-from");
    assert!(side(&q, "From").is_some());
    // And there.
    let c = side(&q, "to do this week.md").unwrap();
    q.click_at(c.x, c.y);
    rest(&mut q);
    until(&mut q, "the other note", |q| side(q, "to do this week.md").is_some_and(|p| p.y < 135.0) && side(q, "ideas.md").is_some());
    look(&q, "spy-there");
}

/// An area only for the preview: A and D go from one result to the next, however they lie.
fn alone(w: &World, path: &str) {
    let mut q = w.window("explorer", "contents", json!({"path": path, "seek": {"umodo": "seek/1", "view": {"as": "icons"}}}));
    until(&mut q, "the files", |q| q.says("Drum.wav"));
    let area = area(&q);
    q.shell.open("explorer", "preview", umodo_host::How::Beside, Some(area), json!({}));
    rest(&mut q);
    let c = q.stage.texts.iter().find(|t| t.0.starts_with("Bell") && t.1.min.x > 215.0 && t.1.min.y > 190.0).expect("the first file").1.center();
    q.click_at(c.x, c.y);
    until(&mut q, "it is in the preview", |q| q.says("of 1:05"));
    look(&q, "alone");
    // The strip is one row where there is room for that.
    let slider = q.need(" of 1:05");
    let b = icon(&q, "play");
    assert!((b.center().y - slider.center().y).abs() < 4.0, "one row: {b:?} {slider:?}");
    q.at(b.center().x, b.center().y - 150.0);
    rest(&mut q);
    let titles = |q: &Quiet, name: &str| q.stage.texts.iter().any(|t| t.0 == name && t.1.min.x > 650.0);
    q.hot("D");
    until(&mut q, "the next one", |q| q.says("of 0:08"));
    q.hot("A");
    until(&mut q, "the first one", |q| q.says("of 1:05"));
    // The arrows go a step within what plays, and D goes on from there.
    q.hot("Right");
    until(&mut q, "a step on", |q| clock(q) >= Some(5));
    q.hot("D");
    q.hot("D");
    rest(&mut q);
    q.hot("D");
    until(&mut q, "the text", |q| q.says("Two sounds."));
    look(&q, "alone-text");
    // There is nothing that plays in a text, so the arrows go from one to the next too.
    q.hot("Left");
    rest(&mut q);
    q.hot("Left");
    q.hot("A");
    q.hot("A");
    until(&mut q, "the first one again", |q| q.says("of 1:05"));
    q.hot("Space");
    until(&mut q, "it plays", |q| clock(q) >= Some(1));
    q.hot("Space");
    rest(&mut q);
    let _ = titles;
}

fn area(q: &Quiet) -> u64 {
    q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap()
}

#[test]
fn the_preview() {
    let w = World::new("preview");
    linked(&w);
    let folder = w.home.join("studio/Sounds");
    std::fs::create_dir_all(&folder).unwrap();
    tone(&folder.join("Bell.wav"), 65);
    tone(&folder.join("Drum.wav"), 8);
    std::fs::write(folder.join("Read me.txt"), "Two sounds.").unwrap();
    let film = std::env::var_os("UMODO_FILM");
    if let Some(f) = &film {
        std::fs::copy(f, folder.join("Film.mp4")).unwrap();
    }
    let path = folder.to_string_lossy().replace('\\', "/");
    let mut q = w.window("explorer", "contents", json!({"path": path}));
    until(&mut q, "the files", |q| q.says("Drum"));
    let area = area(&q);
    infos(&mut q, area);
    q.shell.section(area, "preview", Some(true));
    rest(&mut q);
    pick(&mut q, "Bell.wav");
    if !mediacore::can() {
        assert!(!q.shell.contexts(q.win).contains("explorer:plays"));
        return;
    }
    let t = Instant::now();
    while !q.says("of 1:05") {
        rest(&mut q);
        std::thread::sleep(Duration::from_millis(30));
        if t.elapsed() > Duration::from_secs(8) {
            // A computer without loudspeakers.
            look(&q, "nothing");
            assert!(q.says("Nothing is connected") || q.says("Windows c"), "{:?}", q.stage.texts);
            return;
        }
    }
    assert_eq!(clock(&q), Some(0));
    look(&q, "sound");
    let plays = |q: &Quiet| q.shell.contexts(q.win).contains("core:playing");
    assert!(!plays(&q) && q.shell.contexts(q.win).contains("explorer:plays"));
    // The one to play is in the middle of the preview, and larger than the others.
    let b = icon(&q, "play");
    let slider = q.need("0:00 of 1:05");
    assert!(b.min.y > slider.max.y - 4.0, "the buttons are below the slider in a side panel");

    // Space plays and stops it, while the mouse is over the results.
    over(&mut q, "Bell.wav");
    q.hot("Space");
    until(&mut q, "it plays", |q| plays(q) && clock(q) >= Some(1));
    look(&q, "sound-plays");
    q.hot("Space");
    until(&mut q, "it stops", |q| !plays(q));
    look(&q, "sound-stops");
    // With the mouse over the preview the arrows go a step back and forward. Elsewhere they stay what they are.
    let c = icon(&q, "play").center();
    q.at(c.x, c.y);
    rest(&mut q);
    let was = clock(&q).unwrap();
    q.hot("Right");
    q.hot("Right");
    until(&mut q, "two steps forward", |q| clock(q) >= Some(was + 9));
    q.hot("Left");
    until(&mut q, "one step back", |q| clock(q) <= Some(was + 6));
    // The slider goes anywhere.
    let r = q.need(" of 1:05");
    q.click_at(r.min.x - 40.0, r.center().y);
    until(&mut q, "far along", |q| clock(q) > Some(30));
    // How fast: it stays from one sound to the next.
    click(&mut q, "1x");
    until(&mut q, "the speeds", |q| q.says("0.25x"));
    click(&mut q, "2x");
    rest(&mut q);
    pick(&mut q, "Drum.wav");
    until(&mut q, "the other sound", |q| q.says("of 0:08"));
    assert!(q.says("2x") && clock(&q) == Some(0), "{:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    press(&mut q, "play");
    let t = Instant::now();
    until(&mut q, "it is over", |q| !plays(q) && clock(q) >= Some(7));
    assert!(t.elapsed().as_secs_f64() < 6.5, "twice as fast");
    // Over and over.
    press(&mut q, "repeat");
    press(&mut q, "play");
    until(&mut q, "it plays from the beginning", |q| plays(q) && clock(q) < Some(4));

    // Kept: another thing is clicked, and it goes on.
    over(&mut q, "Drum.wav");
    q.hot("P");
    rest(&mut q);
    pick(&mut q, "Bell.wav");
    assert!(q.says("of 0:08") && plays(&q), "what is kept plays on");
    q.hot("P");
    until(&mut q, "it follows again", |q| q.says("of 1:05"));
    assert!(!plays(&q), "the other one is over with it");

    // In the panel and in what pops up at once: both show the same.
    let shown = |q: &Quiet, what: &str| q.stage.texts.iter().filter(|t| t.0.contains(what)).count();
    run(&mut q, "explorer", "item-preview", json!({}));
    until(&mut q, "it is there twice", |q| shown(q, "0:00 of 1:05") == 2);
    look(&q, "twice");
    run(&mut q, "explorer", "item-preview", json!({}));
    until(&mut q, "one of them is gone", |q| shown(q, "0:00 of 1:05") == 1);

    // Text is shown as text, and nothing plays there.
    pick(&mut q, "Read me.txt");
    until(&mut q, "the text", |q| q.says("Two sounds."));
    assert!(!q.shell.contexts(q.win).contains("explorer:plays"));

    // Several things are a small grid with what they add up to.
    pick(&mut q, "Bell.wav");
    q.hot("Shift+Down");
    rest(&mut q);
    until(&mut q, "two of them", |q| q.says("2 things"));
    // Each name is right below its picture.
    let name = q.stage.texts.iter().find(|t| t.0 == "Drum.wav" && t.1.min.x > 1100.0).unwrap().1;
    let picture = q.stage.texts.iter().filter(|t| t.1.min.x > 1100.0 && t.1.max.y <= name.min.y && t.1.width() > 25.0).map(|t| t.1.max.y).fold(0.0, f32::max);
    assert!(name.min.y - picture < 80.0, "{name:?} {picture}");
    look(&q, "two");

    if film.is_some() {
        pick(&mut q, "Film.mp4");
        until(&mut q, "the film", |q| clock(q) == Some(0) && !q.says("0:00 of 0:00"));
        std::thread::sleep(Duration::from_millis(700));
        rest(&mut q);
        look(&q, "film");
        // A click on it plays it.
        let r = q.need(" of ");
        q.click_at(1250.0, r.min.y - 100.0);
        until(&mut q, "the film plays", |q| plays(q) && clock(q) >= Some(1));
        look(&q, "film-plays");
    }

    // What nobody can see doesn't play on.
    pick(&mut q, "Bell.wav");
    until(&mut q, "the first sound again", |q| q.says("of 1:05"));
    press(&mut q, "play");
    until(&mut q, "it plays", |q| plays(q));
    q.shell.section(area, "preview", Some(false));
    rest(&mut q);
    assert!(!plays(&q) && !q.shell.contexts(q.win).contains("explorer:plays"));
    drop(q);
    alone(&w, &path);
}
