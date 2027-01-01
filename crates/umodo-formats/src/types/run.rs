//! What runs, when, and with what: calls of doos, hotkeys and the contexts in which they hold.

use super::common::{Duration, Infos, OneOrMany, form, words};
use crate::keys::Keys;
use crate::schema::{Grade, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What runs: the name or path of a doo ("rename.py", "umodo:copy"), or an object whose first key says what kind of thing
/// it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Does {
    Doo(String),
    With(Box<Call>),
    /// Several, one after the other.
    Several(Vec<Does>),
}

impl Default for Does {
    fn default() -> Self {
        Does::Doo(String::new())
    }
}

impl From<&str> for Does {
    fn from(s: &str) -> Does {
        Does::Doo(s.into())
    }
}

form! {
    /// A call. One of the first eight keys says what is called.
    Call {
        ;
        /// A doo: a code file, a program, or one that a program brings ("boxcore:new-box").
        doo: Option<String>,
        /// A group of doos, by its .udoos file.
        doos: Option<String>,
        /// Shows a menu, by its .umenu file.
        menu: Option<String>,
        /// Presses keys: "Ctrl+C", or several after each other: "Ctrl+A Ctrl+C".
        send: Option<String>,
        /// Types a text.
        types: Option<String>,
        /// Opens a file, a folder, a program or a page.
        open: Option<String>,
        /// Shows what a search finds: a .seek file, or the text of a search.
        seek: Option<String>,
        /// Restores a workspace, by its .uwork file. One of an app or of an area with its folder: "app-explorer/Reading.uwork".
        workspace: Option<String>,
        /// Values for its inputs. "{selection}" stands for what is selected, "=…" for a formula.
        with: Map<String, Value>,
    }

    /// Conditions; all that are named must hold.
    Holds {
        ;
        /// The program in front: "blender.exe", or several of which one is.
        app: Option<OneOrMany>,
        /// Text in the title of the window in front. * and ? work as in a search.
        window: Option<String>,
        /// The area of Umodo under the mouse: "Explorer/Contents".
        area: Option<String>,
        /// Whether the cursor is in a field for text.
        text_field: Option<bool>,
        /// The latest value on a track of trakore, compared as in a search: {"track": "app.idle", "is": ">5m"}.
        track: Option<String>,
        /// A variable that doos and hotkeys can set.
        variable: Option<String>,
        /// What the track or the variable must be: "draw", ">5", "3..5". Without it, anything but nothing, false or 0.
        is: Option<Value>,
        /// Between two times of the day: ["22:00", "06:00"].
        hours: Option<[String; 2]>,
        /// On these days.
        days: Vec<Day>,
        /// "windows", "linux", "macos", "android" or "ios", or several of them.
        system: Option<OneOrMany>,
        /// The name of the device, as `umodo.json` says it, or several of which it is one.
        device: Option<OneOrMany>,
        /// A formula over the infos of what is selected, like "rating > 3".
        r#if: Option<String>,
        /// What must not hold.
        not: Option<Box<Context>>,
    }

    /// A hotkey: keys, and what they run in which contexts. `hotkey` is pressed, `hotstring` is typed.
    Hotkey {
        ;
        /// The keys, the held ones first: "Ctrl+Shift+G", "CapsLock+D", "LAlt+LMouse". Any key can be held. [KeyG] is
        /// the key in that place, whatever is printed on it.
        hotkey: Option<String>,
        /// Letters that are typed: "##", "btw".
        hotstring: Option<String>,
        /// Its name, so that a user's own set can change it.
        id: Option<String>,
        /// "press" if left out.
        r#type: Option<HotkeyType>,
        /// What it runs.
        does: Option<Does>,
        /// What it runs when pressed twice, for the type "twice".
        does_twice: Option<Does>,
        /// What it runs when it is let go, for the type "drag".
        does_after: Option<Does>,
        /// Contexts that must all hold. For one or the other, there are two hotkeys.
        when: Vec<Context>,
        /// How long it waits for the second press ("twice"), or how quick the press must be ("quick").
        within: Option<Duration>,
        /// For "quick": how far the mouse may move meanwhile, in points.
        still: Option<f64>,
        /// For "loop": the time between two runs.
        every: Option<Duration>,
        /// For "loop": the most runs. Without it, until the key is released.
        times: Option<u32>,
        /// For a hotstring: what must be typed after it, or "nothing" to run at once. Without it, a space or
        /// punctuation.
        then: Option<String>,
        /// The keys also do what they usually do.
        passes: bool,
        /// For a hotkey of a menu: the menu stays open, and shows what has changed.
        stays: bool,
        /// Turned off.
        off: bool,
        /// Its name for people. Without it, the keys and the type: "Ctrl+G (Press)".
        title: Option<String>,
        /// What it is for.
        about: Option<String>,
        infos: Infos,
    }

    /// Something that a doo takes or gives, or a setting. The values that it can have, and how its control looks.
    Input {
        /// Its name, as the code knows it.
        input: String,
        #[serde(flatten)]
        value: ValueSpec,
    }

    /// Something that a doo gives.
    Output {
        /// Its name, as the code knows it.
        output: String,
        #[serde(flatten)]
        value: ValueSpec,
    }

    /// What values something can have.
    #[schemars(inline)]
    ValueSpec {
        ;
        /// What people see.
        title: Option<String>,
        /// What it is for, for people and AIs.
        about: Option<String>,
        /// "text" if left out.
        r#type: Option<crate::value::Kind>,
        /// Several values.
        many: bool,
        /// It must have a value.
        needed: bool,
        /// Its value at first.
        default: Option<Value>,
        /// Where its value comes from if nobody gives it one: "{selection}", "{clipboard}", "{folder}", "=…".
        from: Option<String>,
        min: Option<f64>,
        max: Option<f64>,
        /// It goes in steps of this size.
        step: Option<f64>,
        /// The unit of a number: "px", "EUR".
        unit: Option<String>,
        /// The only values that it can have.
        choices: Vec<super::metal::Choice>,
        /// For files: which ones, like ["png", "jpg"]. "folder" stands for folders.
        files: Vec<String>,
        /// The control that shows it, where another one than usual is meant: "dial", "radio", "padlock".
        control: Option<String>,
        /// For a text of several lines: how many of them are in sight.
        lines: Option<u32>,
    }
}

