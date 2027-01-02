//! Plays files with sound or moving pictures. A player runs on a thread of its own: it is told what to do, and says where it is and
//! what is to be seen. On Windows it uses what Windows plays films with. For other systems there is nothing yet: see [`can`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod win;

/// Whether sounds and films can be played on this system.
pub const fn can() -> bool {
    cfg!(windows)
}

static MUTE: AtomicBool = AtomicBool::new(false);

/// Nothing is heard from now on, whatever plays: for tests.
pub fn mute() {
    MUTE.store(true, Relaxed);
}

/// What a player says of itself.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The file is open, and what follows is known.
    pub ready: bool,
    pub playing: bool,
    /// Where it is and how long it is, in seconds.
    pub at: f64,
    pub long: f64,
    /// How large its pictures are. None: there is only sound.
    pub size: Option<(u32, u32)>,
    /// Why it can't be played.
    pub wrong: Option<String>,
}

impl Default for State {
    fn default() -> State {
        State { ready: false, playing: false, at: 0.0, long: 0.0, size: None, wrong: None }
    }
}

/// A picture of a film, as rows of red, green, blue and how solid it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub wide: usize,
    pub high: usize,
    pub rgba: Vec<u8>,
}

/// What a player is told.
#[cfg_attr(not(windows), allow(dead_code))]
enum Do {
    Play(bool),
    Go(f64),
    Speed(f64),
    Loud(f64),
    Again(bool),
    /// How much room there is for its pictures, in pixels.
    Room(u32, u32),
    /// Something that it hears from the system.
    #[cfg(windows)]
    Heard(i32, usize, u32),
    End,
}

struct Shared {
    state: Mutex<State>,
    frame: Mutex<Option<Frame>>,
    /// When somebody last looked.
    seen: Mutex<Instant>,
    /// How much it was told that it hasn't done yet: until then what was asked for is what shows.
    asked: AtomicUsize,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// How long something plays on that nobody can see, and so can't stop, in seconds.
#[cfg_attr(not(windows), allow(dead_code))]
const UNSEEN: f64 = 3.0;

/// A file that is open to be played. It ends when this is dropped.
pub struct Player {
    to: Sender<Do>,
    shared: Arc<Shared>,
}

impl Player {
    /// Opens a file. It waits at its beginning, and calls `wake` whenever there is something new to show.
    pub fn open(path: &Path, wake: impl Fn() + Send + Sync + 'static) -> Player {
        let (to, from) = channel();
        let shared = Arc::new(Shared { state: Default::default(), frame: Default::default(), seen: Mutex::new(Instant::now()), asked: AtomicUsize::new(0), wake: Box::new(wake) });
        #[cfg(windows)]
        {
            let (path, back, s) = (path.to_path_buf(), to.clone(), shared.clone());
            let _ = std::thread::Builder::new().name("player".into()).spawn(move || win::run(&path, from, back, &s));
        }
        #[cfg(not(windows))]
        {
            let _ = (path, from);
            shared.state.lock().unwrap().wrong = Some("Sounds and films can't be played here yet".into());
        }
        Player { to, shared }
    }

    /// Where it is now. Whoever asks looks at it: what nobody asks about any more stops after a few seconds.
    pub fn state(&self) -> State {
        *self.shared.seen.lock().unwrap() = Instant::now();
        self.shared.state.lock().unwrap().clone()
    }

    /// The picture that is to be seen now, if it is another one than the last time.
    pub fn frame(&self) -> Option<Frame> {
        self.shared.frame.lock().unwrap().take()
    }

    fn tell(&self, d: Do) {
        let _ = self.to.send(d);
    }

    pub fn play(&self, on: bool) {
        // What was asked for shows at once.
        let mut s = self.shared.state.lock().unwrap();
        if s.ready {
            s.playing = on;
        }
        self.shared.asked.fetch_add(1, Relaxed);
        drop(s);
        self.tell(Do::Play(on));
    }

    /// To another moment, in seconds.
    pub fn go(&self, at: f64) {
        let mut s = self.shared.state.lock().unwrap();
        let at = at.clamp(0.0, s.long.max(0.0));
        s.at = at;
        self.shared.asked.fetch_add(1, Relaxed);
        drop(s);
        self.tell(Do::Go(at));
    }

    /// How fast it plays: 1 as it was recorded.
    pub fn speed(&self, x: f64) {
        self.tell(Do::Speed(x));
    }

    /// How loud it is: from 0 to 1.
    pub fn loud(&self, v: f64) {
        self.tell(Do::Loud(v.clamp(0.0, 1.0)));
    }

    /// It begins again when it is over.
    pub fn again(&self, on: bool) {
        self.tell(Do::Again(on));
    }

    /// How much room there is for its pictures, in pixels: they come no larger than that.
    pub fn room(&self, wide: u32, high: u32) {
        self.tell(Do::Room(wide.max(16), high.max(16)));
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.tell(Do::End);
    }
}

/// A picture of a film that isn't black, no larger than `most` in both directions, and how large its pictures are. None: it has none,
/// or it can't be played here. It takes a moment: this is for threads that nobody waits for.
pub fn still(path: &Path, most: u32) -> Option<(Frame, (u32, u32))> {
    const WAITS: Duration = Duration::from_secs(5);
    /// How light a picture has to be, out of 255.
    const BLACK: u64 = 20;
    let p = Player::open(path, || ());
    p.room(most, most);
    let (mut last, mut from) = (None, Instant::now());
    let mut later = [1.0, 4.0, 12.0].into_iter();
    while from.elapsed() < WAITS {
        let s = p.state();
        if s.wrong.is_some() || s.ready && s.size.is_none() {
            break;
        }
        if let Some((f, size)) = p.frame().zip(s.size) {
            let some: Vec<u64> = f.rgba.chunks_exact(4).step_by(13).map(|c| c[..3].iter().map(|x| *x as u64).sum::<u64>() / 3).collect();
            let light = some.iter().sum::<u64>() / some.len().max(1) as u64;
            last = Some((f, size));
            // It stands still, so the next one that comes is the one from there.
            match later.find(|t| *t < s.long - 0.1).filter(|_| light < BLACK) {
                Some(t) => (from, _) = (Instant::now(), p.go(t)),
                None => break,
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    last
}

/// How large a picture of `size` is in a place of `room`: all of it, and never larger than it is.
#[cfg_attr(not(windows), allow(dead_code))]
fn fit(size: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let k = (room.0 as f64 / size.0.max(1) as f64).min(room.1 as f64 / size.1.max(1) as f64).min(1.0);
    (((size.0 as f64 * k).round() as u32).max(2), ((size.1 as f64 * k).round() as u32).max(2))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_picture_fits_and_keeps_its_shape() {
        assert_eq!(super::fit((1920, 1080), (480, 1000)), (480, 270));
        assert_eq!(super::fit((1080, 1920), (480, 480)), (270, 480));
        assert_eq!(super::fit((64, 48), (480, 480)), (64, 48));
    }
}
