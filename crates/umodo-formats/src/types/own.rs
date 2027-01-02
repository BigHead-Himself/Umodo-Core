//! Files that only Umodo writes: recordings, spaces, the main folder, packages, settings.

use super::common::{Head, Link, OneOrMany, Things, form, words};
use super::run::{Does, Holds, Input};
use super::track::Moment;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

form! {
    /// A recording that is given to an AI (a recodoo), or made into a video (a showdoo). It keeps a stretch of the tracks
    /// that trakore records, and the recordings of the screen and the voice beside it.
    Recording {
        #[serde(flatten)]
        head: Head,
        /// When it began.
        from: String,
        ;
        /// Without it, it isn't over yet.
        to: Option<String>,
        id: Option<String>,
        /// The tracks that are kept for it: "pc-main/core/app.focus".
        tracks: Vec<String>,
        /// When it was paused: from, to.
        pauses: Vec<[String; 2]>,
        /// The recordings beside it.
        media: Vec<Recorded>,
        /// What was said: a file, or the text.
        said: Option<String>,
        /// What it came to: a summary for people.
        summary: Option<String>,
        /// The task as an AI wrote it down, for one that is done in two steps.
        task: Option<Link>,
        /// The folders that it is about, with their branches.
        places: Vec<WorkPlace>,
        /// The AIs that work on it, in this order.
        ai: Vec<Worker>,
        /// Files, pictures and pages that belong to it.
        files: Vec<Link>,
        /// Words that were said to the program rather than to the AI: "make issues".
        commands: Vec<String>,
        /// The issues that were filed for it.
        issues: Vec<String>,
        /// What was done in the end: commits, branches, files.
        done: Vec<Done>,
        /// For a showdoo: what the video is like.
        video: Map<String, Value>,
    }

    Recorded {
        /// The file.
        file: Link,
        /// "screen", "voice", "camera", or the name of a monitor.
        shows: String,
        ;
        /// When its first moment was.
        from: Option<String>,
        /// Its length in seconds.
        length: Option<f64>,
        /// The part of the screen: left, top, width, height.
        area: Option<[f64; 4]>,
        /// The words, each with when it was said, in a track.
        words: Option<Link>,
    }

    WorkPlace {
        ;
        /// Without it, only its name is known, as `title`.
        folder: Option<String>,
        branch: Option<String>,
        /// Its address on GitHub or elsewhere.
        web: Option<String>,
        title: Option<String>,
    }

    Worker {
        /// What it does: "write the task", "do the task", or "write and do the task" for one that does both.
        does: String,
        ;
        model: Option<String>,
        /// How hard it thinks.
        effort: Option<String>,
        account: Option<String>,
        /// The conversation, by its id.
        session: Option<String>,
    }

    Done {
        ;
        commit: Option<String>,
        branch: Option<String>,
        file: Option<Link>,
        web: Option<String>,
        about: Option<String>,
    }

    /// Says that the folder above is a space, and which one.
    Space {
        #[serde(flatten)]
        head: Head,
        /// Its id, which it keeps when it is renamed, moved or copied to another computer.
        id: String,
        ;
        made: Option<String>,
        /// The ids of spaces that became part of it. Links that were made there still work.
        was: Vec<String>,
        /// It was copied from this space.
        copy_of: Option<String>,
        /// The drawdoo that opens with it: its path from the folder of the space.
        draw: Option<String>,
    }

    /// What this computer runs: the main folder's umodo.json.
    Main {
        #[serde(flatten)]
        head: Head,
        /// The name of this device, which names its folders in the logs of Umodex and trakore.
        device: String,
        /// The version of the core that runs.
        core: String,
        ;
        /// The computer that this folder was set up on. On another one, Umodo asks for a new name.
        machine: Option<String>,
        /// The version of each package that runs.
        packages: BTreeMap<String, String>,
        /// How many older versions are kept.
        keep: Option<u32>,
        /// Where the user's folders are.
        profiles: Vec<Profile>,
        /// The profile that opens.
        profile: Option<String>,
    }

    Profile {
        profile: String,
        folder: Link,
    }

    /// What a profile uses. A computer that opens it installs what is missing.
    Setup {
        #[serde(flatten)]
        head: Head,
        uses: Things<Uses>,
    }

    /// A package that is used.
    Uses {
        /// Its name.
        package: String,
        ;
        /// The version that is needed, like ">=1.2".
        version: Option<String>,
        /// Where it comes from, if not from Umodo's own catalog.
        web: Option<String>,
        off: bool,
        /// What it asked for and isn't allowed to do.
        denies: Vec<String>,
        /// It stays at the version that it has, and isn't updated by itself.
        keeps: bool,
    }

    /// Settings: only those that are different from how they come.
    Settings {
        #[serde(flatten)]
        head: Head,
        /// What they are of: "core", "drawdoo", "plugin/tidy-tabs".
        of: String,
        ;
        /// The settings, by their names: {"canvas/grid": true}.
        set: Map<String, Value>,
        /// Settings that hold only under some conditions: on one device, or on one system. They go before those in `set`, and
        /// those of a device before those of a system.
        when: Vec<SetWhen>,
    }

    SetWhen {
        when: Holds,
        set: Map<String, Value>,
    }

    /// What a package is and brings: its manifest.json.
    Package {
        #[serde(flatten)]
        head: Head,
        /// Its name, small letters, digits and hyphens: "tidy-tabs". What it brings is called "tidy-tabs:…".
        package: String,
        r#type: PackageType,
        /// Its own version.
        version: String,
        ;
        /// The version of the core that it needs, like ">=1.5".
        core: Option<String>,
        /// Other packages that it needs, with their versions.
        requires: BTreeMap<String, String>,
        /// What is started, for each system: {"windows-x64": ["code/tidy.exe"], "any": ["python", "code/tidy.py"]}.
        /// Without it, the package only holds data.
        runs: BTreeMap<String, Vec<String>>,
        /// When it is started. Without it, when something of it is used.
        starts: Option<Starts>,
        /// What it wants to be allowed to do. The user is asked when it is installed.
        asks: Vec<String>,
        /// Inner areas that it brings.
        areas: Vec<Brings>,
        /// Sections of panels.
        sections: Vec<Brings>,
        /// Contexts for hotkeys and triggers.
        contexts: Vec<Brings>,
        /// Doos that are part of the program rather than files.
        doos: Vec<Brings>,
        /// Things that it announces, for triggers.
        events: Vec<Brings>,
        /// Kinds of items that it brings, and their infos.
        items: Vec<Brings>,
        /// What it adds to places that others offer.
        adds: Vec<Adds>,
        /// Places that others can add something to.
        offers: Vec<Brings>,
        /// Its settings.
        settings: Vec<Input>,
        /// The types of files that it opens: ["draw", "png"].
        opens: Vec<String>,
        /// The formats that it reads and writes, and the versions of their meaning: {"draw": 1}.
        formats: BTreeMap<String, u32>,
        /// Whether it takes on the user's theme.
        themed: Option<Themed>,
    }

    /// Something that a package brings.
    Brings {
        /// Its name.
        name: String,
        ;
        title: Option<String>,
        about: Option<String>,
        icon: Option<String>,
        /// What it takes, for doos and contexts.
        inputs: Vec<Input>,
        /// What it gives.
        outputs: Vec<super::run::Output>,
        /// The file that describes it.
        file: Option<String>,
    }

    /// Something that a package adds to a place that another one offers.
    Adds {
        /// The place: "idex:box-menu". "umodo:saved-workspaces" is at the top of a window, right of the button for saved workspaces.
        to: String,
        ;
        title: Option<String>,
        icon: Option<String>,
        does: Option<Does>,
        /// Default metal that is shown there.
        metal: Option<super::metal::Tiles<super::metal::Part>>,
        when: Vec<super::run::Context>,
        /// Things with a smaller number come first.
        order: Option<f64>,
    }

    /// Something that Umodo wrote outside of its own folder, so that it can be taken away again.
    Entry {
        /// What it is: "registry", "file", "shortcut", "service", "file-type".
        entry: String,
        /// Where it is.
        at: String,
        ;
        time: Option<Moment>,
        /// What it is for.
        about: Option<String>,
        /// What Umodo wrote there.
        holds: Option<Value>,
        /// What was there before.
        was: Option<Value>,
        /// The package that it belongs to.
        package: Option<String>,
        /// It has been taken away.
        gone: bool,
        systems: Option<OneOrMany>,
    }

    /// The first line of a list of such entries.
    EntryHead {
        #[serde(flatten)]
        head: Head,
    }
}

/// A recording that an AI works from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Recodoo(pub Recording);

/// A recording that is made into a video.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Showdoo(pub Recording);

words! {
    PackageType { App, Plugin, Service, Bridge, Companion, Assets }
    Starts { WhenUsed, WithUmodo }
    Themed { Themed, Partly, Own }
}
