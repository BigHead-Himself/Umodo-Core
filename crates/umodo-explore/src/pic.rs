//! A picture or a film of a thing, as a part of what describes it. A click chooses another one out of those that the index knows,
//! and one can be dropped on it too. A film moves, without a sound, while the mouse is over it.

use crate::pictures::{self, Pictures};
use egui::{Align2, Color32, ColorImage, Context, Id, Rect, Response, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};
use mediacore::Player;
use metalcore::widgets::{Field, Tips, flow, pop, show};
use metalcore::{Btn, icons, th};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use umodo_host::{Carry, Cx};

/// What it is about.
#[derive(Clone, Copy, Default)]
pub struct Pic<'a> {
    /// Its file, or where that is from the user's folder on: "assets/mofoods/pictures/Soup.jpg". "": there is none yet.
    pub file: &'a str,
    /// What stands in its place until then.
    pub icon: &'a str,
    pub text: &'a str,
    /// 0: as wide as there is room.
    pub wide: f32,
    /// It is never higher than that. 0: as high as it is wide.
    pub high: f32,
    /// It may be a film too.
    pub films: bool,
    /// It is only looked at, and a film goes on and on.
    pub still: bool,
}

/// What is remembered of it from one picture to the next.
#[derive(Default)]
pub struct Kept {
    /// What was said of its file, and where that is.
    at: Option<(String, PathBuf)>,
    film: Option<Film>,
    picks: Option<Picks>,
}

struct Film {
    file: PathBuf,
    player: Player,
    picture: Option<TextureHandle>,
    room: (u32, u32),
    plays: bool,
}

/// One of those that can be chosen.
struct One {
    path: String,
    name: String,
}

/// Another one is being chosen.
#[derive(Default)]
struct Picks {
    text: String,
    /// What was searched for last.
    asked: Option<String>,
    all: Vec<One>,
    hears: Option<Receiver<Result<Value, String>>>,
    wrong: String,
}

/// So many can be chosen at a time: who wants another one says more about it.
const MOST: usize = 60;
/// Where they are looked for as long as nobody has said what they are called.
const PLACES: [&str; 4] = ["pictures:/", "videos:/", "downloads:/", "desktop:/"];

impl Picks {
    /// Starts a search if something else is looked for than the last time, and takes what it has found.
    fn look(&mut self, cx: &Cx, ctx: &Context, films: bool) {
        if let Some(h) = &self.hears {
            match h.try_recv() {
                Ok(Ok(v)) => {
                    let of = |r: &Value| Some(One { path: r["file"].as_str()?.to_string(), name: r["infos"]["title"].as_str().unwrap_or("").to_string() });
                    self.all = v["rows"].as_array().into_iter().flatten().filter_map(of).collect();
                    (self.hears, self.wrong) = (None, String::new());
                }
                Ok(Err(e)) => (self.hears, self.wrong, self.all) = (None, e, vec![]),
                Err(TryRecvError::Disconnected) => self.hears = None,
                Err(TryRecvError::Empty) => return ctx.request_repaint_after_secs(0.05),
            }
        }
        let text = self.text.trim().trim_matches('"').to_string();
        if self.asked.as_ref() == Some(&text) {
            return;
        }
        // The path of one.
        if Path::new(&text).is_file() && can(&text, films) {
            self.all = vec![One { name: name_of(&text), path: text.clone() }];
            self.asked = Some(text);
            return;
        }
        let kinds = format!("<ext:{}{}>", pictures::PICTURES.join(";"), if films && mediacore::can() { " | @video" } else { "" });
        let places: &[&str] = if text.is_empty() { &PLACES } else { &[] };
        let with = json!({ "find": format!("{kinds} {text}"), "sort": "modified desc", "in": places, "most": MOST });
        let (to, hears) = channel();
        let (services, waker) = (cx.services.clone(), cx.waker.clone());
        std::thread::spawn(move || {
            let _ = to.send(services.call("item.find", with));
            waker.wake();
        });
        (self.asked, self.hears) = (Some(text), Some(hears));
        ctx.request_repaint_after_secs(0.05);
    }
}

