//! Drawdoos (`.draw`): objects made of points.

use super::common::{Color, Head, Link, Things, form, words};
use super::text::Rich;
use crate::schema::{Grade, Problem};
use schemars::JsonSchema;
use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;

form! {
    /// A drawdoo. It holds all that is needed to draw it, but the pictures and videos that it shows.
    Drawing {
        #[serde(flatten)]
        head: Head,
        /// What the coordinates mean.
        space: Space,
        /// From the back to the front.
        objects: Things<Object>,
        ;
        made: Option<String>,
        changed: Option<String>,
        /// The number of its last change in its history.
        seq: Option<u64>,
    }

    /// What the coordinates are on. They go to the right and down, in pixels of the screen, the picture or the video, or
    /// in points of the canvas.
    Space {
        on: On,
        ;
        /// The picture or the video that is drawn on.
        file: Option<Link>,
        /// The size of the picture, the video or the whole desktop.
        size: Option<[f64; 2]>,
        /// Where the desktop begins, if some monitor lies left of or above the main one.
        origin: Option<[f64; 2]>,
        monitors: Vec<Monitor>,
    }

    Monitor {
        /// Left, top, width, height.
        area: [f64; 4],
        ;
        /// The same without the taskbar.
        free: Option<[f64; 4]>,
        /// How large things are shown: 1.5 is 150 %.
        scale: Option<f64>,
        /// The main one.
        main: bool,
    }

    /// An object: its points, joined in their order.
    Object {
        /// What it was drawn as.
        object: Kind,
        /// Its points, joined in this order: [x, y], or an object that says more about the point.
        points: Vec<Point>,
        ;
        /// Its name in the files, four or more small letters and digits. It never changes. If it is missing, Umodo fills it
        /// in.
        id: Option<String>,
        /// Its name for people, like "circle-4".
        name: Option<String>,
        /// The user chose that name.
        named: bool,
        /// The last point is joined to the first.
        closed: bool,
        /// It has a head at its last point.
        arrow: bool,
        /// The color of its line.
        color: Option<Color>,
        /// The color inside. Without it, nothing.
        fill: Option<Color>,
        /// How thick its line is. Points can have their own.
        width: Option<f64>,
        /// How smoothly its line goes through the points: 0 is a corner, 1 is round, -1 bends the other way. Points can
        /// have their own.
        curve: Option<f64>,
        made: Option<String>,
        changed: Option<String>,
        /// The object that it moves, turns and grows with.
        r#in: Option<String>,
        /// New objects drawn on it go into it.
        takes_in: bool,
        /// What can't be changed about it.
        locks: Vec<Lock>,
        /// Clicks go through it.
        untouchable: bool,
        /// It stays on the screen and can be used while the drawing is otherwise put away.
        sticky: bool,
        /// The picture or video that fills it.
        media: Option<Media>,
        /// Text that flows inside it.
        text: Option<Rich>,
        comments: Vec<String>,
        /// What it points at on the screen, found when it was drawn.
        points_at: Vec<PointsAt>,
        /// What it was when it was made, for putting single settings back.
        first: Option<Box<First>>,
        /// What it looks like, in words and numbers, for readers that can't draw. Written by Umodo; nothing depends on
        /// it.
        looks: Option<LooksLike>,
    }

    /// What a point has of its own.
    PointMore {
        at: [f64; 2],
        ;
        width: Option<f64>,
        curve: Option<f64>,
        /// How far its rounded corner reaches along the line before it and after it.
        round: Option<[f64; 2]>,
        /// Both sides of the rounded corner reach as far.
        even: bool,
        /// How far the line's direction before and after the point is turned from what follows by itself, in degrees.
        turn: Option<[f64; 2]>,
        /// How far those directions reach: 1 is as in a circle.
        reach: Option<[f64; 2]>,
        /// For a picture that goes with its points: the pixel of the picture that is here.
        pixel: Option<[f64; 2]>,
        /// Nothing shows where it is, and nobody can take hold of it. The line stays as it is.
        hidden: bool,
        /// Its name, if something else speaks of it.
        id: Option<String>,
    }

    /// A picture or a video in an object.
    Media {
        file: Link,
        ;
        /// Its size in pixels.
        size: Option<[f64; 2]>,
        fill: Option<Fill>,
        /// For "mirror" and "edge": where its left upper corner is, and how it goes from there to the right and down.
        frame: Option<[[f64; 2]; 3]>,
        /// Changes its colors: the hue turned by degrees, saturation and lightness times this. [0, 1, 1] changes nothing.
        tune: Option<[f64; 3]>,
        /// How solid it is, from 0 to 1.
        solid: Option<f64>,
        /// Where it came from: a path, or an address on the web.
        source: Option<String>,
        /// For a video: from where to where it is played, in seconds.
        play: Option<[f64; 2]>,
    }

    /// Something on the screen that an object points at.
    PointsAt {
        /// Which part of it points there: the "start", the "middle" or the "end" of its line, or "inside" for what a closed
        /// one goes around.
        by: String,
        at: [f64; 2],
        ;
        /// The title of the window there.
        window: Option<String>,
        /// Its program: "blender.exe".
        app: Option<String>,
        /// The button, field or text there.
        element: Option<String>,
        /// What that is: "button", "edit".
        r#type: Option<String>,
        /// What it is in, if it has no name itself: "Toolbar".
        within: Option<String>,
        /// Where it is: left, top, width, height.
        area: Option<[f64; 4]>,
        /// The object of this drawdoo that is there.
        object: Option<String>,
    }

    /// How an object was when it was made.
    First {
        ;
        color: Option<Color>,
        fill: Option<Color>,
        width: Option<f64>,
        curve: Option<f64>,
        /// Without them, they are the same as now, with their widths and curves.
        points: Vec<Point>,
    }

    LooksLike {
        ;
        /// "a red arrow from the lower left to the upper right".
        like: Option<String>,
        /// Left, top, width, height.
        area: Option<[f64; 4]>,
        /// The length of its line.
        length: Option<f64>,
        /// The picture that it was drawn on, by its object's id, and where on it, in pixels of the picture: left, top,
        /// width, height.
        on: Option<String>,
        on_area: Option<[f64; 4]>,
        /// Its points there, if they are few: where an arrow in a screenshot begins, and where it points.
        on_points: Vec<[f64; 2]>,
    }
}

