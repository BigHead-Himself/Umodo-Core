//! Umodo's flexible UI as plain data.
//!
//! This crate knows nothing about drawing. It holds the layout (windows,
//! areas, tabs, panels), the commands that change it, the rules it must
//! satisfy, and the geometry that turns it into rectangles. The shell draws
//! those rectangles and turns gestures into commands.

pub mod catalog;
pub mod check;
pub mod geom;
pub mod ids;
pub mod model;
pub mod ops;
pub mod panels;
pub mod plan;
pub mod session;
pub mod tabs;
pub mod tiling;

pub use catalog::{AppCatalog, AppDef, Host, IareDef};
pub use geom::{Axis, Corner, Dir, Edge, Rect};
pub use ids::*;
pub use model::*;
pub use ops::{Command, TabTarget};
pub use plan::{AreaPlan, BarPlan, FramePlan, IarePlan, Metrics, PanelPlan, SectionPlan, SplitterPlan, TabRect, WindowPlan, plan_window};
pub use panels::{CornerOwner, Panel, PanelMode, PanelSet, PanelTab, Section, Strip};
pub use session::Session;
pub use tabs::{Tab, TabBar, TabStack, Visibility};
pub use tiling::{Splitter, Tiling};
