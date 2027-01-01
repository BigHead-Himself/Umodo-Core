//! Saying what the AI is asked for, with the microphone in "Ask AI". What hears it here is a stand-in for Mindoo.

use serde_json::{Value, json};
use std::sync::Mutex;
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::Ui;
use umodo_sdk::{AreaKind, Command, Cx, Manifest, Run};
use umodo_try::{World, icon, rest, run, shot, until};

/// What it was told to do.
static TOLD: Mutex<Vec<String>> = Mutex::new(vec![]);

#[derive(Default)]
struct Hears(Value);

impl Hears {
    fn is(&self, cx: &Cx, phase: &str, more: Value) {
        cx.call("dictation", json!({"is": {"for": self.0, "phase": phase, "level": 0.6, "more": more}})).unwrap();
    }
}

impl App for Hears {
    fn manifest(&self) -> Manifest {
        Manifest { areas: vec![AreaKind::new("list", "List", "mic", "")], commands: vec![Command::new("dictate", "Dictate into a field", "mic", &[]).quiet()], ..Manifest::new("mindoo", "Mindoo", "mic", 20.0, "Hears") }
    }
    fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {}
    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let what = r.args.text("do");
        TOLD.lock().unwrap().push(what.into());
        match what {
            "start" => {
                self.0 = r.args.get("for").clone();
                self.is(cx, "records", Value::Null);
            }
            "send" => self.is(cx, "done", json!("all pictures of cats")),
            _ => self.is(cx, "gone", Value::Null),
        }
        true
    }
}

fn told() -> Vec<String> {
    std::mem::take(&mut TOLD.lock().unwrap())
}

#[test]
fn what_is_said_gets_into_the_prompt() {
    let w = World::with("dictate", vec![|| Box::new(Hears::default())]);
    let mut q = w.window("explorer", "contents", json!({}));
    run(&mut q, "explorer", "ask-ai", json!({}));
    until(&mut q, "the prompt", |q| q.says("Your prompt here"));
    let mic = icon(&q, "mic").center();
    q.click_at(mic.x, mic.y);
    until(&mut q, "it hears", |_| w.call("explorer", "dictation", Value::Null)["phase"] == "records");
    (0..8).for_each(|_| drop(q.frame()));
    rest(&mut q);
    shot(&q, "ask-hears");
    assert_eq!(told(), ["start"]);
    let mic = icon(&q, "mic").center();
    q.click_at(mic.x, mic.y);
    until(&mut q, "what was said is in the box", |q| q.says("all pictures of cats"));
    assert_eq!(told(), ["send"]);
    // Again, and it is written after that. Closed, nobody is listened to any more.
    let mic = icon(&q, "mic").center();
    q.click_at(mic.x, mic.y);
    until(&mut q, "it hears again", |_| w.call("explorer", "dictation", Value::Null)["phase"] == "records");
    run(&mut q, "explorer", "ask-ai", json!({}));
    until(&mut q, "nobody listens", |_| TOLD.lock().unwrap().iter().any(|t| t == "cancel"));
}
