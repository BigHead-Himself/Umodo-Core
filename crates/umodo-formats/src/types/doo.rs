//! Doos: what describes one (`.udoo`), groups of them (`.udoos`), sets of hotkeys (`.ukeys`), triggers (`.uwhen`).

use super::common::{Duration, Head, OneOrMany, Things, form, words};
use super::metal::{Layout, Part, Tiles, check_metal};
use super::run::{Context, Day, Does, Hotkey, Input, Output, check_context, check_does, check_hotkey};
use crate::schema::{Grade, Problem};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

form! {
    /// Describes the code file beside it, so that it can be used as a node, in menus, for effects and with hotkeys:
    /// `rename.py.udoo` belongs to rename.py.
    Doo {
        #[serde(flatten)]
        head: Head,
        ;
        /// What it is good for. Umodo offers it there.
        good_for: Vec<GoodFor>,
        /// What it takes.
        inputs: Vec<Input>,
        /// What it gives.
        outputs: Vec<Output>,
        /// How it is started, if not in the usual way for a file of its kind.
        runs: Option<Runs>,
        /// How its controls lie: {"holds": "width"} is the control of the input called "width". Without it, there is one
        /// per row.
        metal: Option<Tiles<Part>>,
        /// What it wants to be allowed to do. The user is asked once.
        asks: Vec<String>,
        /// "windows", "linux", "macos", "android", "ios", if it doesn't run everywhere.
        systems: Vec<String>,
        /// Contexts that it only makes sense in.
        when: Vec<Context>,
        /// Examples, for people and AIs, that Umodo also tests it with.
        examples: Vec<Example>,
    }

    /// How a doo is started and spoken to.
    Runs {
        ;
        /// The program and what is passed to it: ["python", "{doo}", "--width", "{width}"]. {doo} is the code file, and
        /// other names in { } are inputs.
        command: Vec<String>,
        /// How it gets its inputs and gives its outputs.
        talks: Option<Talks>,
        /// It keeps running, and gets a line for each call.
        stays: bool,
        /// The longest that it may take.
        within: Option<Duration>,
        /// The folder that it starts in: "{folder}" is that of the first file it is given.
        r#in: Option<String>,
        /// What must be installed: ["python>=3.11", "pillow"].
        needs: Vec<String>,
        /// Other programs for some systems.
        on: BTreeMap<String, Vec<String>>,
    }

    Example {
        /// Its inputs.
        with: Map<String, Value>,
        ;
        /// The outputs that it should give.
        gives: Map<String, Value>,
        about: Option<String>,
    }

    /// Doos that are wired together, and can be used like one.
    Doos {
        #[serde(flatten)]
        head: Head,
        /// The doos in it.
        nodes: Things<Node>,
        ;
        /// What flows from one to the other.
        wires: Things<Wire>,
        /// What the group takes. A wire from "in.files" brings the input called "files" to a node.
        inputs: Vec<Input>,
        /// What it gives. A wire to "out.picture" brings a node's output to the output called "picture".
        outputs: Vec<Output>,
        good_for: Vec<GoodFor>,
        metal: Option<Tiles<Part>>,
    }

    /// A doo in a group.
    Node {
        /// Its name in this group, which the wires use.
        node: String,
        ;
        /// What it runs.
        does: Option<Does>,
        /// Values for its inputs that no wire brings.
        with: Map<String, Value>,
        /// Where it is drawn.
        at: Option<[f64; 2]>,
        size: Option<[f64; 2]>,
        /// It is skipped, and passes on what it gets.
        off: bool,
        title: Option<String>,
        about: Option<String>,
    }

    /// A wire: from an output to an input.
    Wire {
        /// "resize.picture": the output called "picture" of the node called "resize".
        from: String,
        /// "upload.file": the input called "file" of the node called "upload".
        to: String,
    }

    /// A set of hotkeys. A program brings its own; the changes that the user makes are kept in a set of the user's.
    Keys {
        #[serde(flatten)]
        head: Head,
        /// The hotkeys.
        keys: Things<Hotkey>,
        ;
        /// Changes to the hotkeys of other sets, by their ids.
        changes: Things<Change>,
        /// Contexts that hold for all hotkeys here.
        when: Vec<Context>,
        /// Turned off.
        off: bool,
    }

    /// What the user changed about a hotkey that a program brings. Only what is different is here.
    Change {
        /// The set and the hotkey: "boxcore/new-box".
        of: String,
        #[serde(flatten)]
        to: Hotkey,
    }

    /// A trigger: when something happens, something runs.
    When {
        #[serde(flatten)]
        head: Head,
        /// What it waits for.
        on: Listener,
        /// What runs then.
        does: Does,
        ;
        /// Only if all of these hold.
        when: Vec<Context>,
        /// Different things in different cases. The first one whose contexts all hold runs; `does` runs if none of them
        /// does.
        cases: Vec<Case>,
        /// It runs at most once in this time.
        rest: Option<Duration>,
        /// The user is asked first, and it only runs if they say so.
        asks_first: bool,
        /// Turned off.
        off: bool,
    }

    /// What a trigger does in a certain case.
    Case {
        /// What runs then. An empty list does nothing.
        does: Does,
        ;
        /// All of these have to hold.
        when: Vec<Context>,
        /// "If it is a weekday". Without it, the case is called after its contexts.
        title: Option<String>,
    }

    /// What a trigger waits for. One of the first six keys says what.
    Listener {
        ;
        /// A time of the day: "18:00".
        at: Option<String>,
        /// Again and again after this time: "1h".
        every: Option<Duration>,
        /// A track of trakore whose latest value begins to be what `is` says.
        track: Option<String>,
        /// Items that a search begins to find: "@file path:Downloads ext:pdf".
        finds: Option<String>,
        /// Something that a program announces: "drawdoo:saved".
        event: Option<String>,
        /// A program that listens by itself, and says a line whenever it happens.
        program: Option<Does>,
        /// For `track`: what the value must be: ">10m", "blender.exe".
        is: Option<Value>,
        /// For `track`: it must have been so for this long.
        r#for: Option<Duration>,
        /// For `at` and `every`: on these days.
        days: Vec<Day>,
        /// On these systems.
        system: Option<OneOrMany>,
    }
}

