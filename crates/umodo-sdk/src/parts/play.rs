//! What plays: a sound, a film made of pictures, a text that is read along with it. The app keeps a [`Player`], which says where it
//! is. The core shows by itself how it goes on, so that the app only hears what somebody does.

pub use crate::node::{Film, Link, Played, Playing, Reader};
use crate::node;
use crate::ui::{Response, Ui};
use std::time::Instant;

/// Where something is that plays, and how it goes on.
#[derive(Clone, Debug)]
pub struct Player {
    was: Playing,
    since: Instant,
    /// From 0 to 1.
    pub loud: f64,
}

impl Player {
    /// It stands at its beginning. How long it is, in seconds.
    pub fn new(long: f64) -> Player {
        Player { was: Playing { long: long.max(0.0), ..Default::default() }, since: Instant::now(), loud: 1.0 }
    }

    /// How it is now.
    pub fn now(&self) -> Playing {
        let s = self.since.elapsed().as_secs_f64();
        Playing { at: self.was.after(s), on: self.was.goes(s), ..self.was.clone() }
    }
    /// In seconds from its beginning.
    pub fn at(&self) -> f64 {
        self.was.after(self.since.elapsed().as_secs_f64())
    }
    pub fn is_on(&self) -> bool {
        self.was.goes(self.since.elapsed().as_secs_f64())
    }
    pub fn long(&self) -> f64 {
        self.was.long
    }
    /// How many seconds from now it is over, if it plays.
    pub fn left(&self) -> Option<f64> {
        let p = self.now();
        (p.on && !p.again).then(|| (p.long - p.at - p.skipped(p.at, p.long)).max(0.0) / p.speed.max(0.01))
    }

    fn change(&mut self, f: impl FnOnce(&mut Playing)) {
        self.was = self.now();
        self.since = Instant::now();
        f(&mut self.was);
    }
    /// How long it is, and what it leaps over, once that is known.
    pub fn set(&mut self, long: f64, skips: Vec<(f64, f64)>) {
        self.change(|p| (p.long, p.skips, p.at) = (long.max(0.0), skips, p.at.min(long.max(0.0))));
    }
    /// What is over begins again.
    pub fn play(&mut self, on: bool) {
        self.change(|p| {
            if on && p.at >= p.long - 0.1 {
                p.at = 0.0;
            }
            p.on = on;
        });
    }
    pub fn go(&mut self, at: f64) {
        self.change(|p| p.at = at.clamp(0.0, p.long));
    }
    pub fn did(&mut self, d: Played) {
        match d {
            Played::Play(on) => self.play(on),
            Played::Go(at) => self.go(at),
            Played::Speed(v) => self.change(|p| p.speed = v.clamp(0.05, 16.0)),
            Played::Again(on) => self.change(|p| p.again = on),
            Played::Loud(v) => self.loud = v.clamp(0.0, 1.0),
        }
    }

    /// Whatever `f` shows goes on with it: [`film`], [`reader`], [`sound`](Player::sound), and lanes that have `plays`.
    pub fn show<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        ui.group(node::Group { play: Some(self.now()), ..Default::default() }, f).inner
    }

    /// The strip to play it with, with something more at its end, in so much room. What somebody does there is done to it. True: that
    /// was so just now.
    pub fn strip(&mut self, ui: &mut Ui, ready: bool, more: f32, f: impl FnOnce(&mut Ui)) -> bool {
        let loud = self.loud;
        let did = self.show(ui, |ui| ui.hold("strip", node::Strip { ready, loud, more, ..Default::default() }, f).response.set());
        if let Some(d) = did {
            self.did(d);
        }
        did.is_some()
    }

    /// A file that is heard while it plays, from the moment `from` on, as long as what shows it is in sight.
    pub fn sound(&self, ui: &mut Ui, file: impl Into<String>, from: f64) {
        ui.put("sound", node::Sound { file: file.into(), from, loud: self.loud });
    }
}

/// A film made of pictures, in all the room there is.
pub fn film(ui: &mut Ui, f: Film) -> Response {
    ui.put("film", f)
}

/// A text whose links can be clicked. Returns the one that was.
pub fn reader(ui: &mut Ui, r: Reader) -> Option<usize> {
    ui.put("reader", r).set()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_where_it_was_left() {
        let mut p = Player::new(60.0);
        p.go(70.0);
        assert_eq!((p.at(), p.is_on(), p.left()), (60.0, false, None));
        p.play(true);
        assert!(p.is_on() && p.at() < 1.0 && p.left().unwrap() > 58.0);
        p.did(Played::Speed(2.0));
        p.go(30.0);
        p.set(50.0, vec![(40.0, 45.0)]);
        assert!(p.at() >= 30.0 && p.at() < 31.0 && p.left().unwrap() < 7.6);
        p.play(false);
        let at = p.at();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(p.at(), at);
    }
}
