//! The catalogue of apps: what each app is made of. It is data, read from a
//! YAML file, and stands in for the manifests that real apps will ship.

use crate::geom::{Axis, Edge};
use crate::panels::{PanelMode, Strip, default_size};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppCatalog {
    pub apps: Vec<AppDef>,
}

impl AppCatalog {
    pub fn app(&self, id: &str) -> Option<&AppDef> {
        self.apps.iter().find(|a| a.id == id)
    }

    pub fn from_yaml(text: &str) -> Result<Self, String> {
        serde_norway::from_str(text).map_err(|e| e.to_string())
    }
}

/// Where the code of an app runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Host {
    /// No code: the shell draws a placeholder.
    #[default]
    Placeholder,
    /// The app runs on its own thread inside the shell's process.
    Thread,
    /// The app runs as a separate process.
    Process,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppDef {
    pub id: String,
    pub name: String,
    /// Hue of the app's tabs, 0 to 360.
    #[serde(default)]
    pub hue: f32,
    #[serde(default)]
    pub host: Host,
    /// For `host: process`: the program to start, looked for beside Umodo,
    /// and its arguments.
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// The kinds of internal area the app offers.
    #[serde(default)]
    pub iares: Vec<IareDef>,
    /// How the internal areas are arranged when the app opens.
    /// Without it the app opens with its first kind alone.
    #[serde(default)]
    pub layout: Option<Template>,
    /// App-level edge panels (aepn).
    #[serde(default)]
    pub panels: Vec<PanelDef>,
}

impl AppDef {
    pub fn iare(&self, id: &str) -> Option<&IareDef> {
        self.iares.iter().find(|i| i.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IareDef {
    pub id: String,
    pub name: String,
    /// May this kind be open more than once in one instance of the app?
    #[serde(default)]
    pub multiple: bool,
    /// May a tab of this kind be dragged into another instance of the same app?
    #[serde(default)]
    pub movable: bool,
    /// Internal edge panels (iepn) that come with this kind.
    #[serde(default)]
    pub panels: Vec<PanelDef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelDef {
    pub edge: Edge,
    #[serde(default)]
    pub open: bool,
    #[serde(default = "default_size")]
    pub size: f32,
    #[serde(default)]
    pub mode: PanelMode,
    pub tabs: Vec<PanelTabDef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelTabDef {
    pub title: String,
    #[serde(default)]
    pub strip: Strip,
    #[serde(default)]
    pub sections: Vec<String>,
}

/// An arrangement of internal areas, written like a tiling but with the kind
/// of each area in place of an id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Template {
    Leaf(String),
    Split { axis: Axis, children: Vec<TemplateChild> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateChild {
    pub frac: f32,
    pub node: Template,
}
