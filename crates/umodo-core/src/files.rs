//! What people do with files: move, copy, rename, make, throw away. Nothing is ever written over: what comes to a place
//! where its name is taken gets a number.

use crate::core::Core;
use crate::uses::free_name;
use std::path::{Path, PathBuf};

/// The name without its ending, and the ending with its dot. Folders have none.
fn parts(p: &Path) -> (String, String) {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match name.rfind('.').filter(|i| *i > 0 && !p.is_dir()) {
        Some(i) => (name[..i].into(), name[i..].into()),
        None => (name, String::new()),
    }
}

fn free(folder: &Path, p: &Path) -> PathBuf {
    let (stem, ext) = parts(p);
    free_name(folder, &stem, &ext)
}

fn say(p: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", p.file_name().unwrap_or_default().to_string_lossy())
}

/// Whether somebody could change what is in a folder: not so in those of the system.
pub fn can_change(folder: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::CString::new(folder.as_os_str().as_bytes()).is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK) } == 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let low = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
        let at = low(folder);
        !["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(|r| low(Path::new(&r))).any(|r| at.strip_prefix(&*r).is_some_and(|x| x.is_empty() || x.starts_with('/')))
            && std::fs::metadata(folder).is_ok_and(|m| cfg!(windows) || !m.permissions().readonly())
    }
}

/// A file, or a folder with everything in it.
pub fn copy_all(from: &Path, to: &Path) -> Result<(), String> {
    let m = std::fs::symlink_metadata(from).map_err(|e| say(from, e))?;
    if m.is_symlink() && from.is_dir() {
        return Err(format!("{} is only a link to another folder, and isn't copied", from.display()));
    }
    if m.is_dir() {
        // Its own copy would be in it.
        let l: Vec<_> = std::fs::read_dir(from).map_err(|e| say(from, e))?.flatten().collect();
        std::fs::create_dir(to).map_err(|e| say(to, e))?;
        for e in l {
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        return Ok(());
    }
    if to.exists() {
        return Err(format!("{} is there already", to.display()));
    }
    std::fs::copy(from, to).map_err(|e| say(from, e))?;
    if let (Ok(t), Ok(f)) = (m.modified(), std::fs::File::options().write(true).open(to)) {
        let _ = f.set_modified(t);
    }
    Ok(())
}

/// How much is in it, to compare a copy with what it was made from.
fn weigh(p: &Path) -> (u64, u64) {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| weigh(&e.path())).fold((1, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
        Ok(m) => (1, m.len()),
        Err(_) => (0, 0),
    }
}

/// To another place, also on another disk.
pub fn move_one(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err(format!("{} is there already", to.display()));
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_all(from, to)?;
            if weigh(from) != weigh(to) {
                return Err(format!("{} wasn't copied completely, and stays where it is too", from.display()));
            }
            if from.is_dir() { std::fs::remove_dir_all(from) } else { std::fs::remove_file(from) }.map_err(|e| say(from, e))
        }
        Err(e) => Err(say(from, e)),
    }
}

pub(crate) fn move_back(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|e| say(from, e)).or_else(|_| move_one(from, to))
}

fn is_below(p: &Path, of: &Path) -> bool {
    p == of || p.starts_with(of)
}

impl Core {
    /// Into a folder. Where they are now.
    pub fn move_files(&self, l: &[PathBuf], to: &Path) -> Result<Vec<PathBuf>, String> {
        let mut done: Vec<(PathBuf, PathBuf)> = vec![];
        let mut wrong = None;
        for p in l {
            if p.parent() == Some(to) {
                continue;
            }
            if is_below(to, p) {
                wrong = Some(format!("{} can't go into itself", p.display()));
                break;
            }
            let at = free(to, p);
            match move_one(p, &at) {
                Ok(()) => done.push((p.clone(), at)),
                Err(e) => { wrong = Some(e); break }
            }
        }
        let new = done.iter().map(|x| x.1.clone()).collect();
        if !done.is_empty() {
            self.moved(&if done.len() == 1 { "It is back where it was".to_string() } else { format!("{} things are back where they were", done.len()) }, done);
        }
        wrong.map_or(Ok(new), Err)
    }

