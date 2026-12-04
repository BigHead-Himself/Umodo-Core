//! A drawdoo as data: objects in layer order (bottom first), each an ordered list of points plus a "closed"
//! flag; the connections between points follow from the order. Only the data and what keeps it consistent
//! (ids, the layer order, putting objects back): how points and objects are edited by hand, and the curves
//! they make, are Drawdoo's (the Umodo-Drawdoo repository).

use serde::{Deserialize, Serialize};

pub type Id = u64;

/// A point's pinned handles, relative to the automatic ones (Drawdoo works out the automatic ones from the
/// point and its neighbours): each handle's turn away from the automatic tangent (radians; equal turns: the two
/// handles aligned, a smooth point; different: broken) and each handle's length as a curvature (1: an arc's).
/// Index 0: the incoming handle, 1: the outgoing one.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Handles {
    pub turn: [f64; 2],
    pub len: [f64; 2],
}

impl Handles {
    pub fn aligned(&self) -> bool {
        (self.turn[0] - self.turn[1]).abs() < 1e-9
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    pub thickness: f64,
    pub curvature: f64,
    pub created: i64,
    pub modified: i64,
    /// Even roundness (Drawdoo: key 2 tapped): both sides of the rounded corner reach alike.
    /// Free when false: each side its own reach.
    #[serde(rename = "even_corners", default, skip_serializing_if = "is_false")]
    pub even: bool,
    /// Pinned handles, relative to the automatic ones (`Handles`); None: automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handles: Option<Handles>,
    /// Roundness: how far the rounded corner reaches back along the incoming side and on along the
    /// outgoing one, in pixels; [0, 0]: not rounded.
    #[serde(default, skip_serializing_if = "no_round")]
    pub round: [f64; 2],
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn no_round(r: &[f64; 2]) -> bool {
    r[0] <= 0.0 && r[1] <= 0.0
}

impl Point {
    /// A new point: automatic handles, not rounded. `curvature`: -1 to 1 (0 a sharp corner, 1 smooth).
    pub fn new(id: Id, x: f64, y: f64, thickness: f64, curvature: f64, now: i64) -> Point {
        Point { id, x, y, thickness, curvature, created: now, modified: now, even: false, handles: None, round: [0.0; 2] }
    }
}

/// What an object was when it was made: the first part of its automatic name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Point,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Square,
    Circle,
    Free,
    Shape,
    /// A picture (P, CapsLock+P): a rectangle filled with an image file of the idex.
    Picture,
    /// D or S with V and the wheel: 3, 5, 6 points, or more.
    Triangle,
    Pentagon,
    Hexagon,
    Polygon,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Point => "point",
            Kind::Line => "line",
            Kind::Arrow => "arrow",
            Kind::Rectangle => "rectangle",
            Kind::Ellipse => "ellipse",
            Kind::Square => "square",
            Kind::Circle => "circle",
            Kind::Free => "free",
            Kind::Shape => "shape",
            Kind::Picture => "picture",
            Kind::Triangle => "triangle",
            Kind::Pentagon => "pentagon",
            Kind::Hexagon => "hexagon",
            Kind::Polygon => "polygon",
        }
    }
}

/// The plan's DEFAULT colour: white, opaque (hue 0-360, saturation, value and
/// alpha 0-100).
pub const DEFAULT_COLOR: [f64; 4] = [0.0, 0.0, 100.0, 100.0];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: Id,
    pub name: String,
    /// Named by the user (n), not automatically.
    #[serde(default)]
    pub renamed: bool,
    pub kind: Kind,
    pub closed: bool,
    pub arrow: bool,
    /// Hue 0-360, saturation, value, alpha 0-100.
    pub color: [f64; 4],
    /// The colour inside a closed shape (HSVA, like `color`), drawn under its
    /// stroke; None: nothing (see-through). Set in the colour panel's second column.
    #[serde(default)]
    pub fill: Option<[f64; 4]>,
    pub created: i64,
    pub modified: i64,
    pub points: Vec<Point>,
    /// The object this one is parented to (T): it moves, turns and scales with it, centre to centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// A picture's image and its settings (pictures only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// As it was made (LAlt and a quick 1, 2, 3, 4, E or R put that setting back).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<Box<Born>>,
    /// Comments (Space+C), oldest first; shown below the object (Tab+C).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<String>,
    /// New objects drawn on it are parented to it (RButton menu). A picture keeps its own in `picture`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub parent_here: bool,
    /// Its proportions stay when one of its points is dragged: the object is scaled from the opposite
    /// side instead (RButton menu). A picture keeps its own in `picture`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub lock_aspect: bool,
    /// Sticky (RButton menu): shown and usable while the app is otherwise off, which is then on only where
    /// the object is (Drawdoo's snips start so). Read `is_sticky`: pictures pinned before 0.2.0's last
    /// change say so in `Picture::pinned`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sticky: bool,
}

