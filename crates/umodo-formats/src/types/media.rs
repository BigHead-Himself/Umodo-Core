//! Edits of pictures, video and sound (`.cura`), and the parts of media that somebody picked (`.kiip`).

use super::common::{Color, Head, Infos, Link, Things, form, words};
use super::draw::Point;
use super::text::Rich;
use crate::schema::{Grade, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

form! {
    /// An edit. All times are in seconds, from the beginning of the edit or of the medium.
    Edit {
        #[serde(flatten)]
        head: Head,
        /// The tracks, from the back to the front. Sound tracks are mixed.
        tracks: Things<Track>,
        ;
        /// Width and height in pixels.
        size: Option<[f64; 2]>,
        /// Frames per second: 30, or "30000/1001" for exactly that.
        fps: Option<Fps>,
        /// How long it is. Without it, until the last clip ends. 0 for a picture.
        length: Option<f64>,
        /// What is behind everything.
        ground: Option<Color>,
        /// Media that are used several times, by a name. A clip then only says the name: {"media": "talk"}.
        media: BTreeMap<String, Link>,
        markers: Vec<Marker>,
        /// The fonts that its texts use, so that a missing one is noticed.
        fonts: Vec<String>,
        /// The version of the drawdoo format that its layers were made with, like "draw/1".
        draws_with: Option<String>,
        /// A small video of it, to be played where Curator doesn't run.
        proxy: Option<Link>,
    }

    /// A track: clips one after the other.
    Track {
        track: TrackKind,
        /// From the first to the last. Each begins where the one before ends, unless it says when it starts.
        clips: Things<Clip>,
        ;
        title: Option<String>,
        /// Not seen or not heard.
        off: bool,
        locked: bool,
        /// How loud, in decibels: 0 changes nothing.
        gain: Option<f64>,
        effects: Vec<Effect>,
    }

    /// A clip. One of the first six keys says what it is.
    Clip {
        ;
        /// A picture, a video or a sound: a file, or a name from `media`.
        media: Option<Link>,
        /// A text.
        text: Option<Rich>,
        /// Objects of a drawdoo: its file.
        draw: Option<Link>,
        /// Another edit inside of this one.
        edit: Option<Link>,
        /// Nothing, for this long.
        gap: Option<f64>,
        /// How the clip before it turns into the one after it: "fade", "wipe". `length` says how long that takes.
        transition: Option<String>,

        id: Option<String>,
        title: Option<String>,
        /// When it begins, for a clip that lies on its own rather than behind the one before.
        start: Option<f64>,
        /// The part of the medium that is used begins here.
        from: Option<f64>,
        /// How long the clip is. The last one of a track can leave it out, and then goes on for as long as the edit does.
        length: Option<f64>,
        /// How fast it plays: 2 is twice as fast, -1 is backwards.
        speed: Option<f64>,
        /// The objects of a drawdoo that are used, by their ids. Without it, all.
        objects: Vec<String>,
        /// What the drawdoo does here.
        role: Option<Role>,
        /// The drawdoo is a copy that no longer follows the one in the idek.
        baked: bool,
        place: Option<Placing>,
        /// How loud, in decibels.
        gain: Option<f64>,
        effects: Vec<Effect>,
        /// The infos of this clip.
        infos: Infos,
        off: bool,
        /// How it was made, if an AI made it.
        made_by: Option<Made>,
    }

    /// Where a clip is in the picture.
    Placing {
        ;
        /// Its center, in pixels.
        at: Option<[f64; 2]>,
        /// 1 is its own size.
        scale: Option<f64>,
        /// Degrees clockwise.
        turn: Option<f64>,
        /// How solid it is, from 0 to 1.
        solid: Option<f64>,
        /// What is seen of it: left, top, width, height, in its own pixels.
        crop: Option<[f64; 4]>,
        /// How these change over time.
        keys: BTreeMap<String, Vec<Key>>,
    }

    /// A moment of something that changes over time.
    Key {
        /// Seconds from the beginning of the clip.
        t: f64,
        v: Value,
        ;
        /// How it goes on from here: "linear", "hold", "ease", or the four numbers of a curve.
        then: Option<Value>,
    }

    /// An effect: a doo that is good for effects.
    Effect {
        /// Its name: "umodo:blur", "film-grain.py".
        effect: String,
        ;
        /// Its values.
        with: Map<String, Value>,
        /// Those that change over time.
        keys: BTreeMap<String, Vec<Key>>,
        /// Where it works, if not everywhere: objects of a drawdoo.
        mask: Option<Mask>,
        off: bool,
        made_by: Option<Made>,
    }

    Mask {
        draw: Link,
        ;
        objects: Vec<String>,
        /// How it goes with the masks before it.
        r#as: Option<MaskWay>,
        /// How soft its edge is, in pixels.
        soft: Option<f64>,
        inverted: bool,
    }

    /// How an AI or a person made something, so that it can be found and done again.
    Made {
        ;
        /// What was asked for.
        prompt: Option<String>,
        /// Which model or program did it.
        model: Option<String>,
        with: Map<String, Value>,
        /// What it was made from.
        from: Vec<Link>,
        time: Option<String>,
        /// The other results of the same attempt.
        others: Vec<Link>,
    }

    /// A named moment or stretch.
    Marker {
        marker: String,
        at: f64,
        ;
        length: Option<f64>,
        tint: Option<f64>,
        infos: Infos,
    }

    /// Parts of videos, music and podcasts that somebody picked, to be played one after the other. It holds no media.
    Kiips {
        #[serde(flatten)]
        head: Head,
        /// The media, each under a name that is used below.
        media: BTreeMap<String, Medium>,
        /// What is played, in this order.
        play: Things<Kiip>,
        ;
        /// Parts that are left out whenever these media play.
        skip: Things<Kiip>,
        shuffle: bool,
        repeat: bool,
        /// The seconds of silence, or of overlap if less than 0, between two of them.
        between: Option<f64>,
    }

    /// A medium, and how anybody finds the same one: in their files, or on a platform that they use.
    Medium {
        ;
        title: Option<String>,
        /// Who made it: the band, the channel, the author.
        by: Option<String>,
        /// How long this version is, in seconds.
        length: Option<f64>,
        /// Its ids on platforms and in catalogs: "youtube:dQw4w9WgXcQ", "spotify:track:4uLU6…", "isrc:USRC17607839",
        /// "musicbrainz:recording:…", "imdb:tt0111161".
        ids: Vec<String>,
        web: Vec<String>,
        /// Fingerprints of the sound, like "chromaprint:AQADtN…".
        sounds_like: Vec<String>,
        /// The user's own file. Umodo leaves it out when the kiip is passed on.
        file: Option<Link>,
        item: Option<String>,
    }

    /// A part of a medium.
    Kiip {
        /// The medium, by its name in `media`.
        of: String,
        ;
        /// Seconds from the beginning of the medium. Without it, from the beginning.
        from: Option<f64>,
        /// Without it, to the end.
        to: Option<f64>,
        title: Option<String>,
        about: Option<String>,
        tags: Vec<String>,
        infos: Infos,
        /// For videos: which part of the picture: left, top, width, height, as shares from 0 to 1.
        area: Option<[f64; 4]>,
        speed: Option<f64>,
        /// The line that a drawdoo makes around something in the picture.
        outline: Vec<Point>,
        id: Option<String>,
    }
}

words! {
    TrackKind { Picture, Sound, Text }
    Role {
        /// It is drawn into the picture.
        Shape,
        /// Only what lies inside of it is seen of the tracks below.
        MaskAdd,
        /// What lies inside of it is cut out.
        MaskSubtract,
        MaskIntersect,
        /// The clip before it moves along it.
        Path,
        /// It is drawn on over time.
        Stroke,
        /// A speech bubble with a text in it.
        Bubble,
    }
    MaskWay { Add, Subtract, Intersect }
}

/// Frames per second: a number, or a fraction like "30000/1001".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Fps {
    Number(f64),
    Fraction(#[schemars(regex(pattern = r"^\d+/\d+$"))] String),
}

impl Fps {
    pub fn value(&self) -> Option<f64> {
        match self {
            Fps::Number(n) => Some(*n),
            Fps::Fraction(s) => s.split_once('/').and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)),
        }
        .filter(|n| n.is_finite() && *n > 0.0)
    }
}

