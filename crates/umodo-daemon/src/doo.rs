//! Doos: a code file or a program that declares its inputs and outputs. The
//! runner starts it, hands it its inputs and reads its outputs.
//!
//! A doo declares itself in a block of comment lines near its top, after a
//! line that says `umodo doo`. The rest of the block is YAML:
//!
//! ```text
//! # umodo doo
//! # name: Upper case
//! # inputs:
//! #   - { name: text, type: text, default: "" }
//! # outputs:
//! #   - { name: text, type: text }
//! ```
//!
//! Any comment marker works (`#`, `//`, `;`, `--`, `rem`, `::`), so the same
//! header serves every language. The doo gets its inputs as one JSON object
//! on standard input, and each of them also as an environment variable
//! `UMODO_IN_<NAME>` for languages where JSON is awkward. It answers with one
//! JSON object on standard output; a doo with one output may print just its
//! value.

use serde::Deserialize;
use serde_json::{Map, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    #[default]
    Text,
    Bool,
    Number,
}

/// An input or an output of a doo. Menus, doo blocks and described panels
/// show a control for it from its type.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: FieldType,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Header {
    pub name: String,
    #[serde(default)]
    pub inputs: Vec<Field>,
    #[serde(default)]
    pub outputs: Vec<Field>,
}

#[derive(Clone, Debug)]
pub struct Doo {
    pub path: PathBuf,
    pub header: Header,
}

#[derive(Debug)]
pub enum DooError {
    /// The doo could not be read or has no header.
    Load(String),
    /// Its program could not be started.
    Start(String),
    /// It ended with an error.
    Failed { code: Option<i32>, stderr: String },
    /// It took longer than allowed, and was ended.
    Timeout(Duration),
    /// What it printed is not its outputs.
    Output(String),
}

impl std::fmt::Display for DooError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DooError::Load(e) => write!(f, "cannot read the doo: {e}"),
            DooError::Start(e) => write!(f, "cannot start the doo: {e}"),
            DooError::Failed { code, stderr } => {
                let last = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                match code {
                    Some(c) => write!(f, "the doo failed (code {c}): {last}"),
                    None => write!(f, "the doo failed: {last}"),
                }
            }
            DooError::Timeout(t) => write!(f, "the doo took longer than {} s and was ended", t.as_secs_f32()),
            DooError::Output(text) => write!(f, "the doo printed something that is not its outputs: {text}"),
        }
    }
}

impl std::error::Error for DooError {}

const MARKERS: [&str; 6] = ["#", "//", ";", "--", "::", "rem"];

/// Finds the header in the text of a doo.
pub fn read_header(text: &str) -> Result<Header, String> {
    let lines: Vec<&str> = text.lines().take(60).collect();
    let comment = |line: &str| -> Option<(&'static str, String)> {
        let t = line.trim_start();
        MARKERS.iter().find_map(|m| {
            let rest = if m.chars().all(char::is_alphabetic) {
                // "rem" counts in any case, and only as a word.
                let head = t.get(..m.len())?;
                let rest = &t[m.len()..];
                (head.eq_ignore_ascii_case(m) && (rest.is_empty() || rest.starts_with(' '))).then_some(rest)?
            } else {
                t.strip_prefix(m)?
            };
            Some((*m, rest.strip_prefix(' ').unwrap_or(rest).to_string()))
        })
    };
    let start = lines
        .iter()
        .position(|l| comment(l).is_some_and(|(_, rest)| rest.trim().eq_ignore_ascii_case("umodo doo")))
        .ok_or("no \"umodo doo\" line near the top")?;
    let (marker, _) = comment(lines[start]).expect("found above");
    let mut yaml = String::new();
    for line in &lines[start + 1..] {
        match comment(line) {
            Some((m, rest)) if m == marker => {
                yaml.push_str(&rest);
                yaml.push('\n');
            }
            _ => break,
        }
    }
    serde_norway::from_str(&yaml).map_err(|e| format!("the header is not valid: {e}"))
}

/// The environment variable that carries an input: `UMODO_IN_` and the name
/// in capitals, with anything other than letters and digits made `_`.
pub fn env_name(input: &str) -> String {
    let mut s = String::from("UMODO_IN_");
    s.extend(input.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }));
    s
}

