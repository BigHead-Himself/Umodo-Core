//! Sounds and films in the preview.

use crate::explorer::Explorer;
use umodo_sdk::explore::Item;
use egui::{Color32, ColorImage, Id, Rect, Response, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};
use mediacore::{Player, State};
use metalcore::{Played, Plays, icons, th, transport};
use std::path::PathBuf;
use std::rc::Rc;
use umodo_host::Cx;

/// The file of a thing that can be played, if it is one.
pub type Sounds = Rc<dyn Fn(&Item) -> Option<PathBuf>>;

/// The thing that is open to be played.
pub(crate) struct Open {
    id: String,
    /// Since when it is looked at.
    since: f64,
    player: Option<Player>,
    state: State,
    picture: Option<TextureHandle>,
    /// How much room its pictures had, and when.
    room: (u32, u32, f64),
}

/// How things are played: it stays from one to the next.
pub(crate) struct Way {
    speed: f64,
    loud: f64,
    again: bool,
}

impl Default for Way {
    fn default() -> Way {
        Way { speed: 1.0, loud: 1.0, again: false }
    }
}

/// How long something is looked at before it is opened, in seconds: whoever walks through a folder doesn't want all of it.
const PAUSE: f64 = 0.15;

impl Explorer {
    /// A sound or a film is looked at: it is opened, and what its strip shows. None: it is nothing of the kind.
    pub(crate) fn plays(&mut self, ui: &Ui, cx: &mut Cx, i: &Item) -> Option<Plays> {
        let Some(file) = mediacore::can().then(|| self.sounds.as_ref().and_then(|f| f(i))).flatten() else {
            self.open = None;
            return None;
        };
        let now = ui.input(|i| i.time);
        if self.open.as_ref().is_none_or(|o| o.id != i.id) {
            self.open = Some(Open { id: i.id.clone(), since: now, player: None, state: State::default(), picture: None, room: (0, 0, now) });
        }
        let o = self.open.as_mut().unwrap();
        match &o.player {
            None if now - o.since < PAUSE => ui.ctx().request_repaint_after_secs((PAUSE - (now - o.since)) as f32),
            None => {
                let w = cx.waker.clone();
                let p = Player::open(&file, move || w.wake());
                p.loud(self.way.loud);
                p.speed(self.way.speed);
                p.again(self.way.again);
                o.player = Some(p);
            }
            Some(p) => {
                o.state = p.state();
                if let Some(f) = p.frame() {
                    let image = ColorImage::from_rgba_premultiplied([f.wide, f.high], &f.rgba);
                    match &mut o.picture {
                        Some(t) => t.set(image, TextureOptions::LINEAR),
                        None => o.picture = Some(ui.ctx().load_texture("film", image, TextureOptions::LINEAR)),
                    }
                }
            }
        }
        let s = &o.state;
        cx.context("explorer:plays");
        if s.playing {
            cx.context("core:playing");
        }
        Some(Plays { ready: s.ready && s.wrong.is_none(), playing: s.playing, at: s.at, long: s.long, speed: self.way.speed, again: self.way.again, loud: self.way.loud, marks: vec![] })
    }

    /// Does what somebody did on the strip.
    pub(crate) fn played(&mut self, did: Vec<Played>) {
        let Some(p) = self.open.as_ref().and_then(|o| o.player.as_ref()) else { return };
        for d in did {
            match d {
                Played::Play(on) => p.play(on),
                Played::Go(at) => p.go(at),
                Played::Speed(x) => {
                    self.way.speed = x;
                    p.speed(x);
                }
                Played::Again(on) => {
                    self.way.again = on;
                    p.again(on);
                }
                Played::Loud(v) => {
                    self.way.loud = v;
                    p.loud(v);
                }
            }
        }
    }

    /// The hotkeys of the strip.
    pub(crate) fn play_key(&mut self, name: &str) {
        let Some(o) = &self.open else { return };
        let p = Plays { at: o.state.at, long: o.state.long, ..Default::default() };
        let d = match name {
            "play" => Played::Play(!o.state.playing),
            "play-back" => Played::Go(p.stepped(-1.0)),
            "play-on" => Played::Go(p.stepped(1.0)),
            _ => Played::Again(!self.way.again),
        };
        self.played(vec![d]);
    }

    /// The film, or what stands for the sound, in its place. A click plays or stops it.
    pub(crate) fn stage(&mut self, ui: &mut Ui, r: Rect, i: &Item, p: &Plays) -> Response {
        let t = th(ui);
        let resp = ui.interact(r, Id::unique(("stage", ui.scope_id(), &i.id)), Sense::click());
        let c = i.hue.map_or(t.c.text_2, |h| t.hue(h));
        let now = ui.input(|i| i.time);
        let k = ui.ctx().pixels_per_point();
        let o = self.open.as_mut().unwrap();
        // It can be shown in two places at once: the larger one counts.
        let room = ((r.width() * k).round().clamp(16.0, 1600.0) as u32, (r.height() * k).round().clamp(16.0, 1600.0) as u32);
        if room.0 > o.room.0 || room.1 > o.room.1 || now - o.room.2 > 0.5 {
            if room != (o.room.0, o.room.1) && let Some(p) = &o.player {
                p.room(room.0, room.1);
                o.room = (room.0, room.1, now);
            }
        } else if room == (o.room.0, o.room.1) {
            o.room.2 = now;
        }
        let film = o.picture.as_ref().map(|t| (t.id(), t.size_vec2()));
        let wrong = o.state.wrong.clone();
        let icon = (r.height() * 0.5).min(r.width() * 0.4).clamp(30.0, 110.0);
        match film {
            Some((id, s)) => {
                let s = s * (r.width() / s.x).min(r.height() / s.y);
                ui.painter().image(id, Rect::from_center_size(r.center(), s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => self.picture(ui, r, i, c, icon),
        }
        if let Some(w) = wrong {
            let g = metalcore::draw::line(ui, &w, t.small(), t.c.text_2, r.width() - 24.0);
            let q = Rect::from_center_size(pos2(r.center().x, r.max.y - g.size().y), g.size() + vec2(16.0, 6.0));
            ui.painter().rect_filled(q, t.round_small(), t.c.inset);
            metalcore::draw::put(ui.painter(), q.with_min_x(q.min.x + 8.0), g, t.c.text_2);
        } else if film.is_some() && p.ready && !p.playing {
            // It says that it can be played.
            let size = (r.width().min(r.height()) * 0.16).clamp(18.0, 34.0);
            ui.painter().circle_filled(r.center(), size, Color32::from_black_alpha(if resp.hovered() { 190 } else { 130 }));
            icons::paint(ui.painter(), r.center() + vec2(size * 0.06, 0.0), "play", size, Color32::WHITE);
        }
        if resp.clicked() && p.ready {
            self.played(vec![Played::Play(!p.playing)]);
        }
        resp
    }
}

/// The strip under what plays.
pub(crate) fn strip(ui: &mut Ui, p: &Plays) -> Vec<Played> {
    transport::strip(ui, p)
}
