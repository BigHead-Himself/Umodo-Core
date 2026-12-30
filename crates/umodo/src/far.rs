//! Asks the Umodo that is running already.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

/// Where it listens, and the word that it wants to hear first, are in a file that only this person can read.
pub fn ask(home: &Path, what: &str, with: Value) -> Result<Value, String> {
    let p = home.join("local/settings/bridges.json");
    let mut why = String::new();
    // It may be starting just now.
    for _ in 0..50 {
        let v: Value = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let port = v["port"].as_u64().unwrap_or(0) as u16;
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => return talk(s, json!({"word": v["word"], "call": what, "with": with})),
            Err(e) => why = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("Umodo is running, but doesn't answer: {why}"))
}

fn talk(mut s: TcpStream, ask: Value) -> Result<Value, String> {
    let e = |e: std::io::Error| format!("Umodo doesn't answer: {e}");
    s.set_nodelay(true).map_err(e)?;
    writeln!(s, "{ask}").map_err(e)?;
    let mut l = String::new();
    BufReader::new(s).read_line(&mut l).map_err(e)?;
    let v: Value = serde_json::from_str(l.trim()).map_err(|e| format!("Umodo doesn't answer: {e}"))?;
    match v["problem"].as_str() { Some(p) => Err(p.into()), None => Ok(v["gives"].clone()) }
}