/// Whether it can stand for a thing.
pub fn can(path: &str, films: bool) -> bool {
    pictures::has(path) || films && pictures::is_film(path)
}

fn name_of(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

impl Pic<'_> {
    /// What it answers: the file that it is to have from now on, or "" if it is to have none.
    pub fn show(self, ui: &mut Ui, id: u64, cx: &mut Cx, pics: &mut Pictures, k: &mut Kept) -> (Response, Option<String>) {
        let t = th(ui);
        if k.at.as_ref().is_none_or(|a| a.0 != self.file) {
            k.at = Some((self.file.to_string(), whole(cx, self.file)));
            k.film = None;
        }
        let at = k.at.as_ref().map(|a| a.1.clone()).filter(|_| !self.file.is_empty());
        let path = at.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let wide = ui.available_width().min(if self.wide > 0.0 { self.wide } else { f32::INFINITY }).max(40.0);
        let most = if self.high > 0.0 { self.high } else { wide };
        let shape = if path.is_empty() { None } else { pics.shape(ui.ctx(), &path) };
        let high = match shape {
            Some(s) => (wide / s).min(most),
            // As long as nobody knows its shape, and where there is none.
            None if path.is_empty() => 64.0f32.min(most),
            None => (wide * 0.56).min(most),
        };
        let (r, resp) = ui.allocate_exact_size(vec2(wide, high), if self.still { Sense::hover() } else { Sense::click() });
        let film = pictures::is_film(&path);
        let plays = film && (self.still || resp.hovered()) && ui.is_rect_visible(r);
        if plays {
            self.play(ui, &path, r, k);
        } else if k.film.is_some() {
            k.film = None;
        }
        if ui.is_rect_visible(r) {
            let tx = k.film.as_ref().and_then(|f| f.picture.clone()).or_else(|| if path.is_empty() { None } else { pics.get(ui.ctx(), &path, r.width().max(r.height())) });
            let p = ui.painter();
            if tx.is_none() || shape.is_none() || !self.still {
                p.rect_filled(r, t.round_small(), t.c.inset);
            }
            let gone = !path.is_empty() && tx.is_none() && pics.is_none(&path);
            match &tx {
                Some(tx) => {
                    let s = tx.size_vec2();
                    let q = Rect::from_center_size(r.center(), s * (r.width() / s.x).min(r.height() / s.y));
                    p.image(tx.id(), q, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    if film && !plays && !self.still {
                        icons::paint(p, r.left_bottom() + vec2(14.0, -14.0), "play", 14.0, Color32::WHITE);
                    }
                }
                None if gone || path.is_empty() => {
                    let (icon, text) = if gone { ("image-off", "It is gone, or can't be shown") } else { (self.icon, self.text) };
                    icons::beside(p, r.center(), Align2::CENTER_CENTER, icon, text, t.size.text, if resp.hovered() { t.c.text_2 } else { t.c.muted });
                }
                None => {}
            }
            if resp.hovered() && !self.still {
                p.rect_stroke(r, t.round_small(), egui::Stroke::new(1.0, t.c.border_strong), egui::StrokeKind::Inside);
            }
        }
        if self.still {
            return (resp, None);
        }
        let (mut new, mut copied) = (None, false);
        let kinds = ["files", "items"];
        let fits = |l: &umodo_host::Load| l.items.first().is_some_and(|p| can(p, self.films));
        if cx.over(&resp, &kinds).is_some_and(fits) {
            pop::outline(ui, r, t.c.accent);
        }
        if let Some(l) = cx.dropped(&resp, &kinds).filter(fits) {
            new = l.items.into_iter().next();
        }
        if resp.clicked() && k.picks.is_none() {
            k.picks = Some(Picks::default());
        }
        if let Some(mut picks) = k.picks.take() {
            match self.pick(ui, id, cx, pics, &mut picks, r) {
                Picked::Waits => k.picks = Some(picks),
                Picked::Left => {}
                Picked::None => return (resp, Some(String::new())),
                Picked::One(p) => new = Some(p),
                Picked::Copied(p) => (new, copied) = (Some(p), true),
            }
        }
        let Some(p) = new else { return (resp, None) };
        let kept = cx.call("keep-picture", json!({ "path": p }));
        if copied {
            let _ = std::fs::remove_file(&p);
        }
        match kept {
            Ok(v) => (resp, v.as_str().map(String::from)),
            Err(e) => {
                cx.toast("triangle-alert", e);
                (resp, None)
            }
        }
    }

    /// The film goes on, from its beginning again when it is over.
    fn play(&self, ui: &Ui, path: &str, r: Rect, k: &mut Kept) {
        let file = PathBuf::from(path);
        if k.film.as_ref().is_none_or(|f| f.file != file) {
            let c = ui.ctx().clone();
            let player = Player::open(&file, move || c.request_repaint());
            player.loud(0.0);
            player.again(true);
            k.film = Some(Film { file, player, picture: None, room: (0, 0), plays: false });
        }
        let Some(f) = &mut k.film else { return };
        let z = ui.ctx().pixels_per_point();
        let room = ((r.width() * z).round().clamp(16.0, 1600.0) as u32, (r.height() * z).round().clamp(16.0, 1600.0) as u32);
        if f.room != room {
            f.player.room(room.0, room.1);
            f.room = room;
        }
        let s = f.player.state();
        // It stops by itself if nobody has looked at it for a while.
        if s.ready && !s.playing && (!f.plays || s.at + 0.1 < s.long) {
            f.player.play(true);
            f.plays = true;
        }
        if let Some(i) = f.player.frame() {
            let i = ColorImage::from_rgba_premultiplied([i.wide, i.high], &i.rgba);
            match &mut f.picture {
                Some(t) => t.set(i, TextureOptions::LINEAR),
                None => f.picture = Some(ui.ctx().load_texture("film", i, TextureOptions::LINEAR)),
            }
        }
    }

    fn pick(&self, ui: &Ui, id: u64, cx: &mut Cx, pics: &mut Pictures, k: &mut Picks, by: Rect) -> Picked {
        k.look(cx, ui.ctx(), self.films);
        let t = th(ui);
        let mut did = Picked::Waits;
        let what = if self.films { "picture or film" } else { "picture" };
        let p = pop::Pop::quick((id, "pic")).at(by.left_bottom() + vec2(0.0, 4.0)).wide(428.0).show(ui.ctx(), |ui| {
            let w = ui.available_width();
            let typed = Field::new(&mut k.text).id(Id::unique((id, "pic-find"))).icon("search").faint("Search, or type a path").wide(w).focus(true).show(ui);
            if typed.entered && let Some(o) = k.all.first().filter(|_| k.hears.is_none()) {
                did = Picked::One(o.path.clone());
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(Btn::new("From the clipboard").icon("clipboard-paste").tip("The picture that was copied last")).clicked() {
                    did = clip(cx);
                }
                if !self.file.is_empty() && ui.add(Btn::new("None").icon("image-off").tip("Without a picture")).clicked() {
                    did = Picked::None;
                }
            });
            ui.add_space(4.0);
            ui.allocate_ui(vec2(w, 312.0), |ui| {
                ui.set_min_height(312.0);
                if k.all.is_empty() {
                    if k.hears.is_some() {
                        ui.vertical_centered(|ui| show::waits(ui, 24.0));
                    } else if !k.wrong.is_empty() {
                        show::nothing(ui, "triangle-alert", "Nothing can be searched now", &k.wrong);
                    } else {
                        show::nothing(ui, "image", &format!("No {what} here"), if k.text.trim().is_empty() { "Type what it is called to search everywhere." } else { "Nothing is called that." });
                    }
                    return;
                }
                flow::scroll_y(ui, "pics", |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let side = ((ui.available_width() - 18.0) / 4.0).floor();
                    for line in k.all.chunks(4) {
                        ui.horizontal(|ui| {
                            for o in line {
                                if one(ui, pics, o, side) {
                                    did = Picked::One(o.path.clone());
                                }
                            }
                        });
                    }
                    if k.all.len() >= MOST {
                        ui.colored_label(t.c.muted, "Type more of its name to see others.");
                    }
                });
            });
        });
        if p.ended.is_some() && matches!(did, Picked::Waits) { Picked::Left } else { did }
    }
}