words! {
    Day { Mon, Tue, Wed, Thu, Fri, Sat, Sun }
    HotkeyType {
        /// Runs once when the last key goes down.
        Press,
        /// It lasts as long as the key is held: the last key or button that it presses stays down until then.
        Drag,
        /// One thing when pressed once, another when pressed twice.
        Twice,
        /// Again and again while the key is held.
        Loop,
        /// When the key goes up, whatever else it did.
        Release,
        /// Only if the key goes up again soon, and the mouse has hardly moved.
        Quick,
    }
}

/// A condition: the name of a context that a program brings ("boxcore:caret-in-stak"), or an object that says what must
/// hold.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Context {
    Name(String),
    Is(Box<Holds>),
}

impl Default for Context {
    fn default() -> Self {
        Context::Name(String::new())
    }
}

/// Built-in doos that only press keys.
const TYPED: [&str; 5] = ["umodo:send", "umodo:type", "umodo:send-text", "umodo:paste", "umodo:paste-clip"];

impl Does {
    /// It presses keys or shows a menu, and is over at once. What is typed by hand meanwhile belongs after it.
    pub fn is_typed(&self) -> bool {
        match self {
            Does::Doo(n) => n.ends_with(".umenu") || TYPED.contains(&n.as_str()),
            Does::With(c) => c.send.is_some() || c.types.is_some() || c.menu.is_some() || c.doo.as_deref().is_some_and(|n| TYPED.contains(&n)),
            Does::Several(l) => l.iter().all(Does::is_typed),
        }
    }
}

impl Call {
    /// The keys that it presses, if that is what it does.
    pub fn keys(&self) -> Option<&str> {
        let by_doo = || self.with.get("keys").filter(|_| self.doo.as_deref() == Some("umodo:send")).and_then(Value::as_str);
        self.send.as_deref().or_else(by_doo)
    }

    pub fn kinds(&self) -> Vec<&'static str> {
        [
            ("doo", &self.doo),
            ("doos", &self.doos),
            ("menu", &self.menu),
            ("send", &self.send),
            ("types", &self.types),
            ("open", &self.open),
            ("seek", &self.seek),
            ("workspace", &self.workspace),
        ]
        .into_iter()
        .filter(|x| x.1.is_some())
        .map(|x| x.0)
        .collect()
    }
}

