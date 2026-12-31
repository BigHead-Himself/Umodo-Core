//! Asks the AI that is on this computer: Claude Code, with the account that it is signed in with. It answers with a text and
//! can do nothing else: it has no tools, sees no files, and leaves no chat behind.

use crate::Waker;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Where Claude Code is, if it is there.
pub fn find() -> Option<PathBuf> {
    // For tests, or for another place.
    if let Some(p) = std::env::var_os("UMODO_AI") {
        return Some(PathBuf::from(p)).filter(|p| p.is_file());
    }
    let name = if cfg!(windows) { "claude.exe" } else { "claude" };
    let in_path = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|p| p.is_file()));
    in_path.or_else(|| std::env::home_dir().map(|h| h.join(".local").join("bin").join(name)).filter(|p| p.is_file()))
}

enum Now {
    Works(Option<Child>),
    Done(Result<String, String>),
}

/// A question that was asked. Dropping it stops the AI.
pub struct Asked(Arc<Mutex<Now>>);

impl Asked {
    /// The answer, as soon as it is there.
    pub fn answer(&self) -> Option<Result<String, String>> {
        match &*self.0.lock().unwrap() { Now::Done(r) => Some(r.clone()), _ => None }
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        if let Now::Works(Some(c)) = &mut *self.0.lock().unwrap() {
            let _ = c.kill();
        }
    }
}

fn hidden(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        c.creation_flags(0x0800_0000);
    }
    let _ = c;
}

/// Asks. `about`: who the AI is here, what it knows and how it answers; `text`: what somebody wrote.
pub fn ask(about: &str, text: &str, waker: Waker) -> Asked {
    let state = Arc::new(Mutex::new(Now::Works(None)));
    let (s, about, text) = (state.clone(), about.to_string(), text.to_string());
    std::thread::spawn(move || {
        let r = work(&s, &about, &text);
        *s.lock().unwrap() = Now::Done(r);
        waker.wake();
    });
    Asked(state)
}

fn work(state: &Mutex<Now>, about: &str, text: &str) -> Result<String, String> {
    let exe = find().ok_or("Claude Code isn't on this computer")?;
    let mut c = Command::new(exe);
    c.args(["-p", "--model", "sonnet", "--tools", "", "--strict-mcp-config", "--no-session-persistence", "--output-format", "json", "--max-turns", "1", "--system-prompt", about]);
    c.env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1").env("CLAUDE_CODE_DISABLE_TERMINAL_TITLE", "1").current_dir(std::env::temp_dir());
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hidden(&mut c);
    let mut child = c.spawn().map_err(|e| format!("Claude Code didn't start: {e}"))?;
    let (mut i, mut o, mut e) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
    *state.lock().unwrap() = Now::Works(Some(child));
    i.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    drop(i);
    let err = std::thread::spawn(move || { let mut s = String::new(); let _ = e.read_to_string(&mut s); s });
    let mut out = String::new();
    o.read_to_string(&mut out).map_err(|e| e.to_string())?;
    let err = err.join().unwrap_or_default();
    if let Now::Works(Some(c)) = &mut *state.lock().unwrap() {
        let _ = c.wait();
    }
    read(&out).unwrap_or_else(|| Err(err.lines().rfind(|l| !l.trim().is_empty()).map_or("It gave no answer".into(), |l| l.trim().to_string())))
}

/// The answer in what Claude Code wrote.
fn read(out: &str) -> Option<Result<String, String>> {
    let j: serde_json::Value = serde_json::from_str(out.trim()).ok()?;
    let s = j["result"].as_str().unwrap_or("").trim().to_string();
    Some(if j["is_error"] == true { Err(if s.is_empty() { "It gave no answer".into() } else { s }) } else { Ok(s) })
}

/// The part of an answer that was asked for: what stands between ``` signs, or all of it.
pub fn bare(answer: &str) -> String {
    let s = answer.trim();
    match s.split("```").collect::<Vec<_>>()[..] {
        [_, code, ..] => code.split_once('\n').filter(|(l, _)| !l.contains(' ')).map_or(code, |x| x.1).trim().to_string(),
        _ => s.trim_matches('`').trim().to_string(),
    }
}

/// Reads a text aloud, with the voice of the system.
pub fn speak(text: &str) {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", "Add-Type -AssemblyName System.Speech; (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak($env:UMODO_SAY)"]).env("UMODO_SAY", text);
        c
    } else {
        let mut c = Command::new(if cfg!(target_os = "macos") { "say" } else { "spd-say" });
        c.arg(text);
        c
    };
    hidden(&mut c);
    let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read() {
        assert_eq!(read(r#"{"type":"result","is_error":false,"result":" rating:>4\n"}"#), Some(Ok("rating:>4".into())));
        assert_eq!(read(r#"{"is_error":true,"result":"Not signed in"}"#), Some(Err("Not signed in".into())));
        assert_eq!(read("no json"), None);
        assert_eq!(bare("Here it is:\n```text\n@song rating:>4\n```\nDone."), "@song rating:>4");
        assert_eq!(bare("`@song`"), "@song");
        assert_eq!(bare("```@song live```"), "@song live");
    }
}
