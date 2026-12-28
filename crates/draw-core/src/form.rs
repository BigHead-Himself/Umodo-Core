//! Between a drawdoo as programs work with it (`model`) and as its file says it (`draw/1`, Umodo's file format,
//! `umodo_formats::types::draw`): the ids of objects, colours, and what a point has of its own.
//!
//! What this crate doesn't know of stays in the file. And what means the same as before is left as it was written, such
//! as a colour that is called by its name in the theme.

use crate::model::{Born, DEFAULT_COLOR, Handles, Id, Ids, Kind, Monitor, Object, On, PicMode, Picture, Point, Space, auto_name, auto_number};
use std::collections::HashMap;
use umodo_formats::ids;
use umodo_formats::time::{read_utc, utc_text};
use umodo_formats::types::common::{Color, Link, Target};
use umodo_formats::types::draw as f;

/// How thick a line is if nothing says so.
const WIDTH: f64 = 2.0;

fn round(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    // Adding 0 makes 0 of -0.
    (x * k).round() / k + 0.0
}

fn pair(p: [f64; 2], digits: i32) -> [f64; 2] {
    p.map(|x| round(x, digits))
}

/// Unix ms as the files say it: "2026-12-26T09:12:03.25Z".
pub fn time_text(ms: i64) -> String {
    utc_text(ms * 1000)
}

pub fn read_time(text: &str) -> Option<i64> {
    read_utc(text).map(|us| us.div_euclid(1000))
}

// ------------------------------------------------------------------------------------------------------- colours

