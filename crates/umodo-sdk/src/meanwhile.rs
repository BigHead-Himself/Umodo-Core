//! What the core does for an app while the app doesn't run.
//!
//! An app runs while something of it is open, and for some minutes after that. What has to go on without it, it leaves to the
//! core: to start it at a certain time, and to say which of its contexts hold.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What an app leaves to the core (`App::meanwhile`). It counts until the app gives something else, also after Umodo has ended
/// and started again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Meanwhile {
    /// Something is under way that only the app itself can do, such as a timer that runs down. It isn't ended, and it starts
    /// with Umodo if that ended in the middle of it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub busy: bool,
    /// The app has something to do at this moment. It gets the event "due" with this moment as `at`, and is started for it if
    /// need be. If Umodo doesn't run then, it gets it right after the next start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// Contexts that hold from one moment to another.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<While>,
    /// Contexts that hold once there is enough of something in a track.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Limit>,
    /// The kinds of things that all of this was worked out from: "event". When something new is said about one of them, the app
    /// is started, and hears of it as it does while it runs. The same goes for its settings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub things: Vec<String>,
    /// The same for kinds of tracks: "food.meal".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<String>,
    /// A program of the app's own that is there as long as Umodo runs, also while the app doesn't, and what it is started with:
    /// `["C:/…/record.exe", "--umodo", "{door}"]`. `{door}` becomes the file that says where it finds Umodo, and the core's
    /// `helpers.rs` says what both tell each other then. The app hears the event "helper" when it comes or is gone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub helper: Vec<String>,
}

/// A context that holds from one moment to another: "calendar:now/Lunch".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct While {
    pub context: String,
    pub from: i64,
    /// Before this moment.
    pub to: i64,
}

impl While {
    pub fn new(context: impl Into<String>, from: i64, to: i64) -> While {
        While { context: context.into(), from, to }
    }
}

/// Enough time of a track since midnight. The core adds it up by itself: tracks such as "app.focus" change every few seconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Limit {
    /// The context that holds once it is enough. How many minutes there are becomes its value: "tracker:left" is then
    /// "tracker:left/25".
    pub context: String,
    /// The kind of the track, on all devices: "app.focus".
    pub track: String,
    /// So many minutes are enough.
    pub minutes: f64,
    /// Only records count that fit one of these. Without any, all do.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<Fits>,
    /// Records that fit one of these don't count.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<Fits>,
    /// Neither does time that somebody has said something about: a kind of track, and the info that its records need to have
    /// for it, as "tracker.project" and "project".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<(String, String)>,
    /// Shorter stretches don't count, in seconds. What is the same and goes on within a minute is one stretch.
    #[serde(skip_serializing_if = "is_zero")]
    pub shortest: f64,
}

fn is_zero(n: &f64) -> bool {
    *n == 0.0
}

/// Which info of a record is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum At {
    #[default]
    App,
    Title,
    Site,
    Document,
    Folder,
}

impl At {
    pub const ALL: [At; 5] = [At::App, At::Title, At::Site, At::Document, At::Folder];

    pub fn title(self) -> &'static str {
        ["App", "Title", "Site", "Document", "Folder"][self as usize]
    }

    /// The info that it looks at, by its name. A folder is part of the document's path.
    pub fn info(self) -> &'static str {
        ["app", "title", "site", "document", "document"][self as usize]
    }

    /// What somebody has written, as [`At::fits`] needs it.
    pub fn plain(has: &str) -> String {
        has.trim().to_lowercase().replace('\\', "/")
    }

    /// Whether a text of that info, in lower case, is what was asked for. A program has to be that one, a site that one or a part
    /// of it, and a folder one of those that the document is in. Of titles and documents, a part is enough.
    pub fn fits(self, has: &str, x: &str) -> bool {
        if has.is_empty() {
            return false;
        }
        match self {
            At::App => x == has,
            At::Title | At::Document => x.contains(has),
            At::Site => x == has || x.strip_suffix(has).is_some_and(|r| r.ends_with('.')),
            At::Folder => {
                let f = format!("{}/", has.trim_end_matches('/'));
                x.starts_with(&f) || x.contains(&format!("/{f}"))
            }
        }
    }
}

/// What a record has to have: that its document is in the folder "Work/Film".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fits {
    #[serde(rename = "where")]
    pub at: At,
    pub has: String,
}

impl Fits {
    pub fn new(at: At, has: impl Into<String>) -> Fits {
        Fits { at, has: has.into() }
    }
    /// `v`: the value of a record.
    pub fn is_of(&self, v: &Value) -> bool {
        self.at.fits(&At::plain(&self.has), &v[self.at.info()].as_str().unwrap_or("").to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_fits() {
        let v = json!({"app": "Blender", "title": "lighthouse.blend", "document": "C:/studio/Harbor Lights/3D/lighthouse.blend"});
        let f = |at: At, has: &str| Fits::new(at, has).is_of(&v);
        assert!(f(At::App, "blender") && !f(At::App, "blend"));
        assert!(f(At::Folder, "studio\\Harbor Lights") && !f(At::Folder, "studio/Harbor"));
        assert!(f(At::Document, "lighthouse") && !f(At::Title, "") && f(At::Title, "HOUSE"));
        let v = json!({"app": "Chrome", "site": "www.example.org"});
        assert!(Fits::new(At::Site, "example.org").is_of(&v) && !Fits::new(At::Site, "ample.org").is_of(&v));
    }

    #[test]
    fn nothing_is_nothing() {
        assert_eq!(serde_json::to_value(Meanwhile::default()).unwrap(), json!({}));
        let m = Meanwhile { at: Some(5), limits: vec![Limit { context: "a:b".into(), track: "app.focus".into(), minutes: 1.0, ..Default::default() }], ..Default::default() };
        assert_eq!(serde_json::from_value::<Meanwhile>(serde_json::to_value(&m).unwrap()).unwrap(), m);
        // What a newer app says besides is passed over.
        assert_eq!(serde_json::from_value::<Meanwhile>(json!({"busy": true, "later": 1})).unwrap(), Meanwhile { busy: true, ..Default::default() });
    }
}
