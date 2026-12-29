//! What is kept, and what is never noted down. These are the user's rules; no program changes them by itself.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// For how long the records of a track are kept.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Keep {
    #[default]
    Always,
    /// Days, and only its hours after that.
    Days(u32),
    /// Only how much there was in each hour.
    Summary,
    /// Only the latest value, as long as Umodo runs.
    Memory,
    Never,
}

impl Keep {
    /// "always", "days 30", "summary", "memory", "never"
    pub fn read(s: &str) -> Option<Keep> {
        Some(match s.trim() {
            "always" | "keep" => Keep::Always,
            "summary" | "summaries" => Keep::Summary,
            "memory" => Keep::Memory,
            "never" => Keep::Never,
            s => Keep::Days(s.trim_start_matches("days").trim_end_matches("days").trim().parse().ok()?),
        })
    }
    pub fn text(&self) -> String {
        match self {
            Keep::Always => "always".into(),
            Keep::Days(n) => format!("days {n}"),
            Keep::Summary => "summary".into(),
            Keep::Memory => "memory".into(),
            Keep::Never => "never".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// By the name of a track, by its kind, or by the beginning of its kind: "body".
    pub keep: BTreeMap<String, Keep>,
    /// Programs of which nothing is noted down: "keepass.exe".
    pub apps: Vec<String>,
    /// Words in the title of a window: "private".
    pub titles: Vec<String>,
    /// Sites: "bank.example".
    pub sites: Vec<String>,
    /// Folders whose documents aren't named.
    pub folders: Vec<String>,
}

fn words(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => s.split([',', '\n']).map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect(),
        Some(Value::Array(a)) => a.iter().filter_map(|s| s.as_str()).map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

impl Rules {
    /// From the settings of trakore: `{"app.focus": "days 90", "without-apps": "keepass.exe", …}`.
    pub fn read(m: &Map<String, Value>) -> Rules {
        Rules {
            keep: m.iter().filter(|(k, _)| k.contains(['.', '/'])).filter_map(|(k, v)| Some((k.clone(), Keep::read(v.as_str()?)?))).collect(),
            apps: words(m.get("without-apps")),
            titles: words(m.get("without-titles")),
            sites: words(m.get("without-sites")),
            folders: words(m.get("without-folders")).into_iter().map(|f| f.replace('\\', "/")).collect(),
        }
    }

    /// The most exact rule counts.
    pub fn keep(&self, track: &str) -> Keep {
        let kind = track.rsplit('/').next().unwrap_or(track);
        let first = kind.split('.').next().unwrap_or(kind);
        self.keep.get(track).or_else(|| self.keep.get(kind)).or_else(|| self.keep.get(first)).copied().unwrap_or_default()
    }

    /// Whether nothing may be noted down about a window.
    pub fn leaves_out(&self, app: &str, title: &str, document: &str, site: &str) -> bool {
        let (app, title, document, site) = (app.to_lowercase(), title.to_lowercase(), document.to_lowercase().replace('\\', "/"), site.to_lowercase());
        self.apps.iter().any(|a| app == *a || app.strip_suffix(".exe") == Some(a))
            || self.titles.iter().any(|t| title.contains(t))
            || !site.is_empty() && self.sites.iter().any(|s| site == *s || site.ends_with(&format!(".{s}")))
            || !document.is_empty() && self.folders.iter().any(|f| document.starts_with(&format!("{}/", f.trim_end_matches('/'))))
    }
}
