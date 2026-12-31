//! The main folder: everything that Umodo has is in it, and it can be moved as it is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use umodo_formats::doc::File;
use umodo_formats::types::common::{Head, Things};
use umodo_formats::types::own::{Main, Setup};

include!(concat!(env!("OUT_DIR"), "/shipped.rs"));

/// Builds that are tried beside others have a number of their own, which `UMODO_VERSION` gives them: 0.1.1-test.2.
pub const VERSION: &str = match option_env!("UMODO_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// What people keep in `your-stuff/assets`.
pub const KINDS: &[&str] = &["automenus", "doos", "mindoos", "hotkeys", "menus", "triggers", "seeks", "workspaces"];

#[derive(Clone, Debug)]
pub struct Home {
    pub root: PathBuf,
    /// What can be made again, or is only about this machine: `local`, or on a phone, where several apps share the main folder,
    /// the app's own folder.
    pub machine: PathBuf,
    /// What this app adds to the name of the device, so that no two apps write the same file.
    pub who: String,
    /// Folders of packages that are switched off: what they bring isn't there.
    pub off: Arc<RwLock<Vec<PathBuf>>>,
    /// The version of each app that runs, where there are several.
    pub runs: Arc<RwLock<BTreeMap<String, String>>>,
}

/// The names of the files that are in the program, below a folder: "doos", "hotkeys".
pub fn shipped(below: &str) -> impl Iterator<Item = (&'static str, &'static [u8])> {
    SHIPPED.iter().copied().filter(move |f| f.0.strip_prefix(below).is_some_and(|r| r.starts_with('/')))
}

impl Home {
    /// The main folder that this program is in: at its top, where it only starts the version that `umodo.json` names, or as
    /// one of the versions in `core/<version>/code`.
    pub fn around(me: &Path) -> Option<PathBuf> {
        let d = me.parent()?;
        std::iter::once(d).chain(d.ancestors().nth(3).filter(|_| d.ends_with("code"))).find(|r| r.join("umodo.json").is_file()).map(Path::to_path_buf)
    }

    /// `UMODO_HOME`, the main folder that this program is in, or `Umodo` in the person's own folder.
    pub fn usual() -> PathBuf {
        std::env::var_os("UMODO_HOME").map(PathBuf::from).or_else(|| Home::around(&std::env::current_exe().ok()?)).unwrap_or_else(|| {
            let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
            home.join("Umodo")
        })
    }

    /// Makes what isn't there yet. What came with an older version is replaced; what is somebody's own is never touched.
    pub fn open(root: impl Into<PathBuf>) -> Result<Home, String> {
        let root = root.into();
        Home::open_shared(root.join("local"), root, "")
    }

    /// The same for one of several programs that share a main folder: `machine` is its own.
    pub fn open_shared(machine: PathBuf, root: PathBuf, who: &str) -> Result<Home, String> {
        let h = Home { root, machine, who: who.into(), off: Default::default(), runs: Default::default() };
        let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let mut dirs: Vec<PathBuf> = KINDS.iter().map(|k| h.assets(k)).collect();
        dirs.extend([h.settings_folder(), h.stuff().join("setup/theme"), h.spaces(), h.base().join("Drafts"), h.drawdoos(), h.recodoos(), h.packages(), h.local("cache"), h.local("index"), h.local("logs"), h.local("settings"), h.local("tools")]);
        dirs.extend(["global"].map(|w| h.assets("workspaces").join(w)));
        for d in &dirs {
            std::fs::create_dir_all(d).map_err(|e| err(d, e))?;
        }
        let shipped = h.shipped_folder();
        let mark = shipped.join("_made-by.txt");
        // The same version can bring other files while it is being worked on.
        let say = format!("{VERSION} {}", SHIPPED.iter().fold(0u64, |a, f| f.1.iter().fold(a ^ f.0.len() as u64, |a, b| (a ^ *b as u64).wrapping_mul(0x100000001b3))));
        if std::fs::read_to_string(&mark).ok().as_deref() != Some(&say) {
            // What the catalogue has isn't installed yet.
            for (name, data) in SHIPPED.iter().filter(|f| !f.0.starts_with("offers/") && !f.0.starts_with("catalog/")) {
                let to = shipped.join(name);
                std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| err(&to, e))?;
                std::fs::write(&to, data).map_err(|e| err(&to, e))?;
            }
            std::fs::write(&mark, say).map_err(|e| err(&mark, e))?;
        }
        let main = h.root.join("umodo.json");
        if !main.exists() {
            let m = Main { head: Head::new("main", 1), device: device(), core: VERSION.into(), machine: None, packages: Default::default(), keep: Some(3), profiles: vec![], profile: None };
            File::new(m).save(&main)?;
        } else if let Ok(mut f) = File::<Main>::load(&main)
            && f.data.device.is_empty()
        {
            // It came in a package for any computer.
            f.data.device = device();
            f.save(&main)?;
        }
        let setup = h.stuff().join("setup/setup.json");
        if !setup.exists() {
            File::new(Setup { head: Head::new("setup", 1), uses: Things::default() }).save(&setup)?;
        }
        Ok(h)
    }

    /// The name of this computer in the main folder.
    pub fn device_name(&self) -> String {
        Home::name_in(&self.root)
    }
    pub(crate) fn name_in(root: &Path) -> String {
        File::<Main>::load(&root.join("umodo.json")).map(|f| f.data.device).unwrap_or_else(|_| device())
    }
    /// The same for files that only one program may write: each app has files of its own.
    pub fn device(&self) -> String {
        let d = self.device_name();
        if self.who.is_empty() { d } else { format!("{d}-{}", self.who) }
    }
    pub fn stuff(&self) -> PathBuf {
        self.root.join("your-stuff")
    }
    pub fn settings_folder(&self) -> PathBuf {
        self.stuff().join("setup/settings")
    }
    pub fn assets(&self, kind: &str) -> PathBuf {
        self.stuff().join("assets").join(kind)
    }
    /// What came with the program.
    pub fn shipped_folder(&self) -> PathBuf {
        self.root.join("core").join(VERSION).join("assets")
    }
    pub fn base(&self) -> PathBuf {
        self.stuff().join("Base")
    }
    pub fn spaces(&self) -> PathBuf {
        self.base().join("Spaces")
    }
    pub fn drawdoos(&self) -> PathBuf {
        self.base().join("Drawdoos")
    }
    pub fn recodoos(&self) -> PathBuf {
        self.base().join("Mindoos/Recodoos")
    }
    pub fn packages(&self) -> PathBuf {
        self.root.join("packages")
    }
    /// What can be made again, or is only about this computer.
    pub fn local(&self, what: &str) -> PathBuf {
        self.machine.join(what)
    }

    /// The folders that hold a kind of asset: what is somebody's own, what packages bring, and what came with the program.
    pub fn all(&self, kind: &str) -> Vec<(PathBuf, String)> {
        let mut l = vec![(self.assets(kind), String::new())];
        let off = self.off.read().unwrap().clone();
        for p in self.each_package().into_iter().filter(|p| !off.contains(p)) {
            let d = p.join("assets").join(kind);
            if d.is_dir() {
                l.push((d, p.parent().and_then(|p| p.file_name()).map_or("package".into(), |n| n.to_string_lossy().into_owned())));
            }
        }
        l.push((self.shipped_folder().join(kind), "umodo".into()));
        l
    }

    /// The folder of the version of each package that is used: of an app the one that was chosen, else the newest.
    pub fn each_package(&self) -> Vec<PathBuf> {
        let list = |p: &Path| -> Vec<PathBuf> { std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect() };
        let mut kinds = list(&self.packages());
        let apps = self.packages().join("apps");
        kinds.retain(|k| *k != apps);
        let mut out: Vec<PathBuf> = kinds.iter().flat_map(|k| list(k)).filter_map(|p| Some(p.join(umodo_formats::versions::within(&p).pop()?))).collect();
        out.extend(list(&apps).iter().flat_map(|k| list(k)).filter_map(|p| Some(p.join(self.runs(&p)?))));
        out.sort();
        out
    }

    /// A path as it is written in files of the main folder: from its root, if it is inside.
    pub fn short(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).map_or_else(|_| p.to_string_lossy().into_owned(), |p| p.to_string_lossy().replace('\\', "/"))
    }
}