impl Clip {
    pub fn kinds(&self) -> Vec<&'static str> {
        [
            ("media", self.media.is_some()),
            ("text", self.text.is_some()),
            ("draw", self.draw.is_some()),
            ("edit", self.edit.is_some()),
            ("gap", self.gap.is_some()),
            ("transition", self.transition.is_some()),
        ]
        .into_iter()
        .filter(|x| x.1)
        .map(|x| x.0)
        .collect()
    }
}

impl Edit {
    /// When each clip of a track begins and ends, as far as the track alone says it.
    fn said(t: &Track) -> Vec<Option<(f64, Option<f64>)>> {
        let mut now = 0.0;
        t.clips
            .good()
            .map(|c| {
                if c.transition.is_some() {
                    return None;
                }
                let from = c.start.unwrap_or(now);
                let to = c.gap.or(c.length).map(|l| from + l);
                now = to.unwrap_or(from);
                Some((from, to))
            })
            .collect()
    }

    /// How long it is, in seconds.
    pub fn lasts(&self) -> f64 {
        self.length.unwrap_or_else(|| self.tracks.good().flat_map(Self::said).filter_map(|t| t?.1).fold(0.0, f64::max))
    }

    /// When each clip of a track begins and ends. A transition has no time of its own.
    pub fn times(&self, t: &Track) -> Vec<Option<(f64, f64)>> {
        let all = self.lasts();
        Self::said(t).into_iter().map(|x| x.map(|(from, to)| (from, to.unwrap_or(all.max(from))))).collect()
    }

