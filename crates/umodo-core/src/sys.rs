//! What the operating system does for Umodo. Each one has its own [`Sys`]; [`Nothing`] is for tests and for phones.

use bindcore::Code;
use egui::ColorImage;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A window of any program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub id: i64,
    pub title: String,
    /// "blender.exe", or the name of the program on Linux.
    pub app: String,
    pub path: String,
    pub class: String,
    pub rect: [i32; 4],
    pub minimized: bool,
    pub pid: u32,
}

/// What can be on the clipboard.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub text: Option<String>,
    pub files: Vec<PathBuf>,
    pub picture: Option<Arc<ColorImage>>,
    /// The text with its looks, as HTML.
    pub html: Option<String>,
    /// A password: it isn't kept anywhere.
    pub secret: bool,
}

impl Clip {
    pub fn text(s: impl Into<String>) -> Clip {
        Clip { text: Some(s.into()), ..Default::default() }
    }
    pub fn is_empty(&self) -> bool {
        self.text.as_deref().unwrap_or("").is_empty() && self.files.is_empty() && self.picture.is_none()
    }
}

/// A menu that stands in front of all programs: a picture, and where it is on the screen.
#[derive(Clone, Debug)]
pub struct Screen {
    /// What is free for windows, in pixels: left, top, right, bottom.
    pub work: [i32; 4],
    pub whole: [i32; 4],
    pub scale: f32,
}

pub trait Sys: Send + Sync {
    /// Windows that people see, the one in front first.
    fn windows(&self) -> Vec<Window> {
        vec![]
    }
    fn front(&self) -> Option<Window> {
        self.windows().into_iter().next()
    }
    fn focus(&self, _id: i64) -> Result<(), String> {
        Err("Windows can't be brought to the front here".into())
    }
    fn close(&self, _id: i64) -> Result<(), String> {
        Err("Windows can't be closed here".into())
    }
    /// "minimize", "maximize", "restore", "top".
    fn arrange(&self, _id: i64, _how: &str) -> Result<(), String> {
        Err("Windows can't be arranged here".into())
    }
    /// The icon that the system shows for a file, a folder or a program.
    fn icon(&self, _path: &Path, _size: u32) -> Option<ColorImage> {
        None
    }
    /// Opens it with the program that usually does.
    fn open(&self, path: &str) -> Result<(), String> {
        let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") { ("open", &[]) } else { ("xdg-open", &[]) };
        std::process::Command::new(program).args(args).arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    /// Shows a file in the system's own file manager.
    fn show(&self, path: &Path) -> Result<(), String> {
        self.open(&path.parent().unwrap_or(path).to_string_lossy())
    }
    fn trash(&self, _path: &Path) -> Result<(), String> {
        Err("There is no trash here".into())
    }
    fn keys(&self, _keys: &[(Code, bool)]) {}
    fn types(&self, _text: &str) {}
    fn clip(&self) -> Option<Clip> {
        None
    }
    fn copy(&self, _c: &Clip) -> Result<(), String> {
        Err("There is no clipboard here".into())
    }
    /// Counts up whenever something was copied.
    fn copied(&self) -> u64 {
        0
    }
    fn mouse(&self) -> (i32, i32) {
        (0, 0)
    }
    fn move_mouse(&self, _x: i32, _y: i32) {}
    fn screen(&self, _at: (i32, i32)) -> Screen {
        Screen { work: [0, 0, 1920, 1080], whole: [0, 0, 1920, 1080], scale: 1.0 }
    }
    /// The key that types a character.
    fn layout(&self, c: char) -> Option<Code> {
        c.is_ascii_alphanumeric().then(|| Code(c.to_ascii_uppercase() as u16))
    }
    /// Shows a message of the system. False: it has none.
    fn notify(&self, _title: &str, _text: &str) -> bool {
        false
    }
    /// Plays a sound, a WAV file, and goes on at once. Another one that still plays ends.
    fn sound(&self, _wav: Arc<[u8]>) {}
    /// For how long neither the mouse nor a key was used. None: it doesn't say.
    fn idle(&self) -> Option<std::time::Duration> {
        None
    }
    /// Whether the system wants its programs light. None: it doesn't say.
    fn light(&self) -> Option<bool> {
        None
    }
}

pub struct Nothing;
impl Sys for Nothing {}

/// Presses and lets go: "Ctrl+Shift+T" as a row of keys going down and up.
pub fn strokes(sys: &dyn Sys, text: &str) -> Result<Vec<(Code, bool)>, String> {
    let mut out = vec![];
    for k in umodo_formats::keys::Keys::read_many(text)? {
        let code = |k| Code::of(k, &|c| sys.layout(c)).ok_or_else(|| format!("no key here types {k}"));
        let held = k.held.iter().map(code).collect::<Result<Vec<_>, _>>()?;
        out.extend(held.iter().map(|c| (*c, true)));
        let key = code(&k.key)?;
        out.extend([(key, true), (key, false)]);
        out.extend(held.iter().rev().map(|c| (*c, false)));
    }
    Ok(out)
}