impl Doo {
    pub fn load(path: impl AsRef<Path>) -> Result<Doo, DooError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| DooError::Load(format!("{}: {e}", path.display())))?;
        let header = read_header(&text).map_err(|e| DooError::Load(format!("{}: {e}", path.display())))?;
        Ok(Doo { path: path.to_path_buf(), header })
    }

    /// The program that runs the doo, chosen by the file's extension.
    fn command(&self) -> Command {
        let p = self.path.as_os_str();
        let ext = self.path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut c = match ext.as_str() {
            "py" | "pyw" => {
                let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
                c.arg(p).env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
                c
            }
            "ps1" => {
                let mut c = Command::new("pwsh");
                c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(p);
                c
            }
            "cmd" | "bat" => {
                let mut c = Command::new("cmd");
                c.args(["/D", "/C"]).arg(p);
                c
            }
            "js" | "mjs" => {
                let mut c = Command::new("node");
                c.arg(p);
                c
            }
            _ => Command::new(p),
        };
        #[cfg(windows)]
        {
            // No console window flashes up when the daemon runs a doo.
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c
    }

    /// Runs the doo with these inputs; missing inputs get their defaults.
    /// Waits at most `timeout`, then ends it.
    pub fn run(&self, inputs: &Map<String, Value>, timeout: Duration) -> Result<Map<String, Value>, DooError> {
        let mut all = Map::new();
        for f in &self.header.inputs {
            if let Some(v) = inputs.get(&f.name).or(f.default.as_ref()) {
                all.insert(f.name.clone(), v.clone());
            }
        }
        for (k, v) in inputs {
            all.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut cmd = self.command();
        for (k, v) in &all {
            let text = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            cmd.env(env_name(k), text);
        }
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            cmd.current_dir(dir);
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| DooError::Start(format!("{}: {e}", self.path.display())))?;
        // Standard input, output and error each get a thread, so that a doo
        // that writes much before it reads cannot get stuck.
        let input = serde_json::to_vec(&Value::Object(all)).expect("JSON values can be written");
        let mut stdin = child.stdin.take().expect("piped");
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let reader = std::thread::spawn(move || {
            let mut v = Vec::new();
            let _ = out.read_to_end(&mut v);
            v
        });
        let err_reader = std::thread::spawn(move || {
            let mut v = Vec::new();
            let _ = err.read_to_end(&mut v);
            v
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(DooError::Timeout(timeout));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => return Err(DooError::Start(e.to_string())),
            }
        };
        let _ = writer.join();
        let stdout = reader.join().unwrap_or_default();
        let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
        if !status.success() {
            return Err(DooError::Failed { code: status.code(), stderr });
        }
        self.outputs(&String::from_utf8_lossy(&stdout))
    }

    fn outputs(&self, printed: &str) -> Result<Map<String, Value>, DooError> {
        let text = printed.trim();
        // The whole of it as JSON, or else its last line (what came before may be messages).
        let parsed = serde_json::from_str::<Value>(text).ok().or_else(|| text.lines().rev().find(|l| !l.trim().is_empty()).and_then(|l| serde_json::from_str(l.trim()).ok()));
        match parsed {
            Some(Value::Object(map)) => Ok(map),
            _ if self.header.outputs.len() == 1 => {
                let mut map = Map::new();
                map.insert(self.header.outputs[0].name.clone(), Value::String(text.to_string()));
                Ok(map)
            }
            _ => Err(DooError::Output(text.chars().take(200).collect())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_found_under_any_comment_marker() {
        let py = "#!/usr/bin/env python\n# umodo doo\n# name: Upper case\n# inputs:\n#   - { name: text, type: text, default: \"\" }\n# outputs:\n#   - { name: text }\nimport sys\n";
        let h = read_header(py).unwrap();
        assert_eq!(h.name, "Upper case");
        assert_eq!(h.inputs[0].name, "text");
        assert_eq!(h.inputs[0].default, Some(Value::String(String::new())));
        assert_eq!(h.outputs[0].kind, FieldType::Text);

        let bat = "@echo off\nREM umodo doo\nrem name: Greet\nrem inputs:\nrem   - { name: who, default: World }\necho hi\n";
        let h = read_header(bat).unwrap();
        assert_eq!((h.name.as_str(), h.inputs[0].name.as_str()), ("Greet", "who"));

        let js = "// umodo doo\n// name: Add\n// inputs:\n//   - { name: a, type: number }\n//   - { name: b, type: number }\nconst x = 1;\n";
        let h = read_header(js).unwrap();
        assert_eq!(h.inputs.iter().map(|f| f.kind).collect::<Vec<_>>(), [FieldType::Number, FieldType::Number]);

        assert!(read_header("print('no header')\n").is_err());
        assert!(read_header("# umodo doo\n# name: [unclosed\n").is_err());
        assert!(read_header("# remark\n# umodo doo\n# name: X\n").is_ok(), "\"remark\" is no marker but # is");
    }

    #[test]
    fn inputs_become_environment_variables() {
        assert_eq!(env_name("text"), "UMODO_IN_TEXT");
        assert_eq!(env_name("file-path"), "UMODO_IN_FILE_PATH");
    }
}
