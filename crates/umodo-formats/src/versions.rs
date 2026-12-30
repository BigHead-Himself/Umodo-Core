//! Versions that are beside each other, each in a folder that is called like it: `core/0.1.0`, `packages/apps/main/tracker/0.1.1-test.2`.

use std::cmp::Ordering;
use std::path::Path;

/// Older before newer. What comes before a version that is finished is older than it: 0.1.0, 0.1.1-test.2, 0.1.1-test.10, 0.1.1.
pub fn compare(a: &str, b: &str) -> Ordering {
    let part = |v: &str| v.split_once('-').map_or((v.to_string(), None), |(v, before)| (v.to_string(), Some(before.to_string())));
    let ((a, x), (b, y)) = (part(a), part(b));
    crate::query::natural(&a, &b).then_with(|| match (x, y) {
        (None, None) => Ordering::Equal,
        (None, _) => Ordering::Greater,
        (_, None) => Ordering::Less,
        (Some(x), Some(y)) => crate::query::natural(&x, &y),
    })
}

/// The versions in a folder, the oldest first. What begins with a dot isn't there yet.
pub fn within(folder: &Path) -> Vec<String> {
    let l = std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| e.path().is_dir());
    let mut l: Vec<String> = l.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    l.sort_by(|a, b| compare(a, b));
    l
}

/// Takes away what is older than `now`, but for the last few of them.
pub fn tidy(folder: &Path, now: &str, keep: usize) {
    let old: Vec<String> = within(folder).into_iter().filter(|v| compare(v, now).is_lt()).collect();
    for v in &old[..old.len().saturating_sub(keep)] {
        // One that is in use stays until the next time.
        let _ = std::fs::remove_dir_all(folder.join(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_is_older_than_what_it_was_for() {
        let mut l = ["0.1.1", "0.1.1-test.10", "0.1.0", "0.2.0-test.1", "0.1.1-test.2", "0.1.10"];
        l.sort_by(|a, b| compare(a, b));
        assert_eq!(l, ["0.1.0", "0.1.1-test.2", "0.1.1-test.10", "0.1.1", "0.1.10", "0.2.0-test.1"]);
    }

    #[test]
    fn only_the_last_old_ones_are_kept() {
        let d = std::env::temp_dir().join(format!("umodo-versions-{}", std::process::id()));
        for v in ["0.1.0", "0.1.1", "0.1.2", "0.1.3", "0.1.4", ".getting"] {
            std::fs::create_dir_all(d.join(v)).unwrap();
        }
        tidy(&d, "0.1.3", 2);
        assert_eq!(within(&d), ["0.1.1", "0.1.2", "0.1.3", "0.1.4"], "a newer one stays too");
        assert!(d.join(".getting").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