fn device() -> String {
    let n = std::env::var(if cfg!(windows) { "COMPUTERNAME" } else { "HOSTNAME" }).ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok()).unwrap_or_default();
    let n: String = n.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    if n.is_empty() { "this-computer".into() } else { n }
}

/// All files below a folder with one of these endings, without those in folders that are left out.
pub fn files(root: &Path, ends: &[&str], without: &[String]) -> Vec<PathBuf> {
    fn go(p: &Path, ends: &[&str], without: &[String], out: &mut Vec<PathBuf>, depth: usize) {
        let mut l: Vec<_> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        l.sort();
        for p in l {
            let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if without.iter().any(|w| !w.is_empty() && n.contains(w.as_str())) || n.starts_with('_') {
                continue;
            }
            if p.is_dir() {
                if depth < 12 {
                    go(&p, ends, without, out, depth + 1);
                }
            } else if ends.is_empty() || p.extension().is_some_and(|e| ends.iter().any(|x| e.eq_ignore_ascii_case(x))) {
                out.push(p);
            }
        }
    }
    let mut out = vec![];
    go(root, ends, without, &mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_finds_the_main_folder_that_it_is_in() {
        let root = std::env::temp_dir().join(format!("umodo-home-{}", std::process::id()));
        Home::open(&root).unwrap();
        let name = if cfg!(windows) { "umodo.exe" } else { "umodo" };
        let code = root.join("core").join(VERSION).join("code");
        assert_eq!(Home::around(&root.join(name)), Some(root.clone()));
        assert_eq!(Home::around(&code.join(name)), Some(root.clone()));
        assert_eq!(Home::around(&root.join("local").join(name)), None);
        assert_eq!(Home::chosen(&root), None, "its program isn't there yet");
        std::fs::create_dir_all(&code).unwrap();
        std::fs::write(code.join(name), "").unwrap();
        assert_eq!(Home::chosen(&root), Some(code.join(name)));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_main_folder_without_a_name_gets_the_one_of_this_computer() {
        let root = std::env::temp_dir().join(format!("umodo-name-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("umodo.json"), r#"{"umodo":"main/1","core":"0.1.0","keep":5}"#).unwrap();
        assert_eq!(Home::open(&root).unwrap().device(), device());
        let s = std::fs::read_to_string(root.join("umodo.json")).unwrap();
        assert!(s.contains(&device()) && s.contains("\"keep\": 5"), "{s}");
        std::fs::write(root.join("umodo.json"), s.replace(&device(), "another")).unwrap();
        assert_eq!(Home::open(&root).unwrap().device(), "another", "a name that it has stays");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
