//! A drawdoo as data: objects in layer order (bottom first), each an ordered list of points plus a "closed"
//! flag; the connections between points follow from the order. Only the data and what keeps it consistent
//! (ids, the layer order, putting objects back): how points and objects are edited by hand, and the curves
//! they make, are Drawdoo's (the Umodo-Drawdoo repository). How it is written in a file: `file`.

pub use umodo_formats::types::draw::PointsAt;

/// An object's or a point's number while the drawdoo is open. An object's is also the number in its automatic name
/// ("circle-4"). In files, objects have ids of their own, and points none (see `file`).
pub type Id = u64;

/// A point's pinned handles, relative to the automatic ones (Drawdoo works out the automatic ones from the
/// point and its neighbours): each handle's turn away from the automatic tangent (radians; equal turns: the two
/// handles aligned, a smooth point; different: broken) and each handle's length as a curvature (1: an arc's).
/// Index 0: the incoming handle, 1: the outgoing one.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Handles {
    pub turn: [f64; 2],
    pub len: [f64; 2],
}

impl Handles {
    pub fn aligned(&self) -> bool {
        (self.turn[0] - self.turn[1]).abs() < 1e-9
    }
}

#[derive(Clone, Debug, PartialEq)]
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
    pub even: bool,
    /// Pinned handles, relative to the automatic ones (`Handles`); None: automatic.
    pub handles: Option<Handles>,
    /// Roundness: how far the rounded corner reaches back along the incoming side and on along the
    /// outgoing one, in pixels; [0, 0]: not rounded.
    pub round: [f64; 2],
    /// Its marks don't show, and nothing selects it (Drawdoo: vkC0+H). Its line stays as it is.
    pub hidden: bool,
}

impl Point {
    /// A new point: automatic handles, not rounded. `curvature`: -1 to 1 (0 a sharp corner, 1 smooth).
    pub fn new(id: Id, x: f64, y: f64, thickness: f64, curvature: f64, now: i64) -> Point {
        Point { id, x, y, thickness, curvature, created: now, modified: now, even: false, handles: None, round: [0.0; 2], hidden: false }
    }
}

/// What an object was when it was made: the first part of its automatic name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// A picture (P, CapsLock+P): a rectangle filled with an image file of the space.
    Picture,
    /// D or S with V and the wheel: 3, 5, 6 points, or more.
    Triangle,
    Pentagon,
    Hexagon,
    Polygon,
}

impl Kind {
    pub const ALL: [Kind; 14] = [
        Kind::Point, Kind::Line, Kind::Arrow, Kind::Rectangle, Kind::Ellipse, Kind::Square, Kind::Circle, Kind::Free, Kind::Shape, Kind::Picture,
        Kind::Triangle, Kind::Pentagon, Kind::Hexagon, Kind::Polygon,
    ];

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

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: Id,
    pub name: String,
    /// Named by the user (n), not automatically.
    pub renamed: bool,
    pub kind: Kind,
    pub closed: bool,
    pub arrow: bool,
    /// Hue 0-360, saturation, value, alpha 0-100.
    pub color: [f64; 4],
    /// The colour inside a closed shape (HSVA, like `color`), drawn under its
    /// stroke; None: nothing (see-through). Set in the colour panel's second column.
    pub fill: Option<[f64; 4]>,
    pub created: i64,
    pub modified: i64,
    pub points: Vec<Point>,
    /// The object this one is parented to (T): it moves, turns and scales with it, centre to centre.
    pub parent: Option<Id>,
    /// A picture's image and its settings (pictures only).
    pub picture: Option<Picture>,
    /// As it was made (LAlt and a quick 1, 2, 3, 4, E or R put that setting back).
    pub born: Option<Box<Born>>,
    /// Comments (Space+C), oldest first; shown below the object (Tab+C).
    pub comments: Vec<String>,
    /// What is on the screen where it points: the window and the button or field there. Whoever can look that up fills it
    /// in when the object is drawn or moved.
    pub points_at: Vec<PointsAt>,
    /// New objects drawn on it are parented to it (RButton menu). A picture keeps its own in `picture`.
    pub parent_here: bool,
    /// Its proportions stay when one of its points is dragged: the object is scaled from the opposite
    /// side instead (RButton menu). A picture keeps its own in `picture`.
    pub lock_aspect: bool,
    /// Sticky (RButton menu): shown and usable while the app is otherwise off, which is then on only where
    /// the object is (Drawdoo's snips start so).
    pub sticky: bool,
}

