//! What plays: it goes on here by itself, and the app only hears what somebody does with it.

use crate::draw::Draw;
use egui::{Response, Ui};
use mediacore::Player;
use metalcore::widgets::transport::{self, Plays};
use serde_json::json;
use std::path::Path;
use std::time::Instant;
use umodo_explore::film::Film;
use umodo_explore::pic::Pic;
use umodo_explore::reader::{Part, reader};
use umodo_sdk::node::{self, Did, Node, Played, Playing};

/// What plays, as it is in this picture.
#[derive(Clone)]
pub(crate) struct Now {
    said: Playing,
    at: f64,
    on: bool,
}

impl Now {
    /// `since`: how many seconds ago it was said.
    pub fn new(p: &Playing, since: f64) -> Now {
        Now { at: p.after(since), on: p.goes(since), said: p.clone() }
    }
}

/// A file that is open to be heard.
pub(crate) struct Heard {
    file: String,
    player: Player,
    /// What it was told last, and when.
    told: Option<(Playing, f64, bool, Instant)>,
}

/// How long a file gets to begin, in seconds, before it is told once more.
const AGAIN: f64 = 1.0;

impl Draw<'_> {
    /// Where the head of lanes is. What they show goes on with it, and goes where it leaps to.
    pub(super) fn head(&mut self, ui: &Ui, id: u64, view: &mut (f64, f64), all: [f64; 2]) -> Option<f64> {
        const SECOND: f64 = 1e6;
        let p = self.play.as_ref()?;
        let head = p.at * SECOND;
        let long = view.1 - view.0;
        let was = self.k.heads.insert(id, head);
        let to = |from: f64| { let from = from.min(all[1] - long).max(all[0]); (from, from + long) };
        if let Some(was) = was && was != head {
            let (seen, near) = ((view.0..=view.1).contains(&was), (0.0..SECOND * 2.0 * p.said.speed.max(1.0)).contains(&(head - was)));
            if p.on && near {
                // As long as somebody looks at it. Who has gone somewhere else stays there.
                if seen && head > view.1 - long * 0.05 && view.1 < all[1] {
                    *view = to(head - long * 0.2);
                }
            } else if !(view.0..=view.1).contains(&head) {
                *view = to(head - long / 2.0);
            }
        }
        if p.on {
            // When it is a point further on.
            let point = long / SECOND / ui.available_width().max(1.0) as f64 / p.said.speed.max(0.01);
            ui.ctx().request_repaint_after_secs(point.clamp(0.0, 0.5) as f32);
        }
        Some(head)
    }

    pub(super) fn strip(&mut self, ui: &mut Ui, n: &Node, x: &node::Strip) {
        let Some(p) = self.play.clone() else { return };
        let mut s = Plays { ready: x.ready, playing: p.on, at: p.at, long: p.said.long, speed: p.said.speed, again: p.said.again, loud: x.loud, marks: x.marks.clone() };
        // What somebody has just done there, before the app has answered to it.
        match self.now(n.id, &None::<Played>) {
            Some(Played::Play(on)) => s.playing = on,
            Some(Played::Go(at)) => s.at = at,
            Some(Played::Speed(v)) => s.speed = v,
            Some(Played::Again(on)) => s.again = on,
            Some(Played::Loud(v)) => s.loud = v,
            _ => {}
        }
        for d in transport::strip_with(ui, &s, x.more, |ui| self.inside(ui, &n.inside)) {
            let d = match d {
                transport::Played::Play(on) => Played::Play(on),
                transport::Played::Go(at) => Played::Go(at),
                transport::Played::Speed(v) => Played::Speed(v),
                transport::Played::Again(on) => Played::Again(on),
                transport::Played::Loud(v) => Played::Loud(v),
            };
            self.set(n.id, json!(d));
        }
        if p.on {
            let point = p.said.long / ui.available_width().max(1.0) as f64 / p.said.speed.max(0.01);
            ui.ctx().request_repaint_after_secs(point.clamp(0.0, 0.25) as f32);
        }
    }

    pub(super) fn film(&mut self, ui: &mut Ui, x: &node::Film) -> Response {
        let (at, on) = self.play.as_ref().map_or((0.0, false), |p| (p.at, p.on));
        let pics = self.finds.pictures.clone();
        Film { pictures: &x.pictures, points: &x.points, says: &x.says, at, on, none: (&x.icon, &x.text) }.show(ui, &mut pics.borrow_mut())
    }

    pub(crate) fn pic(&mut self, ui: &mut Ui, id: u64, x: &node::Pic) -> Response {
        let file = self.now(id, &x.file);
        let pics = self.finds.pictures.clone();
        let p = Pic { file: &file, icon: &x.icon, text: &x.text, wide: x.wide, high: x.high, films: x.films, still: x.still };
        let (r, new) = p.show(ui, id, self.cx, &mut pics.borrow_mut(), self.k.pics.entry(id).or_default());
        if let Some(f) = new {
            self.set(id, json!(f));
        }
        r
    }

    pub(super) fn reader(&mut self, ui: &mut Ui, id: u64, x: &node::Reader) {
        let at = self.play.as_ref().map(|p| p.at);
        let near = |l: &node::Link| at.zip(l.at).filter(|(now, at)| *at <= *now && (x.stays <= 0.0 || now - at < x.stays)).map(|p| p.1);
        // The last one that was come to. Of several for the same moment, the first.
        let lit = x.links.iter().enumerate().filter_map(|(n, l)| Some((near(l)?, n))).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1))).map(|l| l.1);
        let parts: Vec<Part> = x.links.iter().map(|l| Part { line: l.line, of: l.from..l.to, tip: &l.tip }).collect();
        let pics = self.finds.pictures.clone();
        if let Some(k) = reader(ui, &mut pics.borrow_mut(), &x.text, Path::new(&x.folder), &parts, lit) {
            self.did.push((id, Did::set(json!(k))));
        }
        if self.play.as_ref().is_some_and(|p| p.on) && x.links.iter().any(|l| l.at.is_some()) {
            ui.ctx().request_repaint_after_secs(0.1);
        }
    }

    pub(super) fn sound(&mut self, ui: &Ui, id: u64, x: &node::Sound) {
        let Some(p) = self.play.clone().filter(|_| mediacore::can() && !x.file.is_empty()) else { return };
        // Where it is in the file: what is leapt over isn't in there.
        let at = p.at - x.from - p.said.skipped(x.from, p.at);
        let on = p.on && at >= 0.0;
        if self.k.sounds.get(&id).is_none_or(|h| h.file != x.file) {
            if !on {
                return;
            }
            let c = ui.ctx().clone();
            self.k.sounds.insert(id, Heard { file: x.file.clone(), player: Player::open(Path::new(&x.file), move || c.request_repaint()), told: None });
        }
        let h = self.k.sounds.get_mut(&id).expect("a file that was just opened");
        let s = h.player.state();
        let said = (p.said.clone(), x.loud, on);
        let same = h.told.as_ref().is_some_and(|t| (&t.0, t.1, t.2) == (&said.0, said.1, said.2));
        // It stops by itself when nobody has looked for a while.
        let stopped = on && s.ready && !s.playing && at < s.long && h.told.as_ref().is_some_and(|t| t.3.elapsed().as_secs_f64() > AGAIN);
        if same && !stopped {
            return;
        }
        if on {
            h.player.speed(p.said.speed);
            h.player.loud(x.loud);
            h.player.go(at);
        }
        h.player.play(on);
        h.told = Some((said.0, said.1, said.2, Instant::now()));
    }
}