words! {
    GoodFor {
        /// A node: it has inputs and outputs that can be wired. Its tag is nodoo.
        Node,
        /// A menu item: it has controls. Its tag is menoo.
        Menu,
        /// An effect: it changes data, mostly pictures and video. Its tag is fexdoo.
        Effect,
        /// A hotkey: it needs nothing that somebody has to type in first. Its tag is hotdoo.
        Hotkey,
    }
    Talks {
        /// One JSON object with the inputs on its standard input, one with the outputs on its standard output.
        Json,
        /// The inputs are in its command, and what it prints is its only output.
        Args,
        /// Nothing goes in or out.
        Nothing,
    }
}

impl GoodFor {
    /// The tag that a doo gets for it.
    pub fn tag(self) -> &'static str {
        match self {
            GoodFor::Node => "nodoo",
            GoodFor::Menu => "menoo",
            GoodFor::Effect => "fexdoo",
            GoodFor::Hotkey => "hotdoo",
        }
    }
}

fn twice<'a>(names: impl Iterator<Item = &'a str>, what: &str, at: &str, out: &mut Vec<Problem>) {
    let mut seen = HashSet::new();
    for (i, n) in names.enumerate() {
        if !seen.insert(n) {
            out.push(Problem { grade: Grade::Wrong, at: format!("{at}/{i}"), say: format!("there is another {what} called \"{n}\"") });
        }
    }
}

/// The names that `holds` uses must be inputs or outputs.
fn check_holds(metal: &Option<Tiles<Part>>, inputs: &[Input], outputs: &[Output], out: &mut Vec<Problem>) {
    let Some(m) = metal else { return };
    check_metal(m, "/metal", out);
    let names: Vec<&str> = inputs.iter().map(|i| i.input.as_str()).chain(outputs.iter().map(|o| o.output.as_str())).collect();
    for (at, p) in m.slots() {
        if let Some(n) = p.text(super::metal::Control::Holds).filter(|n| !names.contains(n)) {
            let near = crate::query::words::closest(n, names.iter().copied()).map_or(String::new(), |c| format!("; did you mean \"{c}\"?"));
            out.push(Problem { grade: Grade::Wrong, at: format!("/metal{at}/holds"), say: format!("no input or output is called \"{n}\"{near}") });
        }
    }
}

impl Doo {
    pub fn check(&self, out: &mut Vec<Problem>) {
        twice(self.inputs.iter().map(|i| i.input.as_str()), "input", "/inputs", out);
        twice(self.outputs.iter().map(|i| i.output.as_str()), "output", "/outputs", out);
        check_holds(&self.metal, &self.inputs, &self.outputs, out);
        if let Some(r) = &self.runs {
            for (i, c) in r.command.iter().enumerate() {
                for h in crate::pattern::holes(c).into_iter().filter(|h| !["doo", "folder"].contains(&h.as_str()) && !self.inputs.iter().any(|x| x.input == *h))
                {
                    out.push(Problem { grade: Grade::Wrong, at: format!("/runs/command/{i}"), say: format!("no input is called \"{h}\"") });
                }
            }
        }
        for (i, e) in self.examples.iter().enumerate() {
            for k in e.with.keys().filter(|k| !self.inputs.iter().any(|x| x.input == **k)) {
                out.push(Problem { grade: Grade::Wrong, at: format!("/examples/{i}/with/{k}"), say: format!("no input is called \"{k}\"") });
            }
        }
        self.when.iter().enumerate().for_each(|(i, c)| check_context(c, &format!("/when/{i}"), out));
    }
}