/// An object as it was made: its colours and points.
#[derive(Clone, Debug, PartialEq)]
pub struct Born {
    pub color: [f64; 4],
    pub fill: Option<[f64; 4]>,
    pub points: Vec<Point>,
}


/// A picture object's image and settings. Its four points are the corners of its rectangle, in order
/// from the image's top left, clockwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// The image file, relative to the folder of the space that the drawdoo is in.
    pub file: String,
    /// The image's size in pixels.
    pub w: u32,
    pub h: u32,
    /// Padlocks (RButton menu): the aspect ratio, the size, the place and the turn cannot change.
    pub lock_aspect: bool,
    pub lock_scale: bool,
    pub lock_position: bool,
    pub lock_rotation: bool,
    /// New objects drawn are parented to it.
    pub parent_here: bool,
    /// Off: Drawdoo acts as if it were not there (clicks pass it; its points show only within their zone,
    /// where RButton brings its menu back).
    pub selectable: bool,
    /// As Blender's Hue/Saturation/Value node: hue 0 to 1 (0.5 unchanged), saturation and value 0 to 2
    /// (1 unchanged).
    pub hsv: [f64; 3],
    /// 0 to 100.
    pub opacity: f64,
    /// Where it came from: the file it was copied from, or the path or address a copied image came with.
    pub source: Option<String>,
    /// How the image fills the object (RButton menu).
    pub mode: PicMode,
    /// Mirror and Edge: where the image lies (its top left, its width and its height vectors, on the
    /// screen); it stays there while the points move.
    pub frame: Option<[[f64; 2]; 3]>,
    /// Clip: where each point is on the image (pixels): the image goes with the points (distorted when
    /// they move apart).
    pub tex: Vec<[f64; 2]>,
}

/// How a picture's image fills its object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        Picture { file, w, h, lock_aspect: true, lock_scale: false, lock_position: false, lock_rotation: true, parent_here: false, selectable: true, hsv: [0.5, 1.0, 1.0], opacity: 100.0, source: None, mode: PicMode::Clip, frame: None, tex: Vec::new() }
    }
}

pub fn auto_name(kind: Kind, id: Id) -> String {
    format!("{}-{}", kind.word(), id)
}

/// The number in an automatic name: 4 in "circle-4".
pub fn auto_number(name: &str) -> Option<Id> {
    let (word, n) = name.rsplit_once('-')?;
    let n = Some(n).filter(|n| !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))?.parse().ok()?;
    (n < 1 << 48 && Kind::ALL.iter().any(|k| k.word() == word)).then_some(n)
}

impl Object {
    pub fn new(id: Id, kind: Kind, now: i64) -> Object {
        Object { id, name: auto_name(kind, id), renamed: false, kind, closed: false, arrow: kind == Kind::Arrow, color: DEFAULT_COLOR, fill: None, created: now, modified: now, points: Vec::new(), parent: None, picture: None, born: None, comments: Vec::new(), points_at: Vec::new(), parent_here: false, lock_aspect: false, sticky: false }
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

/// The counters that give out numbers: an object's is the number in its name ("circle-4"), which no other object
/// of the drawdoo gets, also not after it is gone. A point's only holds while the drawdoo is open.
#[derive(Clone, Copy, Debug, PartialEq)]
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    pub rect: [i32; 4],
    pub work: [i32; 4],
    pub scale: f64,
    pub primary: bool,
}

/// What the coordinates mean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum On {
    /// Physical pixels of the whole desktop.
    #[default]
    Screen,
    /// Pixels of a picture or a video.
    Picture,
    Video,
    Canvas,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    pub on: On,
    /// Left, top, right, bottom of the desktop, the picture or the video.
    pub desktop: [i32; 4],
    pub monitors: Vec<Monitor>,
}

/// A drawdoo while a program works with it. `file::Open` reads and writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// The name of its file, without `.draw`.
    pub name: String,
    /// It has a file. One that was just begun has none.
    pub on_disk: bool,
    /// Unix ms.
    pub created: i64,
    pub modified: i64,
    pub space: Space,
    pub ids: Ids,
    /// The number of the last step in its history.
    pub last_seq: u64,
    /// Bottom of the layer stack first.
    pub objects: Vec<Object>,
}

impl Doc {
    pub fn new(name: String, now: i64, space: Space) -> Doc {
        Doc { name, on_disk: false, created: now, modified: now, space, ids: Ids::default(), last_seq: 0, objects: Vec::new() }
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
