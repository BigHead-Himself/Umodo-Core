//! Edge panels. An app has up to four app-level panels (aepn) and every view
//! inside it has up to four internal ones (iepn). Both use these types.

use crate::geom::Edge;
use crate::ids::{SectionId, TabId};
use crate::tabs::{Tab, TabStack};
use serde::{Deserialize, Serialize};

/// What an open panel does to the content beside it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelMode {
    /// Compresses the content.
    #[default]
    Pushy,
    /// Covers the content without changing it.
    Flying,
}

/// The two tab strips of a panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strip {
    /// Panel back (pbk): along the outer edge of the panel.
    #[default]
    Back,
    /// Panel reel (prl): at an end of the panel.
    Reel,
}

/// Which panels reach into the corners where two panels meet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CornerOwner {
    /// Left and right panels take the full height; top and bottom fit between them.
    #[default]
    Sides,
    /// Top and bottom panels take the full width; left and right fit between them.
    Ends,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: SectionId,
    pub title: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelTab {
    pub id: TabId,
    pub title: String,
    #[serde(default)]
    pub strip: Strip,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_hue: Option<f32>,
    #[serde(default)]
    pub sections: Vec<Section>,
}

impl Tab for PanelTab {
    fn id(&self) -> TabId {
        self.id
    }
    fn pinned(&self) -> bool {
        self.pinned
    }
    fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub edge: Edge,
    #[serde(default)]
    pub open: bool,
    /// Distance the open panel reaches from its edge.
    #[serde(default = "default_size")]
    pub size: f32,
    #[serde(default)]
    pub mode: PanelMode,
    #[serde(default = "default_min")]
    pub min: f32,
    #[serde(default = "default_max")]
    pub max: f32,
    /// A panel that is not collapsible is always open.
    #[serde(default = "yes")]
    pub collapsible: bool,
    /// Rows of the reel that show (in a top or bottom panel: columns).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub reel_rows: u8,
    /// The first row (or column) of the reel that shows.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reel_scroll: u16,
    /// How far the back is scrolled, in points.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub back_scroll: f32,
    pub stack: TabStack<PanelTab>,
}

pub fn default_size() -> f32 {
    220.0
}

fn default_min() -> f32 {
    80.0
}

fn default_max() -> f32 {
    640.0
}

fn yes() -> bool {
    true
}

fn one() -> u8 {
    1
}

fn is_one(n: &u8) -> bool {
    *n == 1
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

fn is_nothing(x: &f32) -> bool {
    *x == 0.0
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

impl Panel {
    pub fn is_open(&self) -> bool {
        self.open || !self.collapsible
    }

    pub fn clamped_size(&self) -> f32 {
        self.size.clamp(self.min, self.max.max(self.min))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PanelSet {
    #[serde(default)]
    pub corners: CornerOwner,
    #[serde(default)]
    pub panels: Vec<Panel>,
}

impl PanelSet {
    pub fn is_empty(&self) -> bool {
        self.panels.is_empty()
    }

    pub fn get(&self, edge: Edge) -> Option<&Panel> {
        self.panels.iter().find(|p| p.edge == edge)
    }

    pub fn get_mut(&mut self, edge: Edge) -> Option<&mut Panel> {
        self.panels.iter_mut().find(|p| p.edge == edge)
    }

    pub fn check(&self) -> Result<(), String> {
        for (i, p) in self.panels.iter().enumerate() {
            if self.panels[..i].iter().any(|q| q.edge == p.edge) {
                return Err(format!("two panels on the {:?} edge", p.edge));
            }
            if p.stack.is_empty() {
                return Err(format!("the {:?} panel has no tabs", p.edge));
            }
            p.stack.check()?;
            if !(p.size.is_finite() && p.size >= 0.0) {
                return Err(format!("the {:?} panel has size {}", p.edge, p.size));
            }
            if p.reel_rows == 0 {
                return Err(format!("the reel of the {:?} panel shows no rows", p.edge));
            }
            if !(p.back_scroll.is_finite() && p.back_scroll >= 0.0) {
                return Err(format!("the back of the {:?} panel is scrolled by {}", p.edge, p.back_scroll));
            }
        }
        Ok(())
    }
}
