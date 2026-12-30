//! Where something is, as one text.
//!
//! ```text
//! cover.jpg, ../Album/pic1.png      a path from the file that says it (from its folder)
//! C:/Users/me/a.txt, /home/me/a     a path from the root of a drive or of the system
//! //server/share/a.txt              a path on the network
//! space:/drawings/a.draw            a path inside a place with a name: this space, this profile, the user's music…
//! volume:9C33-6BBD/films/a.mkv      a path on a disk that may come up under another letter
//! item:0193f2a0-…                   an item of Umodex
//! https://…                         a page or a file on the web
//! ```
//!
//! Paths are written with `/` on every system; `\` is understood when reading. A single letter before the colon is a
//! drive. A name with a colon in its first part (only possible outside Windows) is written with `./` in front.
//! What part of a file is meant (a page, a title in the text, a time range) is never in the address but beside it, in `part`.

use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    /// From the folder of the file that says it. No `.` or empty parts inside; may start with `..`.
    Near(String),
    /// From a root of this device: `C:/…`, `/…`, `//server/share/…`.
    Path(String),
    /// Inside a place with a name.
    Place(String, String),
    /// On a disk, by its own number.
    Volume(String, String),
    Item(String),
    Web(String),
}

/// Places that every device has, wherever they are there.
pub const PLACES: &[(&str, &str)] = &[
    ("space", "the space (the project folder) that the file is in"),
    ("profile", "the user's Umodo data, the folder your-stuff"),
    ("umodo", "the folder Umodo is installed in"),
    ("home", "the user's own folder"),
    ("desktop", "the desktop"),
    ("documents", "the user's documents"),
    ("downloads", "the user's downloads"),
    ("music", "the user's music"),
    ("pictures", "the user's pictures"),
    ("videos", "the user's videos"),
    ("shared", "the shared storage of a phone, or the folder shared with other people on a computer"),
];

/// Where the named places are on this device.
pub trait Places {
    fn folder(&self, place: &str) -> Option<PathBuf>;
    /// Where the disk with this number is now.
    fn volume(&self, _id: &str) -> Option<PathBuf> {
        None
    }
}

impl<F: Fn(&str) -> Option<PathBuf>> Places for F {
    fn folder(&self, place: &str) -> Option<PathBuf> {
        self(place)
    }
}

/// `\` to `/`, no `.` and no empty parts, `..` taken back where there is something to take back.
fn tidy(path: &str) -> String {
    let path = path.replace('\\', "/");
    let root = if path.starts_with("//") {
        "//"
    } else if path.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = vec![];
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." if parts.last().is_some_and(|l| *l != "..") => {
                // Not above a drive or the root.
                if !(parts.len() == 1 && parts[0].ends_with(':')) {
                    parts.pop();
                }
            }
            ".." if !root.is_empty() => {}
            p => parts.push(p),
        }
    }
    let body = parts.join("/");
    // A drive alone needs its slash: C: would be the current folder of drive C.
    if root.is_empty() && body.len() == 2 && body.ends_with(':') { format!("{body}/") } else { format!("{root}{body}") }
}

