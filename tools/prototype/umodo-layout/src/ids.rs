//! Typed identifiers. Every id in a workspace comes from one counter, so ids
//! are unique across kinds and a tab id alone is enough to find a tab.

use serde::{Deserialize, Serialize};

macro_rules! id {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    )*};
}

id!(
    /// One operating-system window of Umodo.
    WindowId,
    /// An app area (aare): one rectangle of the app-level tiling.
    AreaId,
    /// A frame: the place where (part of) an app instance is shown inside an app tab.
    FrameId,
    /// A running app.
    InstanceId,
    /// An internal area (iare): one rectangle of an app's own tiling.
    IareId,
    /// A tab of any kind: app tab (atb), internal tab (itb) or panel tab (ptb).
    TabId,
    /// A section (psc) inside a panel tab.
    SectionId,
);
