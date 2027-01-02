//! The program beside an app, as a test plays it (`helpers.rs` of the core).

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

pub struct Helper {
    s: TcpStream,
    r: BufReader<TcpStream>,
}

impl Helper {
    /// Comes to the door that `local/settings/bridges.json` names, and says `first`. It is let in if it knows the word.
    pub fn with(door: &Path, first: impl FnOnce(&Value) -> Value) -> Helper {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(door).unwrap()).unwrap();
        let s = TcpStream::connect(("127.0.0.1", v["port"].as_u64().unwrap() as u16)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut h = Helper { r: BufReader::new(s.try_clone().unwrap()), s };
        h.say(first(&v["word"]));
        h
    }

    /// The helper of an app, which takes some of its commands.
    pub fn of(app: &str, takes: &[&str], door: &Path) -> Helper {
        Helper::with(door, |word| json!({"word": word, "helper": app, "takes": takes}))
    }

    pub fn say(&mut self, v: Value) {
        writeln!(self.s, "{v}").unwrap();
    }

    /// The next line that it hears. Null: nobody is there any more.
    pub fn hears(&mut self) -> Value {
        use std::io::ErrorKind::{ConnectionAborted, ConnectionReset};
        let mut l = String::new();
        match self.r.read_line(&mut l) {
            Ok(n) if n > 0 => serde_json::from_str(&l).unwrap(),
            Ok(_) => Value::Null,
            Err(e) if matches!(e.kind(), ConnectionReset | ConnectionAborted) => Value::Null,
            Err(e) => panic!("it hears nothing: {e}"),
        }
    }
}