impl Address {
    pub fn read(text: &str) -> Address {
        let t = text.trim();
        let b = t.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            let path = tidy(t);
            // The letter of a drive is always written as a capital.
            return Address::Path(path[..1].to_ascii_uppercase() + &path[1..]);
        }
        if let Some((name, rest)) = t.split_once(':') {
            let word = !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.' | b'_'));
            if word && name.as_bytes()[0].is_ascii_alphabetic() {
                let low = name.to_ascii_lowercase();
                if low == "item" {
                    return Address::Item(rest.trim_start_matches('/').to_string());
                }
                if low == "file" && rest.starts_with("//") {
                    return Address::from_file_url(rest);
                }
                if rest.starts_with("//") || matches!(low.as_str(), "mailto" | "tel" | "magnet" | "data") {
                    return Address::Web(t.to_string());
                }
                if low == "volume" {
                    let rest = rest.trim_start_matches('/');
                    let (id, path) = rest.split_once(['/', '\\']).unwrap_or((rest, ""));
                    return Address::Volume(id.to_string(), tidy(path));
                }
                return Address::Place(low, tidy(rest).trim_start_matches('/').to_string());
            }
        }
        let path = tidy(t);
        if path.starts_with('/') { Address::Path(path) } else { Address::Near(path) }
    }

    fn from_file_url(rest: &str) -> Address {
        let mut out = vec![];
        let b = rest.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let hex = rest.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
            match hex {
                Some(h) => {
                    out.push(h);
                    i += 3;
                }
                None => {
                    out.push(b[i]);
                    i += 1;
                }
            }
        }
        let path = String::from_utf8_lossy(&out).into_owned();
        // file:///C:/a and file:///home/a are local, file://server/share isn't.
        match path.strip_prefix("///") {
            Some(p) if p.as_bytes().get(1) == Some(&b':') => Address::read(p),
            Some(p) => Address::Path(tidy(&format!("/{p}"))),
            None => Address::Path(tidy(&path)),
        }
    }

    /// The address of `path`, said from the folder `from`: relative if both are on the same drive and the way there
    /// doesn't go up to its root, otherwise from the root.
    pub fn from_to(from: &Path, path: &Path) -> Address {
        let (a, b) = (tidy(&from.to_string_lossy()), tidy(&path.to_string_lossy()));
        let (pa, pb): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
        let same = pa.iter().zip(&pb).take_while(|(x, y)| if cfg!(windows) { x.eq_ignore_ascii_case(y) } else { x == y }).count();
        // The first part is the drive, or nothing for a path that starts with /.
        let shared = same.saturating_sub(1);
        if same == 0 || (shared == 0 && pa.len() > 1) {
            return Address::read(&b);
        }
        let mut out: Vec<&str> = vec![".."; pa.iter().skip(same).filter(|p| !p.is_empty()).count()];
        out.extend(&pb[same..]);
        Address::Near(out.join("/"))
    }

    /// The path on this device, for a file that lies in `folder`. None for the web, for items and for places and disks
    /// that aren't there.
    pub fn path(&self, folder: &Path, places: &dyn Places) -> Option<PathBuf> {
        let join = |root: PathBuf, rest: &str| rest.split('/').filter(|p| !p.is_empty()).fold(root, |r, p| r.join(p));
        match self {
            Address::Near(p) => {
                let whole = format!("{}/{p}", folder.to_string_lossy());
                Some(native(&tidy(&whole)))
            }
            Address::Path(p) => Some(native(p)),
            Address::Place(name, p) => places.folder(name).map(|r| join(r, p)),
            Address::Volume(id, p) => places.volume(id).map(|r| join(r, p)),
            Address::Item(_) | Address::Web(_) => None,
        }
    }

    /// The last part of it: a file name, the end of a web address.
    pub fn name(&self) -> &str {
        match self {
            Address::Near(p) | Address::Path(p) | Address::Place(_, p) | Address::Volume(_, p) => p.trim_end_matches('/').rsplit('/').next().unwrap_or(p),
            Address::Item(id) => id,
            Address::Web(u) => {
                let u = u.split(['?', '#']).next().unwrap_or(u).trim_end_matches('/');
                u.rsplit('/').next().unwrap_or(u)
            }
        }
    }
}

/// A path with the separators of this system.
fn native(p: &str) -> PathBuf {
    if cfg!(windows) { PathBuf::from(p.replace('/', "\\")) } else { PathBuf::from(p) }
}

/// A path of this device as Umodo writes it.
pub fn path_text(p: &Path) -> String {
    let s = p.to_string_lossy();
    // \\?\C:\… and \\?\UNC\server\… are Windows' long form of the same paths.
    let s = s.strip_prefix(r"\\?\UNC\").map(|r| format!("//{r}")).unwrap_or_else(|| s.strip_prefix(r"\\?\").unwrap_or(&s).to_string());
    if cfg!(windows) { s.replace('\\', "/") } else { s }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Address::Near(p) if p.is_empty() => write!(f, "."),
            Address::Near(p) if p.split('/').next().is_some_and(|x| x.contains(':')) => write!(f, "./{p}"),
            Address::Near(p) | Address::Path(p) | Address::Web(p) => write!(f, "{p}"),
            Address::Place(n, p) => write!(f, "{n}:/{p}"),
            Address::Volume(id, p) => write!(f, "volume:{id}/{p}"),
            Address::Item(id) => write!(f, "item:{id}"),
        }
    }
}