/// Hue 0-360, saturation, value and alpha 0-100, as red, green, blue and alpha.
pub fn rgba([h, s, v, a]: [f64; 4]) -> [u8; 4] {
    let (s, v) = (s.clamp(0.0, 100.0) / 100.0, v.clamp(0.0, 100.0) / 100.0);
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let byte = |x: f64| ((x + v - c) * 255.0).round().clamp(0.0, 255.0) as u8;
    [byte(r), byte(g), byte(b), (a.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8]
}

/// The colour as hue, saturation, value and alpha: of all that give the very same colour, one with round numbers.
pub fn hsva(want: [u8; 4]) -> [f64; 4] {
    let [r, g, b, a] = want.map(|x| x as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let c = max - min;
    let h = match () {
        _ if c == 0.0 => 0.0,
        _ if max == r => 60.0 * ((g - b) / c).rem_euclid(6.0),
        _ if max == g => 60.0 * ((b - r) / c + 2.0),
        _ => 60.0 * ((r - g) / c + 4.0),
    };
    let exact = [h, if max == 0.0 { 0.0 } else { c / max * 100.0 }, max * 100.0, a * 100.0];
    let near = |digits: i32| {
        let mut c = exact.map(|x| round(x, digits));
        c[0] %= 360.0;
        c
    };
    // Each part by itself would do too, but the numbers that people set are nearly always whole.
    let [_, _, _, alpha] = (0..4).map(near).find(|c| rgba(*c)[3] == want[3]).unwrap_or(exact);
    let [h, s, v, _] = (0..4).map(near).find(|c| rgba(*c)[..3] == want[..3]).unwrap_or(exact);
    [h, s, v, alpha]
}

/// "#ff8800", and "#ff880080" for one that is half see-through.
pub fn color_text(c: [f64; 4]) -> String {
    let [r, g, b, a] = rgba(c);
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// None: a colour of the theme, called by its name, which this crate doesn't know.
pub fn read_color(text: &str) -> Option<[f64; 4]> {
    let hex = text.strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let at = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match hex.len() {
        6 => Some(hsva([at(0)?, at(2)?, at(4)?, 255])),
        8 => Some(hsva([at(0)?, at(2)?, at(4)?, at(6)?])),
        _ => None,
    }
}

/// The colour as text; as it was, if that means the same.
fn put_color(old: &Option<Color>, now: Option<[f64; 4]>) -> Option<Color> {
    let same = |c: &Color| match (read_color(&c.0), now) {
        (Some(c), Some(now)) => rgba(c) == rgba(now),
        // One of the theme is shown in the usual colour until somebody changes it.
        (None, now) => now.is_none_or(|n| n == DEFAULT_COLOR),
        _ => false,
    };
    old.clone().filter(same).or_else(|| now.map(|c| Color(color_text(c))))
}

/// What an object looks like, in words and numbers, for readers that can't draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    /// "a red arrow from the lower left to the upper right".
    pub like: String,
    /// Left, top, width, height.
    pub area: [f64; 4],
    /// The length of its line.
    pub length: Option<f64>,
    pub on: Option<OnPicture>,
}

/// The picture that an object was drawn on, and where on it, in pixels of the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct OnPicture {
    pub picture: Id,
    /// Left, top, width, height.
    pub area: [f64; 4],
    pub points: Vec<[f64; 2]>,
}

pub fn put_looks(l: &Looks, name: impl Fn(Id) -> Option<String>) -> f::LooksLike {
    let area = |a: [f64; 4]| a.map(|x| round(x, 1));
    let on = l.on.as_ref().and_then(|o| Some((name(o.picture)?, o)));
    f::LooksLike {
        like: Some(l.like.clone()).filter(|l| !l.is_empty()),
        area: Some(area(l.area)),
        length: l.length.map(|x| round(x, 1)),
        on_area: on.as_ref().map(|o| area(o.1.area)),
        // Those of a free-hand line say no more than the area.
        on_points: on.as_ref().filter(|o| o.1.points.len() <= 8).map_or(vec![], |o| o.1.points.iter().map(|p| pair(*p, 1)).collect()),
        on: on.map(|o| o.0),
    }
}

// --------------------------------------------------------------------------------------------------------- names

/// Which object of the file is which one here: in the file they are called by ids that no two devices give twice
/// ("k3f9x"), here by numbers.
#[derive(Clone, Debug, Default)]
pub struct Names {
    ids: HashMap<String, Id>,
    names: HashMap<Id, String>,
    /// The numbers of each object's points, in the order in which the file has them.
    points: HashMap<Id, Vec<Id>>,
}

impl Names {
    pub fn id(&self, name: &str) -> Option<Id> {
        self.ids.get(name).copied()
    }

    pub fn name(&self, id: Id) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// The object called so, by the number in its automatic name if that one is free, or else by the next one.
    pub fn enter(&mut self, name: &str, called: Option<&str>, next: &mut Ids) -> Id {
        if let Some(id) = self.id(name) {
            return id;
        }
        let id = called.and_then(auto_number).filter(|n| *n > 0 && !self.names.contains_key(n)).unwrap_or(next.next_object);
        next.next_object = next.next_object.max(id + 1);
        self.ids.insert(name.into(), id);
        self.names.insert(id, name.into());
        id
    }

    /// What this object is called in the file; a new name if it is new.
    pub fn give(&mut self, id: Id) -> &str {
        if !self.names.contains_key(&id) {
            let name = ids::short(self.names.len(), |n| self.ids.contains_key(n));
            self.ids.insert(name.clone(), id);
            self.names.insert(id, name);
        }
        &self.names[&id]
    }

    pub fn saw_points(&mut self, o: &Object) {
        self.points.insert(o.id, o.points.iter().map(|p| p.id).collect());
    }
}

// ------------------------------------------------------------------------------------------------- from the file

pub fn kind(k: f::Kind) -> Kind {
    match k {
        f::Kind::Free => Kind::Free,
        f::Kind::Point => Kind::Point,
        f::Kind::Line => Kind::Line,
        f::Kind::Arrow => Kind::Arrow,
        f::Kind::Rectangle => Kind::Rectangle,
        f::Kind::Square => Kind::Square,
        f::Kind::Ellipse => Kind::Ellipse,
        f::Kind::Circle => Kind::Circle,
        f::Kind::Triangle => Kind::Triangle,
        f::Kind::Pentagon => Kind::Pentagon,
        f::Kind::Hexagon => Kind::Hexagon,
        f::Kind::Polygon => Kind::Polygon,
        f::Kind::Shape => Kind::Shape,
        f::Kind::Picture => Kind::Picture,
    }
}

fn kind_text(k: Kind) -> f::Kind {
    *f::Kind::ALL.iter().find(|f| kind(**f) == k).expect("the format has all kinds")
}

/// The points of an object, and which pixel of its picture is at each, if it says so.
fn points(list: &[f::Point], width: Option<f64>, curve: Option<f64>, ids: &mut Ids, made: i64, changed: i64) -> (Vec<Point>, Vec<[f64; 2]>) {
    let mut tex = vec![];
    let points: Vec<Point> = list
        .iter()
        .map(|p| {
            let [x, y] = p.at();
            let mut n = Point::new(ids.point(), x, y, width.unwrap_or(WIDTH), curve.unwrap_or(0.0), made);
            n.modified = changed;
            if let f::Point::More(m) = p {
                n.thickness = m.width.unwrap_or(n.thickness);
                n.curvature = m.curve.unwrap_or(n.curvature);
                n.even = m.even;
                n.hidden = m.hidden;
                n.round = m.round.unwrap_or_default();
                if m.turn.is_some() || m.reach.is_some() {
                    n.handles = Some(Handles { turn: m.turn.unwrap_or_default().map(f64::to_radians), len: m.reach.unwrap_or([n.curvature; 2]) });
                }
                tex.extend(m.pixel);
            }
            n
        })
        .collect();
    let all = tex.len() == points.len();
    (points, if all { tex } else { vec![] })
}

/// An object of the file. `made`: when the drawdoo was, for objects that don't say when they were.
pub fn read_object(o: &f::Object, name: &str, names: &mut Names, ids: &mut Ids, made: i64) -> Object {
    let id = names.enter(name, o.name.as_deref(), ids);
    let created = o.made.as_deref().and_then(read_time).unwrap_or(made);
    let modified = o.changed.as_deref().and_then(read_time).unwrap_or(created);
    let mut n = Object::new(id, kind(o.object), created);
    let (points_, tex) = points(&o.points, o.width, o.curve, ids, created, modified);
    let color = |c: &Option<Color>| c.as_ref().and_then(|c| read_color(&c.0));
    n.name = o.name.clone().unwrap_or(auto_name(n.kind, id));
    n.renamed = o.named;
    n.closed = o.closed;
    n.arrow = o.arrow;
    n.color = color(&o.color).unwrap_or(DEFAULT_COLOR);
    n.fill = o.fill.as_ref().map(|c| read_color(&c.0).unwrap_or(DEFAULT_COLOR));
    n.modified = modified;
    n.points = points_;
    n.comments = o.comments.clone();
    n.points_at = o.points_at.clone();
    n.sticky = o.sticky;
    let lock = |l| o.locks.contains(&l);
    match &o.media {
        Some(m) => {
            let mut p = Picture::new(m.file.address().unwrap_or_default().into(), 0, 0);
            [p.w, p.h] = m.size.unwrap_or_default().map(|x| x.max(0.0) as u32);
            (p.lock_aspect, p.lock_scale, p.lock_position, p.lock_rotation) = (lock(f::Lock::Proportions), lock(f::Lock::Size), lock(f::Lock::Place), lock(f::Lock::Turn));
            p.parent_here = o.takes_in;
            p.selectable = !o.untouchable;
            let [turn, s, v] = m.tune.unwrap_or([0.0, 1.0, 1.0]);
            p.hsv = [round(turn / 360.0 + 0.5, 6), s, v];
            p.opacity = round(m.solid.unwrap_or(1.0) * 100.0, 4);
            p.source = m.source.clone();
            p.mode = match m.fill.unwrap_or_default() {
                f::Fill::Stretch => PicMode::Clip,
                f::Fill::Mirror => PicMode::Mirror,
                f::Fill::Edge => PicMode::Edge,
            };
            p.frame = m.frame;
            p.tex = tex;
            n.picture = Some(p);
        }
        None => {
            n.parent_here = o.takes_in;
            n.lock_aspect = lock(f::Lock::Proportions);
        }
    }
    n.born = Some(Box::new(match &o.first {
        Some(b) => Born {
            color: color(&b.color).unwrap_or(n.color),
            fill: color(&b.fill),
            points: if b.points.is_empty() { n.points.clone() } else { points(&b.points, b.width, b.curve, ids, created, created).0 },
        },
        // It is as it was made.
        None => Born { color: n.color, fill: n.fill, points: n.points.clone() },
    }));
    names.saw_points(&n);
    n
}

pub fn read_space(s: &f::Space) -> Space {
    let whole = |a: [f64; 4]| [a[0], a[1], a[0] + a[2], a[1] + a[3]].map(|x| x.round() as i32);
    let ([x, y], [w, h]) = (s.origin.unwrap_or_default(), s.size.unwrap_or_default());
    Space {
        on: match s.on {
            f::On::Screen => On::Screen,
            f::On::Picture => On::Picture,
            f::On::Video => On::Video,
            f::On::Canvas => On::Canvas,
        },
        desktop: whole([x, y, w, h]),
        monitors: s.monitors.iter().map(|m| Monitor { rect: whole(m.area), work: whole(m.free.unwrap_or(m.area)), scale: m.scale.unwrap_or(1.0), primary: m.main }).collect(),
    }
}

// --------------------------------------------------------------------------------------------------- to the file

pub fn put_space(old: &f::Space, s: &Space) -> f::Space {
    if read_space(old) == *s {
        return old.clone();
    }
    let area = |r: [i32; 4]| [r[0], r[1], r[2] - r[0], r[3] - r[1]].map(f64::from);
    let [x, y, w, h] = area(s.desktop);
    f::Space {
        on: match s.on {
            On::Screen => f::On::Screen,
            On::Picture => f::On::Picture,
            On::Video => f::On::Video,
            On::Canvas => f::On::Canvas,
        },
        file: old.file.clone(),
        size: Some([w, h]).filter(|s| *s != [0.0; 2]),
        origin: Some([x, y]).filter(|o| *o != [0.0; 2]),
        monitors: s
            .monitors
            .iter()
            .map(|m| f::Monitor { area: area(m.rect), free: Some(area(m.work)).filter(|_| m.work != m.rect), scale: Some(m.scale).filter(|s| *s != 1.0), main: m.primary })
            .collect(),
    }
}

/// What most of them are; of several, the one that comes first.
fn commonest(all: impl Iterator<Item = f64> + Clone) -> Option<f64> {
    let mut best: Option<(usize, f64)> = None;
    for x in all.clone().take(64) {
        let n = all.clone().filter(|y| *y == x).count();
        if best.is_none_or(|b| n > b.0) {
            best = Some((n, x));
        }
    }
    best.map(|b| b.1)
}

/// The points, and the width and the curve that most of them have. `more`: what the file says about a point beyond what is
/// known here.
fn put_points(all: &[Point], tex: &[[f64; 2]], more: impl Fn(&Point) -> Option<f::PointMore>) -> (Vec<f::Point>, Option<f64>, Option<f64>) {
    let width = commonest(all.iter().map(|p| round(p.thickness, 2)));
    let curve = commonest(all.iter().map(|p| round(p.curvature, 3)));
    let list = all
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let at = pair([p.x, p.y], 2);
            let old = more(p).unwrap_or_default();
            let m = f::PointMore {
                at,
                width: Some(round(p.thickness, 2)).filter(|w| Some(*w) != width),
                curve: Some(round(p.curvature, 3)).filter(|c| Some(*c) != curve),
                round: Some(pair(p.round, 3)).filter(|r| r[0] > 0.0 || r[1] > 0.0),
                even: p.even,
                turn: p.handles.map(|h| pair(h.turn.map(f64::to_degrees), 2)),
                reach: p.handles.map(|h| pair(h.len, 3)),
                pixel: tex.get(i).filter(|_| tex.len() == all.len()).map(|t| pair(*t, 2)),
                hidden: p.hidden,
                id: old.id,
            };
            if m == (f::PointMore { at, ..Default::default() }) { f::Point::At(at) } else { f::Point::More(Box::new(m)) }
        })
        .collect();
    (list, width, curve.filter(|c| *c != 0.0))
}