/// A point of an object.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Point {
    At([f64; 2]),
    More(Box<PointMore>),
}

/// By hand, because a drawing can have tens of thousands of them, and this is ten times as fast.
impl<'de> Deserialize<'de> for Point {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Point, D::Error> {
        struct Either;
        impl<'de> Visitor<'de> for Either {
            type Value = Point;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a point: [x, y], or an object with \"at\": [x, y]")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Point, A::Error> {
                let mut next = |i| s.next_element::<f64>()?.ok_or_else(|| serde::de::Error::invalid_length(i, &self));
                let at = [next(0)?, next(1)?];
                match s.next_element::<IgnoredAny>()? {
                    Some(_) => Err(serde::de::Error::invalid_length(3, &self)),
                    None => Ok(Point::At(at)),
                }
            }
            fn visit_map<A: MapAccess<'de>>(self, m: A) -> Result<Point, A::Error> {
                PointMore::deserialize(MapAccessDeserializer::new(m)).map(|m| Point::More(Box::new(m)))
            }
        }
        d.deserialize_any(Either)
    }
}

impl Default for Point {
    fn default() -> Self {
        Point::At([0.0; 2])
    }
}

impl Point {
    pub fn at(&self) -> [f64; 2] {
        match self {
            Point::At(p) => *p,
            Point::More(m) => m.at,
        }
    }
}

words! {
    On { Screen, Picture, Video, Canvas }
    Kind { Free, Point, Line, Arrow, Rectangle, Square, Ellipse, Circle, Triangle, Pentagon, Hexagon, Polygon, Shape, Picture }
    Lock {
        /// Its height stays in proportion to its width.
        Proportions,
        Size, Place, Turn,
    }
    Fill {
        /// It goes with the points: moving one of them bends it.
        Stretch,
        /// It stays where it is, repeated as in a mirror outside of its edges.
        Mirror,
        /// It stays where it is, with the color of its edge outside of them.
        Edge,
    }
}

impl Drawing {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let mut ids = HashSet::new();
        for (i, o) in self.objects.each() {
            if let Some(id) = o.id.as_deref().filter(|id| !ids.insert(*id)) {
                out.push(Problem { grade: Grade::Wrong, at: format!("/objects/{i}/id"), say: format!("another object is called \"{id}\" too") });
            }
            if o.points.is_empty() {
                out.push(Problem { grade: Grade::Wrong, at: format!("/objects/{i}/points"), say: "an object needs a point at the least".into() });
            }
            if o.closed && o.points.len() < 3 {
                out.push(Problem {
                    grade: Grade::Odd,
                    at: format!("/objects/{i}/closed"),
                    say: "it takes three points to close an object; it is drawn open".into(),
                });
            }
        }
        for (i, o) in self.objects.each() {
            let Some(p) = o.r#in.as_deref() else { continue };
            if !ids.contains(p) {
                out.push(Problem { grade: Grade::Odd, at: format!("/objects/{i}/in"), say: format!("no object is called \"{p}\"") });
            }
            // Something can't be inside of itself, however long the way.
            let (mut at, mut steps) = (p, 0);
            while let Some(next) = self.objects.good().find(|x| x.id.as_deref() == Some(at)).and_then(|x| x.r#in.as_deref()) {
                steps += 1;
                if o.id.as_deref() == Some(at) || steps > self.objects.len() {
                    break;
                }
                at = next;
            }
            if o.id.as_deref() == Some(at) {
                out.push(Problem { grade: Grade::Wrong, at: format!("/objects/{i}/in"), say: "it is inside of itself".into() });
            }
        }
    }
}