impl Object {
    /// Sticky: `sticky`, or a picture pinned in an older file (`Picture::pinned`).
    pub fn is_sticky(&self) -> bool {
        self.sticky || self.picture.as_ref().is_some_and(|p| p.pinned)
    }

    /// Sticky on or off; an older file's `Picture::pinned` gives way to it (it is no longer written).
    pub fn set_sticky(&mut self, on: bool) {
        self.sticky = on;
        if let Some(p) = self.picture.as_mut() {
            p.pinned = false;
        }
    }
}

/// An object as it was made: its colours and points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Born {
    pub color: [f64; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<[f64; 4]>,
    pub points: Vec<Point>,
}

fn yes() -> bool {
    true
}
fn neutral_hsv() -> [f64; 3] {
    [0.5, 1.0, 1.0]
}
fn hundred() -> f64 {
    100.0
}

/// A picture object's image and settings. Its four points are the corners of its rectangle, in order
/// from the image's top left, clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// The image file, relative to the idex's folder.
    pub file: String,
    /// The image's size in pixels.
    pub w: u32,
    pub h: u32,
    /// Padlocks (RButton menu): the aspect ratio, the size, the place and the turn cannot change.
    #[serde(default = "yes")]
    pub lock_aspect: bool,
    #[serde(default)]
    pub lock_scale: bool,
    #[serde(default)]
    pub lock_position: bool,
    #[serde(default = "yes")]
    pub lock_rotation: bool,
    /// New objects drawn are parented to it.
    #[serde(default)]
    pub parent_here: bool,
    /// Off: Drawdoo acts as if it were not there (clicks pass it; its points show only within their zone,
    /// where RButton brings its menu back).
    #[serde(default = "yes")]
    pub selectable: bool,
    /// As Blender's Hue/Saturation/Value node: hue 0 to 1 (0.5 unchanged), saturation and value 0 to 2
    /// (1 unchanged).
    #[serde(default = "neutral_hsv")]
    pub hsv: [f64; 3],
    /// 0 to 100.
    #[serde(default = "hundred")]
    pub opacity: f64,
    /// Where it came from: the file it was copied from, or the path or address a copied image came with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// How the image fills the object (RButton menu).
    #[serde(default)]
    pub mode: PicMode,
    /// Mirror and Edge: where the image lies (its top left, its width and its height vectors, on the
    /// screen); it stays there while the points move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<[[f64; 2]; 3]>,
    /// Clip: where each point is on the image (pixels): the image goes with the points (distorted when
    /// they move apart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tex: Vec<[f64; 2]>,
    /// Pinned over the screen (snipped with LWin+RButton): it stays on top and takes the mouse where it
    /// is, while Drawdoo is otherwise off. Superseded by `Object::sticky` (any object can be sticky): still
    /// read (`Object::is_sticky`), cleared by `Object::set_sticky`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
}

/// How a picture's image fills its object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PicMode {
    /// On the points: moving some of them distorts it, all of them moves or scales it (the default).
    #[default]
    Clip,
    /// In place, mirrored round itself: moving points shows more or less of the mirrored tiles.
    Mirror,
    /// In place, its edge pixels repeated round it.
    Edge,
}

impl Picture {
    pub fn new(file: String, w: u32, h: u32) -> Picture {
        Picture { file, w, h, lock_aspect: true, lock_scale: false, lock_position: false, lock_rotation: true, parent_here: false, selectable: true, hsv: neutral_hsv(), opacity: 100.0, source: None, mode: PicMode::Clip, frame: None, tex: Vec::new(), pinned: false }
    }
}

pub fn auto_name(kind: Kind, id: Id) -> String {
    format!("{}-{}", kind.word(), id)
}

impl Object {
    pub fn new(id: Id, kind: Kind, now: i64) -> Object {
        Object { id, name: auto_name(kind, id), renamed: false, kind, closed: false, arrow: kind == Kind::Arrow, color: DEFAULT_COLOR, fill: None, created: now, modified: now, points: Vec::new(), parent: None, picture: None, born: None, comments: Vec::new(), parent_here: false, lock_aspect: false, sticky: false }
    }

    /// Closed with at least 3 corners (fewer are drawn as an open object).
    pub fn is_closed_shape(&self) -> bool {
        self.closed && self.points.len() >= 3
    }

    /// How many edges (curves between neighbouring points) it has.
    pub fn edge_count(&self) -> usize {
        let n = self.points.len();
        if self.is_closed_shape() { n } else { n.saturating_sub(1) }
    }

    /// The two points of edge e (by index).
    pub fn edge_ends(&self, e: usize) -> (usize, usize) {
        (e, (e + 1) % self.points.len().max(1))
    }