/// An object as the file says it. `old`: what the file has of it so far. `link`: what is written about its picture's file, so
/// that it is found again.
pub fn put_object(o: &Object, old: Option<&f::Object>, names: &mut Names, link: impl Fn(&str, Option<&Link>) -> Link) -> f::Object {
    let mut n = old.cloned().unwrap_or_default();
    n.id = Some(names.give(o.id).into());
    n.object = kind_text(o.kind);
    n.name = Some(o.name.clone()).filter(|n| !n.is_empty());
    n.named = o.renamed;
    n.closed = o.closed;
    n.arrow = o.arrow;
    n.color = if old.is_some_and(|old| old.color.is_none()) && o.color == DEFAULT_COLOR { None } else { put_color(&n.color, Some(o.color)) };
    n.fill = put_color(&n.fill, o.fill);
    let tex = o.picture.as_ref().map_or(&[][..], |p| &p.tex);
    let was = names.points.get(&o.id);
    let more = |p: &Point| {
        let i = was?.iter().position(|id| *id == p.id)?;
        match old?.points.get(i)? {
            f::Point::More(m) if m.id.is_some() => Some((**m).clone()),
            _ => None,
        }
    };
    (n.points, n.width, n.curve) = put_points(&o.points, tex, more);
    let time = |old: &Option<String>, now: i64| old.clone().filter(|t| read_time(t) == Some(now)).or_else(|| Some(time_text(now)).filter(|_| now != 0));
    // One that says nothing about when it was made isn't made to.
    if old.is_none_or(|old| old.made.is_some()) {
        n.made = time(&n.made, o.created);
    }
    if o.modified != o.created || n.changed.is_some() {
        n.changed = time(&n.changed, o.modified);
    }
    n.r#in = match o.parent {
        Some(p) => Some(names.give(p).into()),
        // An object that isn't there is still what the file says.
        None => n.r#in.filter(|p| names.id(p).is_none()),
    };
    n.comments = o.comments.clone();
    n.points_at = o.points_at.clone();
    n.sticky = o.sticky;
    let mut lock = |l: f::Lock, on: bool| match (n.locks.contains(&l), on) {
        (false, true) => n.locks.push(l),
        (true, false) => n.locks.retain(|x| *x != l),
        _ => {}
    };
    match &o.picture {
        Some(p) => {
            for (l, on) in [(f::Lock::Proportions, p.lock_aspect), (f::Lock::Size, p.lock_scale), (f::Lock::Place, p.lock_position), (f::Lock::Turn, p.lock_rotation)] {
                lock(l, on);
            }
            n.takes_in = p.parent_here;
            n.untouchable = !p.selectable;
            let was = n.media.take();
            n.media = Some(f::Media {
                file: link(&p.file, was.as_ref().map(|m| &m.file)),
                size: Some([p.w as f64, p.h as f64]).filter(|s| *s != [0.0; 2]),
                fill: match p.mode {
                    PicMode::Clip => None,
                    PicMode::Mirror => Some(f::Fill::Mirror),
                    PicMode::Edge => Some(f::Fill::Edge),
                },
                frame: p.frame.map(|f| f.map(|p| pair(p, 2))),
                tune: Some([round((p.hsv[0] - 0.5) * 360.0, 2), round(p.hsv[1], 3), round(p.hsv[2], 3)]).filter(|t| *t != [0.0, 1.0, 1.0]),
                solid: Some(round(p.opacity / 100.0, 4)).filter(|s| *s != 1.0),
                source: p.source.clone(),
                play: was.and_then(|m| m.play),
            });
        }
        None => {
            lock(f::Lock::Proportions, o.lock_aspect);
            n.takes_in = o.parent_here;
            n.media = None;
        }
    }
    // As it was made, if it isn't so any more.
    n.first = o.born.as_deref().and_then(|b| {
        let (points, width, curve) = put_points(&b.points, &[], |_| None);
        let first = f::First { color: Some(Color(color_text(b.color))), fill: b.fill.map(|c| Color(color_text(c))), width, curve, points };
        let (points, width, curve) = put_points(&o.points, &[], |_| None);
        let now = f::First { color: Some(Color(color_text(o.color))), fill: o.fill.map(|c| Color(color_text(c))), width, curve, points };
        let lines = |f: &f::First| (f.width, f.curve, f.points.clone());
        let same = lines(&first) == lines(&now);
        (first != now).then(|| Box::new(if same { f::First { width: None, curve: None, points: vec![], ..first } } else { first }))
    });
    names.saw_points(o);
    n
}