    pub fn copy_files(&self, l: &[PathBuf], to: &Path) -> Result<Vec<PathBuf>, String> {
        let mut new = vec![];
        let mut wrong = None;
        for p in l {
            if is_below(to, p) {
                wrong = Some(format!("{} can't be copied into itself", p.display()));
                break;
            }
            let at = free(to, p);
            match copy_all(p, &at) {
                Ok(()) => new.push(at),
                Err(e) => {
                    new.extend(Some(at).filter(|a| a.exists()));
                    wrong = Some(e);
                    break;
                }
            }
        }
        if !new.is_empty() {
            self.made(&if new.len() == 1 { "The copy is gone".to_string() } else { format!("{} copies are gone", new.len()) }, new.clone());
        }
        wrong.map_or(Ok(new), Err)
    }

    pub fn rename_file(&self, p: &Path, name: &str) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\', '\0']) || cfg!(windows) && name.contains(['<', '>', ':', '"', '|', '?', '*']) {
            return Err(format!("\"{name}\" can't be a name"));
        }
        let to = p.parent().ok_or("This has no name of its own")?.join(name);
        if to == p {
            return Ok(to);
        }
        // Only other capitals: the same file.
        if to.exists() && !to.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy()) {
            return Err(format!("There is a \"{name}\" here already"));
        }
        std::fs::rename(p, &to).map_err(|e| say(p, e))?;
        self.moved("It has its old name back", vec![(p.into(), to.clone())]);
        Ok(to)
    }

    pub fn make_folder(&self, at: &Path, name: &str) -> Result<PathBuf, String> {
        let p = free_name(at, name, "");
        std::fs::create_dir(&p).map_err(|e| say(&p, e))?;
        self.made("The new folder is gone", vec![p.clone()]);
        Ok(p)
    }

    pub fn make_file(&self, at: &Path, stem: &str, ext: &str) -> Result<PathBuf, String> {
        let p = free_name(at, stem, ext);
        std::fs::write(&p, "").map_err(|e| say(&p, e))?;
        self.made("The new file is gone", vec![p.clone()]);
        Ok(p)
    }

    /// Beside themselves, with a number.
    pub fn duplicate_files(&self, l: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
        let mut new = vec![];
        for p in l {
            let at = free(p.parent().unwrap_or(p), p);
            copy_all(p, &at)?;
            new.push(at);
        }
        self.made("The copy is gone", new.clone());
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Home, sys::Nothing};
    use std::fs;

    #[test]
    fn files_go_where_they_should_and_come_back() {
        let root = std::env::temp_dir().join(format!("umodo-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let c = Core::open(Home::open(root.join("umodo")).unwrap(), std::sync::Arc::new(Nothing), vec![]);
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir_all(a.join("inner")).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("one.txt"), "1").unwrap();
        fs::write(a.join("inner/two.txt"), "22").unwrap();
        fs::write(b.join("one.txt"), "other").unwrap();
        // A name that is taken gets a number, and nothing is lost.
        let l = c.move_files(&[a.join("one.txt")], &b).unwrap();
        assert_eq!(l, [b.join("one (2).txt")]);
        assert_eq!(fs::read_to_string(b.join("one.txt")).unwrap(), "other");
        c.go_back(false).unwrap();
        assert_eq!(fs::read_to_string(a.join("one.txt")).unwrap(), "1");
        c.go_back(true).unwrap();
        assert!(!a.join("one.txt").exists() && b.join("one (2).txt").exists());
        // Folders with what is in them, but not into themselves.
        let l = c.copy_files(&[a.join("inner")], &b).unwrap();
        assert_eq!(fs::read_to_string(l[0].join("two.txt")).unwrap(), "22");
        assert!(c.copy_files(&[b.clone()], &b.join("inner")).is_err() && c.move_files(&[b.clone()], &b.join("inner")).is_err());
        c.go_back(false).unwrap();
        assert!(!b.join("inner").exists() && a.join("inner/two.txt").exists());
        let p = c.rename_file(&b.join("one.txt"), "One.txt").unwrap();
        assert!(c.rename_file(&p, "one (2).txt").is_err() && c.rename_file(&p, "a/b").is_err());
        assert_eq!(c.make_folder(&b, "New folder").unwrap(), b.join("New folder"));
        // Where "one" and "One" are the same name, there is a second one already.
        assert_eq!(c.duplicate_files(&[p]).unwrap(), [b.join(if cfg!(windows) { "One (3).txt" } else { "One (2).txt" })]);
        let _ = fs::remove_dir_all(&root);
    }
}