enum Picked {
    Waits,
    Left,
    None,
    One(String),
    /// A file that only was made for this.
    Copied(String),
}

/// One of them, to be clicked, with its name below it.
fn one(ui: &mut Ui, pics: &mut Pictures, o: &One, side: f32) -> bool {
    let t = th(ui);
    let g = {
        let mut job = egui::text::LayoutJob::simple_singleline(o.name.clone(), t.small(), t.c.text_2);
        job.wrap = egui::text::TextWrapping::truncate_at_width(side - 4.0);
        ui.painter().layout_job(job)
    };
    let name = g.size().y + 4.0;
    let (all, resp) = ui.allocate_exact_size(vec2(side, side * 0.72 + name), Sense::click());
    if !ui.is_rect_visible(all) {
        return false;
    }
    let r = Rect::from_min_max(all.min, all.max - vec2(0.0, name));
    let p = ui.painter();
    p.rect_filled(all, t.round_small(), if resp.hovered() { t.c.row_hover } else { t.c.inset });
    p.galley(pos2(all.center().x - g.size().x / 2.0, r.max.y + 1.0), g, t.c.text_2);
    let film = pictures::is_film(&o.path);
    match pics.get(ui.ctx(), &o.path, side) {
        Some(tx) => {
            let s = tx.size_vec2();
            let room = r.shrink(3.0);
            p.image(tx.id(), Rect::from_center_size(r.center(), s * (room.width() / s.x).min(room.height() / s.y)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            if film {
                icons::paint(p, r.left_bottom() + vec2(11.0, -11.0), "play", 12.0, Color32::WHITE);
            }
        }
        None => icons::paint(p, r.center(), if pics.is_none(&o.path) { "image-off" } else if film { "film" } else { "image" }, 20.0, t.c.muted),
    }
    if resp.hovered() {
        p.rect_stroke(all, t.round_small(), egui::Stroke::new(1.0, t.c.accent), egui::StrokeKind::Inside);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &o.name));
    resp.tip(format!("**{}**\n{}", o.name, o.path)).clicked()
}

/// The picture on the clipboard, as a file.
fn clip(cx: &mut Cx) -> Picked {
    let to = std::env::temp_dir().join(format!("Picture {}.png", cx.now().at / 1_000_000));
    match cx.call("clip-picture", json!({ "to": to })) {
        Ok(Value::Bool(true)) => Picked::Copied(to.to_string_lossy().into_owned()),
        Ok(_) => {
            cx.toast("clipboard", "There is no picture on the clipboard");
            Picked::Waits
        }
        Err(e) => {
            cx.toast("triangle-alert", e);
            Picked::Waits
        }
    }
}

/// Where a file is that may be said from the user's folder on.
pub fn whole(cx: &Cx, file: &str) -> PathBuf {
    let p = PathBuf::from(file);
    if file.is_empty() || p.is_absolute() {
        return p;
    }
    let stuff = cx.call("folder", json!({ "of": "stuff" })).ok().and_then(|v| v.as_str().map(PathBuf::from));
    stuff.map_or(p, |s| s.join(file))
}