/// What is written about a file that an object shows: where it is from the drawdoo's folder, the space that this path starts
/// from, and a fingerprint, so that it is still found when the drawdoo is moved into another space.
pub fn link_to(address: &str, old: Option<&Link>, space: Option<&str>, print: impl Fn(&str) -> Option<String>) -> Link {
    if let Some(l @ Link::More(t)) = old.filter(|l| l.address() == Some(address)) {
        // The drawdoo is in another space now. If the file came along, it is the one there that is meant.
        let came = t.space_id.as_deref() != space && t.hash.is_some() && space.is_some() && print(address) == t.hash;
        return if came { Link::More(Box::new(Target { space_id: space.map(Into::into), ..(**t).clone() })) } else { l.clone() };
    }
    match print(address) {
        None => Link::At(address.into()),
        Some(hash) => Link::More(Box::new(Target { file: Some(address.into()), space_id: space.map(Into::into), hash: Some(hash), ..Default::default() })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_came_along_is_the_one_that_is_meant() {
        let here = |a: &str| (a == "pictures/a.png").then(|| "blake3:1".to_string());
        let l = link_to("pictures/a.png", None, Some("one"), here);
        let space = |l: &Link| if let Link::More(t) = l { t.space_id.clone() } else { None };
        assert_eq!(space(&l), Some("one".into()));
        assert_eq!(space(&link_to("pictures/a.png", Some(&l), Some("two"), here)), Some("two".into()));
        // It is still in the other one, or another picture is called like it here.
        assert_eq!(space(&link_to("pictures/a.png", Some(&l), Some("two"), |_| None)), Some("one".into()));
        assert_eq!(space(&link_to("pictures/a.png", Some(&l), Some("two"), |_| Some("blake3:2".into()))), Some("one".into()));
    }

    #[test]
    fn colours_come_back() {
        assert_eq!((color_text([30.0, 100.0, 100.0, 100.0]), read_color("#ff8800")), ("#ff8000".into(), Some([32.0, 100.0, 100.0, 100.0])));
        assert_eq!((color_text(DEFAULT_COLOR), read_color("#FFFFFF")), ("#ffffff".into(), Some(DEFAULT_COLOR)));
        assert_eq!((color_text([0.0, 0.0, 0.0, 50.0]), read_color("#00000080")), ("#00000080".into(), Some([0.0, 0.0, 0.0, 50.0])));
        assert_eq!((read_color("accent"), read_color("#ff88"), read_color("#ff88zz"), read_color("#ü8800")), (None, None, None, None));
        // Every colour is the same after it was read, and those that people set in whole numbers nearly always come back as
        // they were.
        let (mut all, mut other) = (0, 0);
        for h in (0..360).step_by(7) {
            for s in (0..=100).step_by(3) {
                for v in (0..=100).step_by(3) {
                    let c = [h as f64, s as f64, v as f64, ((h + s) % 101) as f64];
                    let back = hsva(rgba(c));
                    assert_eq!(rgba(back), rgba(c), "{c:?}");
                    // Dark and pale ones have fewer shades than numbers.
                    if s > 20 && v > 40 {
                        all += 1;
                        other += usize::from(back != c);
                    }
                }
            }
        }
        assert!(other * 5 < all, "{other} of {all}");
        for r in (0..=255u8).step_by(5) {
            for g in (0..=255u8).step_by(3) {
                for b in 0..=255u8 {
                    assert_eq!(rgba(hsva([r, g, b, g])), [r, g, b, g]);
                }
            }
        }
    }

    #[test]
    fn numbers_of_objects() {
        let (mut n, mut ids) = (Names::default(), Ids::default());
        assert_eq!(n.enter("a1b2", Some("circle-4"), &mut ids), 4);
        assert_eq!(n.enter("k3f9", Some("the train"), &mut ids), 5);
        // Another device had given the same number.
        assert_eq!(n.enter("c7k2", Some("line-4"), &mut ids), 6);
        assert_eq!(n.enter("a1b2", None, &mut ids), 4);
        assert_eq!(n.enter("d1d1", Some("line-2"), &mut ids), 2);
        let new = n.give(9).to_string();
        assert_eq!((n.id(&new), n.name(9)), (Some(9), Some(new.as_str())));
        assert_eq!(n.give(9), new);
        assert_eq!((auto_number("circle-04"), auto_number("circle-"), auto_number("cat-4"), auto_number("free-12")), (None, None, None, Some(12)));
    }
}
