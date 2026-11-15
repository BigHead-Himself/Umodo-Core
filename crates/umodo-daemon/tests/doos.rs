//! Gate 2: a doo runs with an input and gives an output.

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use umodo_daemon::doo::{Doo, DooError};

fn here(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(name)
}

fn python() -> bool {
    let ok = Command::new("python").arg("--version").output().is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("Python is not installed: skipped");
    }
    ok
}

fn inputs(v: Value) -> Map<String, Value> {
    v.as_object().cloned().expect("an object")
}

#[test]
fn a_doo_runs_with_an_input_and_gives_an_output() {
    if !python() {
        return;
    }
    let doo = Doo::load(here("../../doos/upper.py")).unwrap();
    assert_eq!(doo.header.name, "Upper case");
    let t = Instant::now();
    let out = doo.run(&inputs(json!({ "text": "Umodo, ação" })), Duration::from_secs(10)).unwrap();
    eprintln!("the doo ran in {} ms", t.elapsed().as_millis());
    assert_eq!(out["text"], "UMODO, AÇÃO");
    // A missing input takes its default.
    let today = Doo::load(here("../../doos/today.py")).unwrap();
    let out = today.run(&Map::new(), Duration::from_secs(10)).unwrap();
    assert_eq!(out["text"].as_str().map(str::len), Some(10), "a date as 2026-11-15: {:?}", out["text"]);
}

#[cfg(windows)]
#[test]
fn a_batch_file_doo_reads_its_input_from_the_environment() {
    let doo = Doo::load(here("tests/doos/greet.cmd")).unwrap();
    let out = doo.run(&inputs(json!({ "who": "Umodo" })), Duration::from_secs(10)).unwrap();
    assert_eq!(out["text"], "Hello, Umodo!");
    let out = doo.run(&Map::new(), Duration::from_secs(10)).unwrap();
    assert_eq!(out["text"], "Hello, World!", "the default");
}

#[test]
fn a_doo_that_fails_or_hangs_says_so() {
    if !python() {
        return;
    }
    let err = Doo::load(here("tests/doos/fail.py")).unwrap().run(&Map::new(), Duration::from_secs(10)).unwrap_err();
    assert!(matches!(&err, DooError::Failed { code: Some(3), stderr } if stderr.contains("something went wrong")), "{err}");
    assert!(err.to_string().ends_with("something went wrong"), "{err}");
    let t = Instant::now();
    let err = Doo::load(here("tests/doos/slow.py")).unwrap().run(&Map::new(), Duration::from_millis(600)).unwrap_err();
    assert!(matches!(err, DooError::Timeout(_)), "{err}");
    assert!(t.elapsed() < Duration::from_secs(3), "the doo was ended, not waited for");
}
