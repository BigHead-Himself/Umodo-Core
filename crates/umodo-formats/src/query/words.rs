//! The words the search knows by itself: kinds of files, keys of files, and how names are compared.

use crate::fold::fold;
use crate::value::Kind;

/// A kind that files have by their extension: `@image`, `@document`.
pub struct FileKind {
    pub name: &'static str,
    /// Other names for the same.
    pub also: &'static [&'static str],
    pub about: &'static str,
    pub ext: &'static [&'static str],
}

/// The kinds that no app can take for itself.
pub const FILE_KINDS: &[FileKind] = &[
    FileKind {
        name: "audio",
        also: &["sound"],
        about: "sound files",
        ext: &[
            "aac", "ac3", "aif", "aifc", "aiff", "amr", "ape", "au", "caf", "cda", "dsf", "dts", "flac", "it", "m1a", "m2a", "m3u", "m3u8", "m4a", "m4b",
            "m4r", "mid", "midi", "mka", "mod", "mp2", "mp3", "mpa", "mpc", "oga", "ogg", "opus", "ra", "rmi", "snd", "spx", "voc", "wav", "wma", "wv", "xm",
        ],
    },
    FileKind {
        name: "image",
        also: &["picture", "photo", "pic"],
        about: "pictures",
        ext: &[
            "ai", "arw", "avif", "bmp", "cr2", "cr3", "cur", "dds", "dng", "eps", "exr", "gif", "hdr", "heic", "heif", "ico", "jfif", "jp2", "jpe", "jpeg",
            "jpg", "jxl", "kra", "nef", "orf", "pcx", "pgm", "png", "pnm", "ppm", "psb", "psd", "qoi", "raf", "raw", "rw2", "svg", "svgz", "tga", "tif",
            "tiff", "webp", "wmf", "xcf",
        ],
    },
    FileKind {
        name: "video",
        also: &["film"],
        about: "films and clips",
        ext: &[
            "3g2", "3gp", "3gpp", "amv", "asf", "avi", "divx", "dv", "f4v", "flv", "h264", "hevc", "ifo", "ivf", "m1v", "m2p", "m2t", "m2ts", "m2v", "m4v",
            "mkv", "mov", "mp2v", "mp4", "mpe", "mpeg", "mpg", "mts", "mxf", "ogm", "ogv", "qt", "rm", "rmvb", "swf", "tp", "vob", "webm", "wmv", "y4m",
        ],
    },
    FileKind {
        name: "document",
        also: &["doc"],
        about: "texts, tables, slides and books",
        ext: &[
            "azw", "azw3", "chm", "csv", "djvu", "doc", "docm", "docx", "dot", "dotm", "dotx", "epub", "fb2", "htm", "html", "key", "log", "md", "mht",
            "mhtml", "mobi", "numbers", "odp", "ods", "odt", "one", "pages", "pdf", "potm", "potx", "pps", "ppsm", "ppsx", "ppt", "pptm", "pptx", "ps", "rst",
            "rtf", "stak", "boxy", "tex", "tsv", "txt", "vsd", "vsdx", "wpd", "wps", "xls", "xlsb", "xlsm", "xlsx", "xltm", "xltx", "xps",
        ],
    },
    FileKind {
        name: "code",
        also: &["source-code", "script"],
        about: "programs as text, and their settings",
        ext: &[
            "ahk", "asm", "bas", "bash", "bat", "c", "cc", "cfg", "clj", "cmake", "cmd", "conf", "cpp", "cs", "css", "cu", "cxx", "dart", "diff", "el", "elm",
            "erl", "ex", "exs", "fish", "fs", "glsl", "go", "gradle", "graphql", "groovy", "h", "hlsl", "hpp", "hs", "hxx", "ini", "ipynb", "java", "jl", "js",
            "json", "jsonl", "jsx", "kt", "kts", "less", "lisp", "lua", "m", "mjs", "ml", "nim", "nix", "patch", "php", "pl", "proto", "ps1", "psm1", "py",
            "pyi", "r", "rb", "rs", "sass", "scala", "scm", "scss", "sh", "sql", "svelte", "swift", "tcl", "toml", "ts", "tsx", "v", "vb", "vba", "vbs", "vue",
            "wgsl", "xml", "yaml", "yml", "zig", "zsh",
        ],
    },
    FileKind {
        name: "compressed",
        also: &["archive", "zip"],
        about: "archives",
        ext: &[
            "7z", "ace", "arj", "br", "bz2", "cab", "cbr", "cbz", "deb", "dmg", "gz", "gzip", "iso", "jar", "lha", "lz", "lz4", "lzh", "lzma", "rar", "rpm",
            "tar", "tbz2", "tgz", "txz", "xz", "z", "zip", "zipx", "zst",
        ],
    },
    FileKind {
        name: "executable",
        also: &["program", "exe"],
        about: "programs that can be started",
        ext: &[
            "apk", "app", "appimage", "bat", "cmd", "com", "elf", "exe", "flatpak", "ipa", "lnk", "msi", "msix", "msp", "msu", "ps1", "run", "scr", "sh",
            "snap",
        ],
    },
    FileKind { name: "font", also: &["typeface"], about: "typefaces", ext: &["fnt", "fon", "otf", "pfb", "pfm", "ttc", "ttf", "woff", "woff2"] },
    FileKind { name: "note", also: &[], about: "notes: Markdown, staks and boxes", ext: &["md", "markdown", "stak", "boxy"] },
    FileKind { name: "stak", also: &["stack"], about: "pages of boxes", ext: &["stak"] },
    FileKind { name: "boxy", also: &["box-file"], about: "single boxes", ext: &["boxy"] },
    FileKind { name: "drawdoo", also: &["draw", "drawing"], about: "drawings of Drawdoo", ext: &["draw"] },
    FileKind { name: "menu", also: &[], about: "Umodo menus", ext: &["umenu"] },
    FileKind { name: "hotkey-set", also: &["keys"], about: "sets of hotkeys", ext: &["ukeys"] },
    FileKind { name: "theme", also: &["look"], about: "Umodo themes", ext: &["ulook"] },
    FileKind { name: "seek", also: &["saved-search"], about: "saved searches", ext: &["seek"] },
    FileKind { name: "doo", also: &[], about: "scripts that Umodo can run, by the .udoo beside them", ext: &["udoo", "udoos"] },
    FileKind { name: "workspace", also: &[], about: "saved arrangements of windows and areas", ext: &["uwork"] },
    FileKind { name: "cura", also: &["edit"], about: "projects of Curator", ext: &["cura"] },
    FileKind { name: "kiip", also: &[], about: "sections of films and songs to play or to skip", ext: &["kiip", "kiips"] },
];