impl Doos {
    pub fn check(&self, out: &mut Vec<Problem>) {
        twice(self.nodes.good().map(|n| n.node.as_str()), "node", "/nodes", out);
        for (i, n) in self.nodes.each() {
            if n.node == "in" || n.node == "out" || n.node.contains('.') {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: format!("/nodes/{i}/node"),
                    say: "\"in\" and \"out\" are the group itself, and a name can't have a dot".into(),
                });
            }
            if let Some(d) = &n.does {
                check_does(d, &format!("/nodes/{i}/does"), out);
            }
        }
        // Which nodes each one needs, to find circles.
        let mut needs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (i, w) in self.wires.each() {
            for (word, end, own) in [("from", &w.from, "in"), ("to", &w.to, "out")] {
                let node = end.split_once('.').map_or(end.as_str(), |e| e.0);
                if node != own && !self.nodes.good().any(|n| n.node == node) {
                    out.push(Problem { grade: Grade::Wrong, at: format!("/wires/{i}/{word}"), say: format!("no node is called \"{node}\"") });
                }
            }
            let name = |s: &'_ str| s.split_once('.').map_or(s.len(), |e| e.0.len());
            needs.entry(&w.to[..name(&w.to)]).or_default().push(&w.from[..name(&w.from)]);
        }
        fn circle<'a>(n: &'a str, needs: &BTreeMap<&'a str, Vec<&'a str>>, path: &mut Vec<&'a str>, done: &mut HashSet<&'a str>) -> Option<String> {
            if let Some(i) = path.iter().position(|p| *p == n) {
                return Some(path[i..].iter().rev().chain([&path[path.len() - 1]]).copied().collect::<Vec<_>>().join(" → "));
            }
            if !done.insert(n) {
                return None;
            }
            path.push(n);
            let found = needs.get(n).into_iter().flatten().find_map(|m| circle(m, needs, path, done));
            path.pop();
            found
        }
        let mut done = HashSet::new();
        if let Some(c) = needs.keys().find_map(|n| circle(n, &needs, &mut vec![], &mut done)) {
            out.push(Problem { grade: Grade::Wrong, at: "/wires".into(), say: format!("the wires go in a circle: {c}") });
        }
        check_holds(&self.metal, &self.inputs, &self.outputs, out);
    }
}

impl Keys {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let mut seen: Vec<(String, &Vec<Context>, usize)> = vec![];
        for (i, k) in self.keys.each() {
            check_hotkey(k, &format!("/keys/{i}"), out);
            let name = k.hotkey.as_deref().and_then(|h| crate::keys::Keys::read(h).ok()).map(|h| h.to_string()).or(k.hotstring.clone());
            let Some(name) = name.filter(|_| !k.off) else { continue };
            // The same keys can do several things only if their contexts or their types differ.
            let name = format!("{name} {:?}", k.r#type.unwrap_or_default());
            if let Some((_, _, j)) = seen.iter().find(|s| s.0 == name && s.1 == &k.when) {
                out.push(Problem {
                    grade: Grade::Odd,
                    at: format!("/keys/{i}"),
                    say: format!("the same keys in the same contexts as /keys/{j}; only the first of them runs"),
                });
            }
            seen.push((name, &k.when, i));
        }
        self.when.iter().enumerate().for_each(|(i, c)| check_context(c, &format!("/when/{i}"), out));
    }
}

impl When {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let o = &self.on;
        let kinds: Vec<&str> = [
            ("at", o.at.is_some()),
            ("every", o.every.is_some()),
            ("track", o.track.is_some()),
            ("finds", o.finds.is_some()),
            ("event", o.event.is_some()),
            ("program", o.program.is_some()),
        ]
        .into_iter()
        .filter(|x| x.1)
        .map(|x| x.0)
        .collect();
        if kinds.len() != 1 {
            out.push(Problem {
                grade: Grade::Wrong,
                at: "/on".into(),
                say: format!(
                    "needs exactly one of at, every, track, finds, event, program{}",
                    if kinds.is_empty() { String::new() } else { format!(", but has {}", kinds.join(" and ")) }
                ),
            });
        }
        if o.track.is_some() != o.is.is_some() {
            out.push(Problem { grade: Grade::Wrong, at: "/on".into(), say: "`track` and `is` belong together: the track, and what its value must be".into() });
        }
        if let Some(f) = &o.finds {
            crate::query::parse(f).hints.into_iter().for_each(|h| out.push(Problem { grade: Grade::Odd, at: "/on/finds".into(), say: h.say }));
        }
        check_does(&self.does, "/does", out);
        self.when.iter().enumerate().for_each(|(i, c)| check_context(c, &format!("/when/{i}"), out));
        for (n, c) in self.cases.iter().enumerate() {
            check_does(&c.does, &format!("/cases/{n}/does"), out);
            c.when.iter().enumerate().for_each(|(i, c)| check_context(c, &format!("/cases/{n}/when/{i}"), out));
        }
    }
}
