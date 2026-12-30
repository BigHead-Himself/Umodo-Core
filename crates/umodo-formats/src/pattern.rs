//! Paths with holes: `{artist}/{album} ({year})/{track} - {title}.flac`.
//!
//! `*` is any text within a name, `**` any folders, `?` one letter. A name in braces is any text within a name that is
//! remembered under that name. Capital and small letters count as the same, as in a search. A `/` at the end means
//! folders.

use std::collections::BTreeMap;

/// Names that every file has, without being named in the pattern.
pub const ALWAYS: &[&str] = &["name", "stem", "ext", "folder"];

#[derive(Clone, Debug)]
pub struct Paths {
    regex: regex::Regex,
    names: Vec<String>,
    /// For folders rather than files.
    pub folders: bool,
}

impl Paths {
    pub fn read(s: &str) -> Result<Paths, String> {
        let folders = s.ends_with('/');
        let body = s.strip_suffix('/').unwrap_or(s);
        let body = body.strip_prefix("./").unwrap_or(body);
        if body.is_empty() {
            return Err("no path is named, like \"**/*.jpg\"".into());
        }
        let mut re = String::from("(?is)^");
        let mut names: Vec<String> = vec![];
        let mut c = body.chars().peekable();
        let mut start = true;
        while let Some(x) = c.next() {
            match x {
                '*' if c.peek() == Some(&'*') => {
                    c.next();
                    // `**/` also stands for no folder at all.
                    if start && c.peek() == Some(&'/') {
                        c.next();
                        re.push_str("(?:[^/]+/)*");
                        continue;
                    }
                    re.push_str(".*");
                }
                '*' => re.push_str("[^/]*"),
                '?' => re.push_str("[^/]"),
                '{' => {
                    let mut name = String::new();
                    loop {
                        match c.next() {
                            Some('}') => break,
                            Some(y) if y != '{' && y != '/' => name.push(y),
                            _ => return Err(format!("the brace before \"{name}\" isn't closed")),
                        }
                    }
                    let name = name.trim().to_lowercase();
                    if name.is_empty() {
                        return Err("{ } needs a name, or use * for any text".into());
                    }
                    if ALWAYS.contains(&name.as_str()) {
                        return Err(format!("{{{name}}} is always there, so nothing else can be called that; use * here"));
                    }
                    if names.contains(&name) {
                        return Err(format!("{{{name}}} is there twice"));
                    }
                    names.push(name);
                    // As little as possible, so that " - " splits at the first place.
                    re.push_str("([^/]+?)");
                }
                '\\' => return Err("folders are separated with /, not \\".into()),
                x => re.push_str(&regex::escape(x.encode_utf8(&mut [0; 4]))),
            }
            start = x == '/';
        }
        re.push('$');
        let regex = regex::Regex::new(&re).map_err(|_| "is too long".to_string())?;
        Ok(Paths { regex, names, folders })
    }

    pub fn names(&self) -> Vec<String> {
        self.names.clone()
    }

    /// Whether a path below the folder fits, and what stands in the holes.
    pub fn fits(&self, path: &str) -> Option<BTreeMap<String, String>> {
        let found = self.regex.captures(path)?;
        let mut out: BTreeMap<String, String> = self.names.iter().enumerate().map(|(i, n)| (n.clone(), found[i + 1].trim().to_string())).collect();
        let mut parts = path.rsplit('/');
        let name = parts.next().unwrap_or("");
        let (stem, ext) = if self.folders { (name, "") } else { name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).unwrap_or((name, "")) };
        for (k, v) in [("name", name), ("stem", stem), ("ext", ext), ("folder", parts.next().unwrap_or(""))] {
            out.insert(k.into(), v.into());
        }
        Some(out)
    }
}

/// The names in braces in a text.
pub fn holes(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((name, more)) = after.split_once('}') else { break };
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || " _-".contains(c)) {
            out.push(name.trim().to_lowercase());
        }
        rest = more;
    }
    out
}

/// Puts the values into the holes. A name that isn't known stays as it is.
pub fn fill(text: &str, with: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        match after.split_once('}').and_then(|(n, more)| with.get(&n.trim().to_lowercase()).map(|v| (v, more))) {
            Some((v, more)) => {
                out.push_str(v);
                rest = more;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_with_holes() {
        let p = Paths::read("{artist}/{album} ({year})/{track} - {title}.flac").unwrap();
        let f = p.fits("Nina Simone/Pastel Blues (1965)/10 - Sinnerman.FLAC").unwrap();
        assert_eq!(
            (f["artist"].as_str(), f["album"].as_str(), f["year"].as_str(), f["track"].as_str(), f["title"].as_str()),
            ("Nina Simone", "Pastel Blues", "1965", "10", "Sinnerman")
        );
        assert_eq!((f["folder"].as_str(), f["stem"].as_str(), f["ext"].as_str()), ("Pastel Blues (1965)", "10 - Sinnerman", "FLAC"));
        assert_eq!(fill("{Title} by {artist} {what}", &f), "Sinnerman by Nina Simone {what}");
        assert!(p.fits("Nina Simone/10 - Sinnerman.flac").is_none());
        for (pat, path, fits) in [
            ("**/*.jpg", "a.jpg", true),
            ("**/*.jpg", "x/y/a.JPG", true),
            ("*.jpg", "x/a.jpg", false),
            ("x/**", "x/y/z", true),
            ("img?.png", "img1.png", true),
            ("img?.png", "img12.png", false),
            ("a.b", "axb", false),
            ("*/", "Trips", true),
            ("**/Trips/*/", "A/Trips/Rome", true),
        ] {
            assert_eq!(Paths::read(pat).unwrap().fits(path).is_some(), fits, "{pat} {path}");
        }
        assert!(Paths::read("*/").unwrap().folders);
        for bad in ["", "/", "{a", "{}", "{a}{a}", "a\\b", "{name}.x"] {
            assert!(Paths::read(bad).is_err(), "{bad}");
        }
        assert_eq!(holes("{a} and {B c} {not: this} {"), ["a", "b c"]);
    }
}
