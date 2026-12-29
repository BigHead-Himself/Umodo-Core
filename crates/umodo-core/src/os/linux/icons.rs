//! The icons that the desktop has for programs, folders and kinds of files (the icon theme specification of freedesktop.org).

use egui::ColorImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Pictures by their name, each with its size; a drawing fits all sizes.
type Index = HashMap<String, Vec<(u32, PathBuf)>>;

#[derive(Default)]
pub struct Icons {
    index: OnceLock<Index>,
    /// Programs and what their icon is called.
    programs: OnceLock<HashMap<String, String>>,
    /// Endings of names and what kind of file that is.
    kinds: OnceLock<HashMap<String, String>>,
}

fn data() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let own = std::env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
    let all = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or("/usr/local/share:/usr/share".into());
    let mut l = vec![own, home.join(".local/share/flatpak/exports/share")];
    l.extend(all.split(':').map(PathBuf::from));
    l.push("/var/lib/flatpak/exports/share".into());
    l.push("/var/lib/snapd/desktop".into());
    l.dedup();
    l
}

fn line<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=')).map(str::trim)
}

/// The theme that is on, and those that it builds upon.
fn themes(data: &[PathBuf]) -> Vec<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let kde = std::fs::read_to_string(home.join(".config/kdeglobals")).ok().and_then(|t| Some(line(t.split("[Icons]").nth(1)?.split("\n[").next()?, "Theme")?.to_string()));
    let gnome = || {
        let o = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]).output().ok()?;
        Some(String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string()).filter(|s| !s.is_empty())
    };
    let first = if super::kind() == super::Kind::Kde { kde.or(Some("breeze".into())) } else { gnome().or(kde) };
    let mut l: Vec<String> = first.into_iter().chain(["Adwaita".into()]).collect();
    let mut n = 0;
    while n < l.len() && l.len() < 12 {
        for d in data {
            if let Ok(t) = std::fs::read_to_string(d.join("icons").join(&l[n]).join("index.theme")) {
                l.extend(line(&t, "Inherits").unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
                break;
            }
        }
        n += 1;
    }
    l.push("hicolor".into());
    let mut seen = std::collections::HashSet::new();
    l.retain(|t| seen.insert(t.clone()));
    l
}

fn walk(dir: &Path, size: u32, deep: u32, into: &mut Index) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        // Signs for buttons and the like aren't asked for.
        if deep > 0 && !["actions", "status", "animations", "emotes", "emblems", "symbolic"].contains(&name.as_str()) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let own = name.split(['x', '@']).next().and_then(|n| n.parse().ok());
            walk(&p, if name == "scalable" { 0 } else { own.unwrap_or(size) }, deep - 1, into);
        } else if let Some((n, end)) = name.rsplit_once('.') {
            match end {
                "png" => into.entry(n.into()).or_default().push((size, p)),
                "svg" => into.entry(n.into()).or_default().push((0, p)),
                _ => {}
            }
        }
    }
}

fn picture(p: &Path, size: u32) -> Option<ColorImage> {
    let bytes = std::fs::read(p).ok()?;
    if p.extension().is_some_and(|e| e == "svg") {
        let t = resvg::usvg::Tree::from_data(&bytes, &Default::default()).ok()?;
        let mut to = resvg::tiny_skia::Pixmap::new(size, size)?;
        let s = size as f32 / t.size().width().max(t.size().height());
        resvg::render(&t, resvg::tiny_skia::Transform::from_scale(s, s), &mut to.as_mut());
        return Some(ColorImage::from_rgba_premultiplied([size as usize; 2], to.data()));
    }
    let i = image::load_from_memory(&bytes).ok()?;
    let i = if i.width() > size { i.resize(size, size, image::imageops::FilterType::Triangle) } else { i }.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
}

impl Icons {
    fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let data = data();
            let mut all = Index::new();
            for t in themes(&data) {
                let mut one = Index::new();
                data.iter().for_each(|d| walk(&d.join("icons").join(&t), 32, 3, &mut one));
                // What an earlier theme has goes first.
                one.into_iter().for_each(|(k, v)| { all.entry(k).or_insert(v); });
            }
            let mut rest = Index::new();
            walk(Path::new("/usr/share/pixmaps"), 48, 0, &mut rest);
            rest.into_iter().for_each(|(k, v)| { all.entry(k).or_insert(v); });
            all
        })
    }

    fn programs(&self) -> &HashMap<String, String> {
        self.programs.get_or_init(|| {
            let mut m = HashMap::new();
            for f in data().iter().flat_map(|d| std::fs::read_dir(d.join("applications"))).flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")) {
                let Ok(t) = std::fs::read_to_string(&f) else { continue };
                let (Some(run), Some(icon)) = (line(&t, "Exec"), line(&t, "Icon")) else { continue };
                // "env A=b /usr/bin/thing %U" is a thing.
                let program = run.split_whitespace().find(|w| *w != "env" && !w.contains('=')).unwrap_or("").trim_matches('"');
                let name = Path::new(program).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if !["flatpak", "snap", "sh", "bash", "python3", ""].contains(&name.as_str()) {
                    m.entry(name).or_insert(icon.to_string());
                }
                m.entry(f.file_stem().unwrap_or_default().to_string_lossy().into_owned()).or_insert(icon.to_string());
            }
            m
        })
    }

    fn kinds(&self) -> &HashMap<String, String> {
        self.kinds.get_or_init(|| {
            let mut m = HashMap::new();
            for t in data().iter().filter_map(|d| std::fs::read_to_string(d.join("mime/globs2")).ok()) {
                for l in t.lines().filter(|l| !l.starts_with('#')) {
                    let mut p = l.split(':').skip(1);
                    if let (Some(kind), Some(end)) = (p.next(), p.next().and_then(|e| e.strip_prefix("*."))) {
                        m.entry(end.to_lowercase()).or_insert(kind.to_string());
                    }
                }
            }
            m
        })
    }

    /// The picture with this name, or a file that is one.
    fn named(&self, name: &str, size: u32) -> Option<ColorImage> {
        if name.starts_with('/') {
            return picture(Path::new(name), size);
        }
        let l = self.index().get(name)?;
        let best = l.iter().filter(|i| i.0 >= size).min_by_key(|i| i.0).or(l.iter().find(|i| i.0 == 0)).or(l.iter().max_by_key(|i| i.0))?;
        picture(&best.1, size)
    }

    pub fn of(&self, path: &Path, size: u32) -> Option<ColorImage> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        if path.is_dir() {
            return self.named("folder", size).or_else(|| self.named("inode-directory", size));
        }
        if name.ends_with(".desktop") {
            let t = std::fs::read_to_string(path).ok()?;
            return self.named(line(&t, "Icon")?, size);
        }
        let end = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        if let Some(kind) = end.as_ref().and_then(|e| self.kinds().get(e)) {
            let k = kind.replace('/', "-");
            let any = format!("{}-x-generic", kind.split('/').next().unwrap_or("text"));
            return self.named(&k, size).or_else(|| self.named(&any, size)).or_else(|| self.named("unknown", size));
        }
        let icon = self.programs().get(&name).cloned();
        self.named(icon.as_deref().unwrap_or(&name), size).or_else(|| self.named("application-x-executable", size))
    }
}