/// Kinds that are not about the extension.
pub const DISK_KINDS: &[(&str, &str)] = &[("disk", "files and folders"), ("file", "files"), ("folder", "folders")];

/// The entry for a kind of files, by any of its names.
pub fn file_kind(name: &str) -> Option<&'static FileKind> {
    let k = kind_stem(name);
    FILE_KINDS.iter().find(|f| kind_stem(f.name) == k || f.also.iter().any(|a| kind_stem(a) == k))
}

/// What kind of file one with this extension is: "audio". Written in small letters.
pub fn kind_of_ext(ext: &str) -> Option<&'static str> {
    static ALL: std::sync::OnceLock<std::collections::HashMap<&str, &str>> = std::sync::OnceLock::new();
    // Of several kinds that have it, the first in the list. A note is a document too, but that says less.
    ALL.get_or_init(|| FILE_KINDS.iter().rev().chain(file_kind("note")).flat_map(|f| f.ext.iter().map(|e| (*e, f.name))).collect()).get(ext).copied()
}

pub fn is_disk(name: &str) -> Option<&'static str> {
    let k = kind_stem(name);
    DISK_KINDS.iter().map(|d| d.0).find(|d| kind_stem(d) == k).or(match k.as_str() {
        "directori" => Some("folder"),
        "everything" => Some("disk"),
        _ => None,
    })
}

/// A key that every file has.
pub struct FileKey {
    pub name: &'static str,
    pub also: &'static [&'static str],
    pub kind: Kind,
    /// How it is said: "the size", "changed".
    pub say: &'static str,
    pub about: &'static str,
}