    pub fn check(&self, out: &mut Vec<Problem>) {
        if self.fps.as_ref().is_some_and(|f| f.value().is_none()) {
            out.push(Problem { grade: Grade::Wrong, at: "/fps".into(), say: "isn't a number of frames per second".into() });
        }
        for (i, t) in self.tracks.each() {
            let times = self.times(t);
            let mut before: Option<(f64, f64)> = None;
            for ((j, c), time) in t.clips.each().zip(times) {
                let at = format!("/tracks/{i}/clips/{j}");
                let kinds = c.kinds();
                if kinds.len() != 1 {
                    out.push(Problem {
                        grade: Grade::Wrong,
                        at: at.clone(),
                        say: format!(
                            "needs one of media, text, draw, edit, gap, transition{}",
                            if kinds.is_empty() { String::new() } else { format!(", but has {}", kinds.join(" and ")) }
                        ),
                    });
                    continue;
                }
                if c.gap.is_none() && c.length.is_none() && self.length != Some(0.0) {
                    let why = match time {
                        Some(_) if j + 1 < t.clips.len() => "only the last clip of a track goes on for as long as the edit does",
                        Some((from, to)) if to > from => "",
                        Some(_) => "no other track goes on for longer",
                        None => "how long it takes, in seconds",
                    };
                    if !why.is_empty() {
                        out.push(Problem { grade: Grade::Wrong, at: at.clone(), say: format!("`length` is missing: {why}") });
                    }
                }
                if let Some(now) = time {
                    if let Some(b) = before.filter(|b| now.0 < b.1 - 1e-6) {
                        out.push(Problem {
                            grade: Grade::Wrong,
                            at: at.clone(),
                            say: format!("begins at {} s, before the clip before it ends at {} s; clips that overlap need two tracks", now.0, b.1),
                        });
                    }
                    // Where it ends isn't known if it doesn't say how long it is.
                    before = Some(now).filter(|_| c.gap.or(c.length).is_some());
                }
                if c.transition.is_some() && (j == 0 || j + 1 == t.clips.len()) {
                    out.push(Problem { grade: Grade::Odd, at, say: "a transition stands between two clips".into() });
                }
            }
        }
    }
}

impl Kiips {
    pub fn check(&self, out: &mut Vec<Problem>) {
        for (word, l) in [("play", &self.play), ("skip", &self.skip)] {
            for (i, k) in l.each() {
                let at = format!("/{word}/{i}");
                let Some(m) = self.media.get(&k.of) else {
                    out.push(Problem { grade: Grade::Wrong, at: format!("{at}/of"), say: format!("`media` has nothing called \"{}\"", k.of) });
                    continue;
                };
                let (from, to) = (k.from.unwrap_or(0.0), k.to.or(m.length).unwrap_or(f64::MAX));
                if from >= to {
                    out.push(Problem { grade: Grade::Wrong, at: at.clone(), say: format!("ends at {to} s, before it begins at {from} s") });
                }
                if m.length.is_some_and(|l| to > l + 1.0) {
                    out.push(Problem { grade: Grade::Odd, at, say: format!("ends at {to} s, but the medium is only {} s long", m.length.unwrap_or(0.0)) });
                }
            }
        }
        for (n, m) in &self.media {
            if m.ids.is_empty() && m.web.is_empty() && m.sounds_like.is_empty() && m.file.is_none() && m.item.is_none() {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: format!("/media/{n}"),
                    say: "nothing says how to find it: `ids`, `web`, `sounds-like` or `file` is needed".into(),
                });
            }
        }
    }

    /// What can be passed on: without paths, items and whatever else only its owner has.
    pub fn to_share(&self) -> Kiips {
        let mut k = self.clone();
        for m in k.media.values_mut() {
            m.file = None;
            m.item = None;
        }
        k
    }
}