    /// Whether point i is one of the two ends of an open object (a lone point is both).
    pub fn is_extremity(&self, i: usize) -> bool {
        !self.is_closed_shape() && (i == 0 || i + 1 == self.points.len())
    }

    pub fn index_of(&self, pt: Id) -> Option<usize> {
        self.points.iter().position(|p| p.id == pt)
    }

    /// The neighbours of point i along the object.
    pub fn neighbours(&self, i: usize) -> Vec<usize> {
        let n = self.points.len();
        let mut out = Vec::new();
        if n < 2 {
            return out;
        }
        if self.is_closed_shape() {
            out.push((i + n - 1) % n);
            out.push((i + 1) % n);
        } else {
            if i > 0 {
                out.push(i - 1);
            }
            if i + 1 < n {
                out.push(i + 1);
            }
        }
        out.dedup();
        out
    }

    pub fn touch(&mut self, now: i64) {
        self.modified = now;
    }

    /// Left, top, right, bottom of its points.
    pub fn point_bounds(&self) -> [f64; 4] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in &self.points {
            b[0] = b[0].min(p.x);
            b[1] = b[1].min(p.y);
            b[2] = b[2].max(p.x);
            b[3] = b[3].max(p.y);
        }
        b
    }
}

/// The counters that give out ids: object ids are their order of creation in
/// the file (the number in "circle-4"), never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ids {
    pub next_object: Id,
    pub next_point: Id,
}

impl Default for Ids {
    fn default() -> Ids {
        Ids { next_object: 1, next_point: 1 }
    }
}

impl Ids {
    pub fn object(&mut self) -> Id {
        let id = self.next_object;
        self.next_object += 1;
        id
    }
    pub fn point(&mut self) -> Id {
        let id = self.next_point;
        self.next_point += 1;
        id
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Monitor {
    pub rect: [i32; 4],
    pub work: [i32; 4],
    pub scale: f64,
    pub primary: bool,
}

/// What the coordinates of a file mean. `screen`: physical pixels of the
/// whole desktop (Mindoo); later `image`, `video` (Curator) and `canvas`
/// (Ideator).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub kind: String,
    #[serde(default)]
    pub desktop: [i32; 4],
    #[serde(default)]
    pub monitors: Vec<Monitor>,
}

impl Default for Space {
    fn default() -> Space {
        Space { kind: "screen".into(), desktop: [0, 0, 0, 0], monitors: Vec::new() }
    }
}

/// A drawdoo: its snapshot file (`<name>.json`) is this, plus what Drawdoo derives for readers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    /// The file format's version (`file::FORMAT`).
    pub format: u32,
    /// drawdoo-##### : one more than the highest ever given.
    pub number: u64,
    pub name: String,
    pub created: i64,
    pub modified: i64,
    pub space: Space,
    pub ids: Ids,
    /// The sequence number of the last operation in its log.
    pub last_seq: u64,
    /// Bottom of the layer stack first.
    pub objects: Vec<Object>,
}

impl Doc {
    pub fn new(number: u64, name: String, now: i64, space: Space) -> Doc {
        Doc { format: crate::file::FORMAT, number, name, created: now, modified: now, space, ids: Ids::default(), last_seq: 0, objects: Vec::new() }
    }

    pub fn index(&self, id: Id) -> Option<usize> {
        self.objects.iter().position(|o| o.id == id)
    }
    pub fn get(&self, id: Id) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }
    pub fn get_mut(&mut self, id: Id) -> Option<&mut Object> {
        self.objects.iter_mut().find(|o| o.id == id)
    }
    pub fn order(&self) -> Vec<Id> {
        self.objects.iter().map(|o| o.id).collect()
    }

    /// Where a point is: the object's index and the point's index in it.
    pub fn locate(&self, pt: Id) -> Option<(usize, usize)> {
        for (oi, o) in self.objects.iter().enumerate() {
            if let Some(pi) = o.index_of(pt) {
                return Some((oi, pi));
            }
        }
        None
    }

    /// Puts objects back as they were (None: not there) and the layer order.
    pub fn apply(&mut self, objects: &[(Id, Option<Object>)], order: Option<&[Id]>) {
        for (id, o) in objects {
            match (self.index(*id), o) {
                (Some(i), Some(o)) => self.objects[i] = o.clone(),
                (Some(i), None) => {
                    self.objects.remove(i);
                }
                (None, Some(o)) => self.objects.push(o.clone()),
                (None, None) => {}
            }
        }
        if let Some(order) = order {
            let mut sorted = Vec::with_capacity(self.objects.len());
            for id in order {
                if let Some(i) = self.index(*id) {
                    sorted.push(self.objects.remove(i));
                }
            }
            sorted.append(&mut self.objects);
            self.objects = sorted;
        }
    }
}