pub const FILE_KEYS: &[FileKey] = &[
    FileKey { name: "name", also: &["filename", "basename"], kind: Kind::Text, say: "the name", about: "the name with its extension" },
    FileKey { name: "stem", also: &["name-part", "namepart"], kind: Kind::Text, say: "the name without extension", about: "the name without its extension" },
    FileKey { name: "ext", also: &["extension", "exts"], kind: Kind::Choice, say: "the extension", about: "the extension, whole: ext:jpg;png" },
    FileKey {
        name: "path",
        also: &["full-path", "fullpath", "path-name"],
        kind: Kind::Text,
        say: "the path",
        about: "anywhere in the path; a whole folder means everything below it",
    },
    FileKey {
        name: "in",
        also: &["under", "infolder", "in-folder"],
        kind: Kind::Text,
        say: "the folder",
        about: "below this folder, however deep: in:C:/Music",
    },
    FileKey {
        name: "parent-name",
        also: &["parentname", "folder-name", "foldername"],
        kind: Kind::Text,
        say: "the name of its folder",
        about: "the name of the folder that it is in",
    },
    FileKey { name: "size", also: &["bytes", "file-size"], kind: Kind::Size, say: "the size", about: "bytes, of a folder all that is below it: size:>100mb" },
    FileKey {
        name: "modified",
        also: &["dm", "date-modified", "datemodified", "changed", "mtime"],
        kind: Kind::Time,
        say: "changed",
        about: "when it was last changed: modified:today, modified:<7d",
    },
    FileKey { name: "created", also: &["dc", "date-created", "datecreated", "ctime", "birth"], kind: Kind::Time, say: "created", about: "when it was created" },
    FileKey { name: "depth", also: &["parents"], kind: Kind::Number, say: "the depth", about: "how many folders it is in; a file on C:\\ has 1" },
    FileKey { name: "name-length", also: &["len"], kind: Kind::Number, say: "the length of the name", about: "how many characters its name has" },
    FileKey {
        name: "children",
        also: &["child-count", "childcount"],
        kind: Kind::Number,
        say: "the number of things in it",
        about: "how many files and folders are in a folder",
    },
    FileKey {
        name: "is",
        also: &["attrib", "attributes"],
        kind: Kind::Choice,
        say: "it is",
        about: "hidden, system, read-only, compressed, encrypted, offline, link, empty",
    },
    FileKey {
        name: "content",
        also: &["contents", "text"],
        kind: Kind::Text,
        say: "the text in it",
        about: "text in the file itself; slow, so other terms go first",
    },
];

pub fn file_key(name: &str) -> Option<&'static FileKey> {
    let k = key_stem(name);
    FILE_KEYS.iter().find(|f| f.name == k || f.also.contains(&k.as_str()))
}

/// The words for `is:`.
pub const STATES: &[(&str, &[&str], char)] = &[
    ("hidden", &[], 'h'),
    ("system", &[], 's'),
    ("read-only", &["readonly", "locked"], 'r'),
    ("compressed", &[], 'c'),
    ("encrypted", &[], 'e'),
    ("offline", &["cloud", "online-only"], 'o'),
    ("link", &["symlink", "junction", "reparse"], 'l'),
    ("temporary", &["temp"], 't'),
    ("empty", &[], '0'),
    ("file", &[], 'f'),
    ("folder", &["directory"], 'd'),
];

/// The names of a key are the same with capitals, spaces, hyphens and underscores: `Birth Year` is `birth-year`.
pub fn key_stem(name: &str) -> String {
    let f = fold(name.trim());
    let mut out = String::with_capacity(f.len());
    for c in f.chars() {
        let c = if c == ' ' || c == '_' { '-' } else { c };
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out
}

/// The same for kinds of items, where one and many are the same too: `@trips` is `@trip`, `@Activity Spans` is
/// `@activity-span`. The result is only for comparing; it isn't a word.
pub fn kind_stem(name: &str) -> String {
    let k = key_stem(name);
    let (front, last) = match k.rfind('-') {
        Some(i) => k.split_at(i + 1),
        None => ("", k.as_str()),
    };
    format!("{front}{}", one(last))
}

fn one(w: &str) -> String {
    const ODD: &[(&str, &str)] = &[
        ("menus", "menu"),
        ("people", "person"),
        ("children", "child"),
        ("men", "man"),
        ("women", "woman"),
        ("mice", "mouse"),
        ("feet", "foot"),
        ("teeth", "tooth"),
        ("geese", "goose"),
        ("indices", "index"),
        ("indexes", "index"),
        ("matrices", "matrix"),
        ("vertices", "vertex"),
        ("analyses", "analysis"),
        ("bases", "basis"),
        ("lives", "life"),
        ("leaves", "leaf"),
        ("shelves", "shelf"),
        ("wives", "wife"),
        ("knives", "knife"),
    ];
    // Words that end in s and are one thing.
    const ALONE: &[&str] = &[
        "news",
        "series",
        "species",
        "canvas",
        "atlas",
        "alias",
        "bias",
        "gas",
        "lens",
        "chaos",
        "axis",
        "always",
        "photoshop",
        "windows",
        "status",
        "bus",
        "css",
        "js",
        "ios",
        "macos",
        "aws",
        "dns",
        "gps",
        "https",
    ];
    // Names that aren't words (id2934, a1s) stay as they are.
    if !w.chars().all(char::is_alphabetic) || w.chars().count() < 3 || ALONE.contains(&w) {
        return w.to_string();
    }
    if let Some((_, o)) = ODD.iter().find(|(m, _)| *m == w) {
        return o.to_string();
    }
    let cut = |n: usize| w[..w.len() - n].to_string();
    let mut s = if w.ends_with("ies") {
        cut(3) + "i"
    } else if ["sses", "xes", "zes", "ches", "shes", "uses", "ases", "oses", "oes"].iter().any(|e| w.ends_with(e)) {
        cut(2)
    } else if w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is") {
        cut(1)
    } else {
        w.to_string()
    };
    // Both sides of movie(s), city/cities, size(s), house(s), shoe(s), cache(s) end up the same.
    if s.ends_with("ie") {
        s.truncate(s.len() - 1);
    } else if s.ends_with('y') && !s.ends_with("ay") && !s.ends_with("ey") && !s.ends_with("oy") && !s.ends_with("uy") {
        s.truncate(s.len() - 1);
        s.push('i');
    } else if ["se", "xe", "ze", "che", "she", "oe"].iter().any(|e| s.ends_with(e)) {
        s.truncate(s.len() - 1);
    }
    s
}

