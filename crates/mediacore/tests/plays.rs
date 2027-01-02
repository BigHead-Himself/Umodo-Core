//! A sound that the test makes itself, and a film if there is one to try: UMODO_FILM says where.

use mediacore::{Player, State};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn until(p: &Player, what: &str, f: impl Fn(&State) -> bool) -> State {
    let t = Instant::now();
    loop {
        let s = p.state();
        if f(&s) {
            return s;
        }
        assert!(t.elapsed() < Duration::from_secs(15), "never came true: {what}: {s:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// So many seconds of a tone.
fn tone(at: &Path, seconds: u32) {
    let n = 8000 * seconds;
    let mut b = vec![];
    for x in [b"RIFF".as_slice(), &(36 + n * 2).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &8000u32.to_le_bytes(), &16000u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &(n * 2).to_le_bytes()] {
        b.extend_from_slice(x);
    }
    b.extend((0..n).flat_map(|i| (((i as f64 / 8000.0 * 440.0 * std::f64::consts::TAU).sin() * 8000.0) as i16).to_le_bytes()));
    std::fs::write(at, b).unwrap();
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("umodo-media-test-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_sound_plays_stops_and_goes_on_elsewhere() {
    if !mediacore::can() {
        return;
    }
    mediacore::mute();
    let d = folder("sound");
    // A name with everything in it that an address would say otherwise.
    let f = d.join("Tone #1, 100% für alle (é).wav");
    tone(&f, 6);
    let p = Player::open(&f, || {});
    let s = until(&p, "it is open", |s| s.ready || s.wrong.is_some());
    // A computer without loudspeakers, or without what plays sounds.
    if let Some(w) = s.wrong {
        eprintln!("not tried: {w}");
        return;
    }
    assert!((s.long - 6.0).abs() < 0.1 && s.size.is_none() && !s.playing && s.at == 0.0, "{s:?}");
    p.play(true);
    assert!(p.state().playing, "what was asked for shows at once");
    let s = until(&p, "it plays", |s| s.playing && s.at > 0.3);
    assert!(s.at < 3.0, "{s:?}");
    p.play(false);
    let s = until(&p, "it stops", |s| !s.playing);
    std::thread::sleep(Duration::from_millis(400));
    assert!((p.state().at - s.at).abs() < 0.2, "it stays where it is: {s:?} {:?}", p.state());
    p.go(4.0);
    until(&p, "it is somewhere else", |s| (s.at - 4.0).abs() < 0.1);
    p.speed(2.0);
    let t = Instant::now();
    p.play(true);
    let s = until(&p, "it is over", |s| !s.playing && s.at > 5.5);
    assert!(t.elapsed().as_secs_f64() < 1.9, "twice as fast: {:?} {s:?}", t.elapsed());
    // Over and over.
    p.again(true);
    p.go(5.0);
    p.play(true);
    until(&p, "it is near its end", |s| s.playing && s.at > 5.2);
    until(&p, "it begins again", |s| s.playing && s.at < 2.0);
    drop(p);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn what_cannot_be_played_says_so() {
    if !mediacore::can() {
        return;
    }
    let d = folder("wrong");
    let f = d.join("Not a film.mp4");
    std::fs::write(&f, b"This is only text.").unwrap();
    let p = Player::open(&f, || {});
    let s = until(&p, "it says what is wrong", |s| s.wrong.is_some());
    assert!(!s.playing && s.wrong.unwrap().len() > 10);
    drop(p);
    std::fs::remove_dir_all(&d).unwrap();
}

/// Nobody can stop what nobody sees.
#[test]
fn what_nobody_looks_at_stops() {
    if !mediacore::can() {
        return;
    }
    mediacore::mute();
    let d = folder("unseen");
    let f = d.join("Tone.wav");
    tone(&f, 20);
    let p = Player::open(&f, || {});
    if until(&p, "it is open", |s| s.ready || s.wrong.is_some()).wrong.is_some() {
        return;
    }
    p.play(true);
    until(&p, "it plays", |s| s.playing && s.at > 0.2);
    std::thread::sleep(Duration::from_millis(4500));
    let s = p.state();
    assert!(!s.playing && s.at < 4.5, "{s:?}");
    drop(p);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_film_shows_its_pictures() {
    let Some(f) = std::env::var_os("UMODO_FILM") else { return };
    mediacore::mute();
    let t = Instant::now();
    let p = Player::open(Path::new(&f), || {});
    p.room(480, 480);
    let s = until(&p, "it is open", |s| s.ready || s.wrong.is_some());
    println!("open after {:?}: {s:?}", t.elapsed());
    let first = loop {
        if let Some(f) = p.frame() {
            break f;
        }
        until(&p, "nothing is wrong", |s| s.wrong.is_none());
        assert!(t.elapsed() < Duration::from_secs(15), "no picture");
        std::thread::sleep(Duration::from_millis(5));
    };
    println!("the first picture after {:?}: {} x {}", t.elapsed(), first.wide, first.high);
    assert!(first.wide <= 480 && first.high <= 480 && first.rgba.len() == first.wide * first.high * 4);
    if let Some(o) = std::env::var_os("UMODO_LOOK") {
        std::fs::write(Path::new(&o).join(format!("film-{}x{}.rgba", first.wide, first.high)), &first.rgba).unwrap();
    }
    p.play(true);
    let (t, mut n) = (Instant::now(), 0);
    while t.elapsed() < Duration::from_secs(2) {
        p.state();
        n += usize::from(p.frame().is_some());
        std::thread::sleep(Duration::from_millis(3));
    }
    println!("{n} pictures in two seconds, at {:?}", p.state());
    assert!(n > 10);
    p.play(false);
    p.go(s.long / 2.0);
    let t = Instant::now();
    p.frame();
    let middle = loop {
        if let Some(f) = p.frame() {
            break f;
        }
        p.state();
        assert!(t.elapsed() < Duration::from_secs(5), "no picture there");
        std::thread::sleep(Duration::from_millis(3));
    };
    println!("a picture from the middle after {:?}", t.elapsed());
    for (name, f) in [("first", &first), ("middle", &middle)] {
        let light = f.rgba.chunks_exact(4).filter(|p| p[..3].iter().any(|c| *c > 60)).count();
        assert!(light * 4 > f.wide * f.high, "the {name} picture is dark");
    }
}

/// One that isn't black, if there is one: many films begin with nothing to see.
#[test]
fn a_still_of_a_film() {
    let d = folder("still");
    let text = d.join("Not a film.mp4");
    std::fs::write(&text, b"This is only text.").unwrap();
    assert!(mediacore::still(&text, 200).is_none());
    let sound = d.join("Tone.wav");
    tone(&sound, 1);
    let t = Instant::now();
    assert!(mediacore::still(&sound, 200).is_none() && t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    std::fs::remove_dir_all(&d).unwrap();
    let Some(f) = std::env::var_os("UMODO_FILM") else { return };
    let t = Instant::now();
    let (f, size) = mediacore::still(Path::new(&f), 200).expect("a picture of it");
    println!("{} x {} of {size:?} after {:?}", f.wide, f.high, t.elapsed());
    assert!(f.wide.max(f.high) <= 200 && size.0 >= f.wide as u32 && f.rgba.len() == f.wide * f.high * 4);
    assert!(f.rgba.chunks_exact(4).any(|c| c[..3].iter().any(|x| *x > 100)), "it is black");
}