/// May a file have this name on every system Umodo runs on? Says what is wrong with it if not.
pub fn bad_name(name: &str) -> Option<&'static str> {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let device = ["con", "prn", "aux", "nul", "conin$", "conout$"].iter().any(|d| stem.eq_ignore_ascii_case(d))
        || (stem.chars().count() == 4
            && stem.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("com") || s.eq_ignore_ascii_case("lpt"))
            && stem.chars().nth(3).is_some_and(|c| matches!(c, '1'..='9' | '¹' | '²' | '³')));
    if name.is_empty() || name == "." || name == ".." {
        Some("a file needs a name")
    } else if name.chars().any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')) {
        Some("Windows doesn't allow any of < > : \" / \\ | ? * in a name")
    } else if name.chars().any(|c| (c as u32) < 32) {
        Some("a name can't have control characters in it")
    } else if name.ends_with('.') || name.ends_with(' ') {
        Some("Windows drops a dot or a space at the end of a name")
    } else if device {
        Some("Windows keeps this name for a device")
    } else if name.len() > 255 {
        Some("Linux and Android allow at most 255 bytes in a name")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &str) -> String {
        Address::read(s).to_string()
    }

    #[test]
    fn every_kind_is_read_and_written_back() {
        for t in [
            "cover.jpg",
            "../Album/pic1.png",
            "C:/Users/me/a.txt",
            "C:/",
            "/home/me/a",
            "//server/share/a.txt",
            "space:/drawings/a.draw",
            "profile:/assets",
            "item:0193f2a0",
            "https://example.org/a?b=c#d",
            "volume:9C33-6BBD/films/a.mkv",
            "./a:b/c",
            ".",
        ] {
            assert_eq!(a(t), t);
            assert_eq!(Address::read(&a(t)), Address::read(t));
        }
        assert_eq!(a(r"C:\Users\me\..\you\.\a.txt"), "C:/Users/you/a.txt");
        assert_eq!(a(r"c:\"), "C:/");
        assert_eq!(a(r"..\..\x"), "../../x");
        assert_eq!(a("/.."), "/");
        assert_eq!(a("C:/.."), "C:/");
        assert_eq!(a(r"\\server\share\x"), "//server/share/x");
        assert_eq!(a("file:///C:/My%20Files/a.txt"), "C:/My Files/a.txt");
        assert_eq!(a("file:///home/a%C3%A9"), "/home/aé");
        assert_eq!(a("Music:Dylan/x.mp3"), "music:/Dylan/x.mp3");
        assert_eq!(Address::read("https://example.org/songs/one?x=1").name(), "one");
    }

    #[test]
    fn from_one_file_to_another() {
        let t = |x: &str, y: &str| Address::from_to(Path::new(x), Path::new(y)).to_string();
        assert_eq!(t("C:/Trips/Italy", "C:/Trips/Italy/note.md"), "note.md");
        assert_eq!(t("C:/Trips/Italy", "C:/Trips/Album/a.png"), "../Album/a.png");
        assert_eq!(t("C:/Trips/Italy", "C:/Other/a.png"), "C:/Other/a.png");
        assert_eq!(t("C:/Trips", "D:/a.png"), "D:/a.png");
        assert_eq!(t("/home/me/x", "/home/me/y/z"), "../y/z");
        assert_eq!(t("/home/me", "/home/me"), ".");
    }

    #[test]
    fn to_a_path_here() {
        let places = |p: &str| (p == "music").then(|| PathBuf::from(if cfg!(windows) { "D:\\Music" } else { "/music" }));
        let folder = Path::new(if cfg!(windows) { "C:\\Trips\\Italy" } else { "/trips/italy" });
        let show = |t: &str| Address::read(t).path(folder, &places).map(|p| path_text(&p));
        if cfg!(windows) {
            assert_eq!(show("../Album/a.png").unwrap(), "C:/Trips/Album/a.png");
            assert_eq!(show("music:/x/y.mp3").unwrap(), "D:/Music/x/y.mp3");
            assert_eq!(path_text(Path::new(r"\\?\UNC\srv\a")), "//srv/a");
            assert_eq!(path_text(Path::new(r"\\?\C:\a")), "C:/a");
        } else {
            assert_eq!(show("../Album/a.png").unwrap(), "/trips/Album/a.png");
            assert_eq!(show("music:/x/y.mp3").unwrap(), "/music/x/y.mp3");
        }
        assert_eq!(show("space:/x"), None);
        assert_eq!(show("https://x.org"), None);
    }

    #[test]
    fn names_that_work_everywhere() {
        for good in ["a.txt", "!note", "ä.md", ".hidden", "com10", "console.log", "_.stak"] {
            assert_eq!(bad_name(good), None, "{good}");
        }
        for bad in ["a:b", "a?", "end.", "end ", "NUL", "com1.txt", "aux.stak", "", "..", "a\tb"] {
            assert!(bad_name(bad).is_some(), "{bad}");
        }
    }
}