/// How a kind or key is shown to people: `activity-spans` as `Activity Spans`. A name with anything but letters,
/// hyphens, underscores and spaces is shown as it is.
pub fn pretty(name: &str) -> String {
    if name.is_empty() || !name.chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '_' | ' ')) {
        return name.to_string();
    }
    name.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The known word closest to a mistyped one, if any is close.
pub fn closest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let w = key_stem(word);
    let far = match w.chars().count() {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    known.into_iter().filter(|k| *k != word).map(|k| (distance(&w, &k.to_lowercase()), k)).filter(|(d, _)| *d <= far).min_by_key(|(d, _)| *d).map(|(_, k)| k)
}

/// How many letters must be put in, left out, changed or swapped.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            t[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let same = usize::from(a[i - 1] != b[j - 1]);
                let mut d = (t[i - 1][j] + 1).min(t[i][j - 1] + 1).min(t[i - 1][j - 1] + same);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    d = d.min(t[i - 2][j - 2] + 1);
                }
                d
            };
        }
    }
    t[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_and_many_are_the_same_kind() {
        for (a, b) in [
            ("file", "files"),
            ("trip", "trips"),
            ("city", "cities"),
            ("movie", "movies"),
            ("size", "sizes"),
            ("box", "boxes"),
            ("class", "classes"),
            ("house", "houses"),
            ("bus", "buses"),
            ("shoe", "shoes"),
            ("cache", "caches"),
            ("branch", "branches"),
            ("person", "people"),
            ("day", "days"),
            ("key", "keys"),
            ("hero", "heroes"),
            ("photo", "photos"),
            ("Activity Span", "activity_spans"),
            ("kiip", "kiips"),
            ("quiz", "quizes"),
            ("idea", "ideas"),
            ("note", "notes"),
            ("database", "databases"),
            ("page", "pages"),
            ("child", "children"),
            ("canvas", "canvases"),
            ("process", "processes"),
            ("story", "stories"),
            ("axe", "axes"),
            ("doo", "doos"),
            ("menu", "menus"),
            ("article", "articles"),
        ] {
            assert_eq!(kind_stem(a), kind_stem(b), "{a} {b}");
        }
        for (a, b) in [("new", "news"), ("id2934", "id293"), ("bus", "bu"), ("song", "son"), ("glass", "glas"), ("series", "seri"), ("lens", "len")] {
            assert_ne!(kind_stem(a), kind_stem(b), "{a} {b}");
        }
    }

    #[test]
    fn no_two_kinds_or_keys_are_the_same() {
        let mut seen = std::collections::HashMap::new();
        for k in FILE_KINDS {
            for n in std::iter::once(&k.name).chain(k.also) {
                assert!(seen.insert(kind_stem(n), k.name).is_none_or(|x| x == k.name), "{n}");
            }
            let mut e = k.ext.to_vec();
            e.sort_unstable();
            e.dedup();
            assert_eq!(e.len(), k.ext.len(), "{} has an extension twice", k.name);
        }
        let mut seen = std::collections::HashSet::new();
        for k in FILE_KEYS {
            for n in std::iter::once(&k.name).chain(k.also) {
                assert!(seen.insert(*n), "{n}");
                assert_eq!(key_stem(n), **n);
            }
        }
    }

    #[test]
    fn shown_to_people() {
        assert_eq!(pretty("activity-spans"), "Activity Spans");
        assert_eq!(pretty("id2934"), "id2934");
        assert_eq!(pretty("big events"), "Big Events");
    }

    #[test]
    fn mistyped_words() {
        let known = ["size", "modified", "created", "rating"];
        assert_eq!(closest("sise", known), Some("size"));
        assert_eq!(closest("modifed", known), Some("modified"));
        assert_eq!(closest("raitng", known), Some("rating"));
        assert_eq!(closest("artist", known), None);
    }
}
