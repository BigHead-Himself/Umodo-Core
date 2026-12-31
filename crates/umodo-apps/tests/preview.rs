//! The preview as people use it: sounds play in it, with a strip of buttons and with hotkeys; what is kept in it stays; several
//! things are a small grid; and an area of its own goes from one result to the next. One test, since a process has one core.
//! UMODO_FILM: a film to try too.

use serde_json::json;
use std::time::{Duration, Instant};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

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

#[test]
fn the_preview() {
    mediacore::mute();
    let w = World::new("preview");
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
    let area = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap();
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
}