pub fn check_does(d: &Does, at: &str, out: &mut Vec<Problem>) {
    match d {
        Does::Doo(_) => {}
        Does::Several(l) => l.iter().enumerate().for_each(|(i, d)| check_does(d, &format!("{at}/{i}"), out)),
        Does::With(c) => {
            let kinds = c.kinds();
            if kinds.is_empty() {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: at.into(),
                    say: "nothing says what runs; one of doo, doos, menu, send, types, open, seek, workspace is needed".into(),
                });
            } else if kinds.len() > 1 {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: at.into(),
                    say: format!("only one thing can run, but there are {}; use a list to run several", kinds.join(" and ")),
                });
            }
            if let Some(Err(e)) = c.send.as_deref().map(Keys::read_many) {
                out.push(Problem { grade: Grade::Wrong, at: format!("{at}/send"), say: e });
            }
        }
    }
}

pub fn check_context(c: &Context, at: &str, out: &mut Vec<Problem>) {
    let Context::Is(h) = c else { return };
    if h.is.is_some() && h.track.is_none() && h.variable.is_none() {
        out.push(Problem { grade: Grade::Wrong, at: format!("{at}/is"), say: "`is` compares a `track` or a `variable`, but neither is named".into() });
    }
    if let Some(Err(e)) = h.r#if.as_deref().map(crate::formula::parse) {
        out.push(Problem { grade: Grade::Wrong, at: format!("{at}/if"), say: format!("the formula can't be read: {}", e.say) });
    }
    if let Some(h) = &h.hours {
        for (i, t) in h.iter().enumerate() {
            if !t.split_once(':').is_some_and(|(h, m)| h.parse::<u32>().is_ok_and(|h| h < 25) && m.parse::<u32>().is_ok_and(|m| m < 60) && m.len() == 2) {
                out.push(Problem { grade: Grade::Wrong, at: format!("{at}/hours/{i}"), say: format!("\"{t}\" isn't a time of the day, like \"22:00\"") });
            }
        }
    }
    if let Some(n) = &h.not {
        check_context(n, &format!("{at}/not"), out);
    }
}

pub fn check_hotkey(k: &Hotkey, at: &str, out: &mut Vec<Problem>) {
    let mut say = |grade, key: &str, say: String| out.push(Problem { grade, at: if key.is_empty() { at.into() } else { format!("{at}/{key}") }, say });
    let kind = k.r#type.unwrap_or_default();
    match (&k.hotkey, &k.hotstring) {
        (Some(_), Some(_)) => say(Grade::Wrong, "", "is either a hotkey or a hotstring, not both".into()),
        (None, None) => say(Grade::Wrong, "", "needs `hotkey` (keys that are pressed) or `hotstring` (letters that are typed)".into()),
        (Some(h), None) => {
            if let Err(e) = Keys::read(h) {
                say(Grade::Wrong, "hotkey", e);
            }
        }
        (None, Some(h)) => {
            if h.is_empty() {
                say(Grade::Wrong, "hotstring", "no letters are named".into());
            }
        }
    }
    if k.does.is_none() && !k.off {
        say(Grade::Odd, "", "does nothing: `does` is missing".into());
    }
    if (kind == HotkeyType::Twice) != k.does_twice.is_some() {
        let s = if kind == HotkeyType::Twice { "the type \"twice\" needs `does-twice`" } else { "`does-twice` only counts for the type \"twice\"" };
        say(Grade::Wrong, "", s.into());
    }
    for (there, word, kinds) in [
        (k.within.is_some(), "within", "twice quick"),
        (k.still.is_some(), "still", "quick"),
        (k.every.is_some(), "every", "loop"),
        (k.times.is_some(), "times", "loop"),
        (k.does_after.is_some(), "does-after", "drag"),
    ] {
        if there && !kinds.split(' ').any(|w| serde_json::to_value(kind).is_ok_and(|v| v == w)) {
            say(Grade::Odd, word, format!("only counts for the type {}", kinds.replace(' ', " or ")));
        }
    }
    for (d, word) in [(&k.does, "does"), (&k.does_twice, "does-twice"), (&k.does_after, "does-after")] {
        if let Some(d) = d {
            check_does(d, &format!("{at}/{word}"), out);
        }
    }
    for (i, c) in k.when.iter().enumerate() {
        check_context(c, &format!("{at}/when/{i}"), out);
    }
}
