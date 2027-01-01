//! What hotkeys do, key by key.

use bindcore::*;
use serde_json::json;
use std::sync::Arc;
use umodo_formats::time::Now;
use umodo_formats::types::doo::Keys as KeySet;

fn set(name: &str, user: bool, mut keys: serde_json::Value) -> Set {
    keys["umodo"] = json!("keys/1");
    Set { name: name.into(), user, keys: serde_json::from_value::<KeySet>(keys).unwrap(), ..Default::default() }
}

struct Try {
    m: Matcher,
    world: World,
    time: f64,
    mouse: (f64, f64),
    out: Vec<String>,
}

impl Try {
    fn new(sets: Vec<Set>) -> Try {
        let t = Table::new(sets, &|_| None);
        assert!(t.wrong.is_empty(), "{:?}", t.wrong);
        Try { m: Matcher::new(Arc::new(t)), world: World::default(), time: 0.0, mouse: (0.0, 0.0), out: vec![] }
    }

    fn one(keys: serde_json::Value) -> Try {
        Try::new(vec![set("a", false, json!({ "keys": keys }))])
    }

    fn say(&mut self, what: &str, v: Verdict) {
        for (c, d) in v.send {
            self.out.push(format!("send {}{}", c.name(), if d { "↓" } else { "↑" }));
        }
        for f in v.fires {
            let id = f.bound().id.split_once('/').unwrap().1;
            self.out.push(match f.phase {
                Phase::Once if f.erase > 0 => format!("{id} -{}{}", f.erase, f.after.map_or(String::new(), |c| format!(" {c:?}"))),
                Phase::Once => id.into(),
                p => format!("{id} {p:?}"),
            });
        }
        for (c, d) in v.then {
            self.out.push(format!("then {}{}", c.name(), if d { "↓" } else { "↑" }));
        }
        if v.pass {
            self.out.push(what.into());
        }
    }

    fn key(&mut self, name: &str, down: bool) {
        let c = Code::of(&umodo_formats::keys::Key::read(name).unwrap(), &|_| None).unwrap();
        let types = name.chars().next().filter(|_| name.chars().count() == 1).or((name == "Space").then_some(' ')).filter(|_| down).map(|c| c.to_ascii_lowercase());
        let i = Input { code: Some(c), place: None, down, time: self.time, mouse: self.mouse, types };
        let (world, now) = (self.world.clone(), Now::fixed("2026-11-18T14:30"));
        let v = self.m.feed(i, |b| b.when.iter().all(|c| world.holds(c, &now)));
        self.say(&format!("{name}{}", if down { "↓" } else { "↑" }), v);
    }

    /// "Ctrl↓ C↓ C↑ 100 Ctrl↑": keys, and milliseconds.
    fn go(&mut self, s: &str) -> String {
        self.out.clear();
        for w in s.split_whitespace() {
            if let Ok(ms) = w.parse::<f64>() {
                self.time += ms;
                while self.m.next().is_some_and(|n| n <= self.time) {
                    let v = self.m.tick(self.m.next().unwrap());
                    self.say("", v);
                }
            } else if let Some(k) = w.strip_suffix('↓') {
                self.key(k, true);
            } else if let Some(k) = w.strip_suffix('↑') {
                self.key(k, false);
            } else {
                // A whole press.
                self.key(w, true);
                self.key(w, false);
            }
            self.time += 1.0;
        }
        self.out.join(", ")
    }
}

#[test]
fn chords() {
    let mut t = Try::one(json!([{ "hotkey": "Ctrl+Shift+G", "id": "git", "does": "x" }, { "hotkey": "Ctrl+G", "id": "find", "does": "x" }]));
    assert_eq!(t.go("LCtrl↓ G↓ G↑ LCtrl↑"), "LCtrl↓, find, LCtrl↑");
    assert_eq!(t.go("LCtrl↓ RShift↓ G RShift↑ LCtrl↑"), "LCtrl↓, RShift↓, git, RShift↑, LCtrl↑");
    // With Alt, it is another combination.
    assert_eq!(t.go("LCtrl↓ LAlt↓ G LAlt↑ LCtrl↑"), "LCtrl↓, LAlt↓, G↓, G↑, LAlt↑, LCtrl↑");
    // The keyboard repeats G, and nothing runs again.
    assert_eq!(t.go("LCtrl↓ G↓ G↓ G↓ G↑ LCtrl↑"), "LCtrl↓, find, LCtrl↑");
}

#[test]
fn any_key_can_lead_and_keeps_its_own_job() {
    let mut t = Try::one(json!([{ "hotkey": "CapsLock+D", "id": "draw", "does": "x" }, { "hotkey": "[Backquote]+LMouse", "id": "jump", "type": "drag", "does": "x" }]));
    assert_eq!(t.go("CapsLock↓ D↓ D↑ CapsLock↑"), "draw");
    assert_eq!(t.go("CapsLock"), "send CapsLock↓, send CapsLock↑");
    // Held for long with nothing else, somebody has changed their mind.
    assert_eq!(t.go("CapsLock↓ 900 CapsLock↑"), "");
    assert_eq!(t.go("D"), "D↓, D↑");
    assert_eq!(t.go("[Backquote]↓ LMouse↓ 200 LMouse↑ [Backquote]↑"), "jump Start, jump End");
}

/// What is held back goes down after all if another key shows that it isn't leading anything.
#[test]
fn keys_that_lead_nothing_are_given_back() {
    let keys = json!([
        { "hotkey": "CapsLock+D", "id": "draw", "does": "x" },
        { "hotkey": "Tab+1", "id": "tab", "does": "x" },
        { "hotkey": "Enter+Ctrl", "id": "send", "does": "x" },
        { "hotkey": "Enter", "id": "line", "does": "x" }
    ]);
    let mut t = Try::one(keys.clone());
    assert_eq!(t.go("Tab↓ A↓ Tab↑ A↑"), "send Tab↓, A↓, Tab↑, A↑");
    // Given back, it can still lead.
    assert_eq!(t.go("Tab↓ A 1↓ 1↑ Tab↑"), "send Tab↓, A↓, A↑, tab, Tab↑");
    // CapsLock would switch something.
    assert_eq!(t.go("CapsLock↓ B CapsLock↑"), "B↓, B↑");
    // Written quickly, both are down for a moment.
    assert_eq!(t.go("Enter↓ A↓ Enter↑ A↑"), "line, A↓, A↑");
    assert_eq!(t.go("Enter↓ RCtrl↓ RCtrl↑ Enter↑"), "send");
    // With other keys held, they lead nothing from the start.
    assert_eq!(t.go("Shift↓ Tab↓ Shift↑ Tab↑"), "Shift↓, Tab↓, Shift↑, Tab↑");
    assert_eq!(t.go("Shift↓ CapsLock↓ Shift↑ D↓ D↑ CapsLock↑"), "Shift↓, Shift↑, draw");
    // Another program with hotkeys wants to know of CapsLock, too.
    let mut t = Try::one(keys);
    t.m.beside = true;
    assert_eq!(t.go("CapsLock↓ B CapsLock↑"), "send CapsLock↓, B↓, B↑, CapsLock↑");
    assert_eq!(t.go("CapsLock↓ D CapsLock↑"), "draw");
}

/// The right button leads the left one, and still clicks and drags.
/// Held on, Enter writes one line after the other, also if it leads a hotkey.
#[test]
fn enter_repeats_although_it_leads() {
    let mut t = Try::one(json!([{"hotkey": "Enter+RCtrl", "id": "x", "does": "a:b"}]));
    assert_eq!(t.go("Enter↓ 60 Enter↑"), "send Enter↓, send Enter↑");
    assert_eq!(t.go("Enter↓ 450 Enter↑"), "send Enter↓, send Enter↑");
    assert_eq!(t.go("Enter↓ 500 Enter↓ 30 Enter↓ 30 Enter↑"), "Enter↓, Enter↓, Enter↑");
    assert_eq!(t.go("Enter↓ 60 RCtrl↓ RCtrl↑ Enter↑"), "x");
}

#[test]
fn buttons_of_the_mouse_can_lead() {
    let mut t = Try::one(json!([{ "hotkey": "RMouse+LMouse", "id": "menu", "does": "x" }]));
    assert_eq!(t.go("RMouse↓ 60 LMouse↓ 60 LMouse↑ RMouse↑"), "menu");
    assert_eq!(t.go("RMouse↓ 60 LMouse↓ 60 RMouse↑ LMouse↑"), "menu");
    assert_eq!(t.go("RMouse↓ 450 RMouse↑"), "send RMouse↓, send RMouse↑");
    assert_eq!(t.go("RMouse↓ 900 RMouse↑"), "send RMouse↓, RMouse↑");
    t.out.clear();
    t.key("RMouse", true);
    assert_eq!(t.m.moved(5.0, 5.0).send, []);
    assert_eq!(t.m.moved(30.0, 0.0).send, [(Code(2), true)]);
    t.key("RMouse", false);
    assert_eq!(t.out, ["RMouse↑"]);
}

/// What a hotkey has begun lasts until its key is let go, whatever happens meanwhile.
#[test]
fn drags() {
    let keys = json!([{ "hotkey": "MMouse", "id": "hand", "type": "drag", "does": "x" }, { "hotkey": "Ctrl+Alt+LMouse", "id": "turn", "type": "drag", "does": "x" }]);
    let mut t = Try::one(keys.clone());
    assert_eq!(t.go("MMouse↓ 900 A MMouse↑"), "hand Start, A↓, A↑, hand End");
    // Programs hear that the keys which lead it are up, until it is over. Those that were let go before stay up.
    assert_eq!(t.go("LCtrl↓ LAlt↓ LMouse↓ LAlt↓ 200 LAlt↑ LMouse↑ LCtrl↑"), "LCtrl↓, LAlt↓, send LCtrl↑, send LAlt↑, turn Start, turn End, then LCtrl↓, LCtrl↑");
    // Another key that is pressed meanwhile is for the program.
    assert_eq!(t.go("MMouse↓ LShift↓ LShift↑ MMouse↑"), "hand Start, LShift↓, LShift↑, hand End");

    // Other hotkeys hold meanwhile.
    t.go("MMouse↓");
    t.m.set(Arc::new(Table::new(vec![set("b", false, json!({ "keys": [{ "hotkey": "A", "id": "a", "does": "x" }] }))], &|_| None)));
    assert_eq!(t.go("A MMouse↑ MMouse"), "a, hand End, MMouse↓, MMouse↑");
    // Hotkeys are switched off, and nobody listens any more.
    let mut t = Try::one(keys);
    t.go("MMouse↓");
    let v = t.m.reset();
    t.out.clear();
    t.say("", v);
    assert_eq!(t.out, ["hand End"]);
    assert_eq!(t.go("MMouse↑"), "MMouse↑");
    // It was let go while the screen was locked.
    assert_eq!(t.go("MMouse↓ 5000 MMouse↓ MMouse↑"), "hand Start, hand End, hand Start, hand End");
}

#[test]
fn twice() {
    let mut t = Try::one(json!([{ "hotkey": "F2", "id": "two", "type": "twice", "does": "x", "does-twice": "y" }]));
    assert_eq!(t.go("F2 100 F2 500"), "two Twice");
    assert_eq!(t.go("F2 500"), "two");
    // Another key decides it at once.
    assert_eq!(t.go("F2 50 A"), "two, A↓, A↑");
}

#[test]
fn loops_and_releases() {
    let mut t = Try::one(json!([
        { "hotkey": "F3", "id": "more", "type": "loop", "every": "100ms", "times": 3, "does": "x" },
        { "hotkey": "F4", "id": "on", "type": "loop", "every": "100ms", "does": "x" },
        { "hotkey": "F5", "id": "up", "type": "release", "does": "x" },
        { "hotkey": "F5", "id": "down", "does": "x" }
    ]));
    assert_eq!(t.go("F3↓ 1000 F3↑"), "more Again(1), more Again(2), more Again(3)");
    assert_eq!(t.go("F4↓ 250 F4↑ 500"), "on Again(1), on Again(2), on Again(3)");
    assert_eq!(t.go("F5↓ 300 F5↑"), "down, up");
}

#[test]
fn quick() {
    let mut t = Try::one(json!([{ "hotkey": "RMouse", "id": "menu", "type": "quick", "does": "x" }, { "hotkey": "RMouse+N", "id": "tab", "does": "x" }]));
    assert_eq!(t.go("RMouse↓ 80 RMouse↑"), "menu");
    // Held for longer it is what it always is.
    assert_eq!(t.go("RMouse↓ 400 RMouse↑"), "send RMouse↓, RMouse↑");
    // It leads another one.
    assert_eq!(t.go("RMouse↓ 50 N↓ N↑ RMouse↑"), "tab");
    // A drag is no quick press.
    t.out.clear();
    t.key("RMouse", true);
    let v = t.m.moved(40.0, 0.0);
    assert_eq!(v.send, [(Code(2), true)]);
}

#[test]
fn hotstrings() {
    let mut t = Try::one(json!([
        { "hotstring": "btw", "id": "way", "does": { "types": "by the way" } },
        { "hotstring": "##", "id": "box", "then": "space", "does": "x" },
        { "hotstring": ";d", "id": "date", "then": "nothing", "does": "x" }
    ]));
    assert!(t.go("B T W Space").ends_with("W↓, W↑, way -3 ' '"), "{:?}", t.out);
    assert!(!t.go("S U B T W Space").contains("way"));
    assert!(t.go("B T Left W Space").ends_with("Space↓, Space↑"));
    assert!(t.go("B T X Backspace W ,").contains("way -3 ','"));
    // The last letter never arrives, so there is one less to erase.
    assert!(t.go("Space ; D").contains("date -1"));
}

#[test]
fn contexts_and_order() {
    let mut t = Try::new(vec![
        set("explorer", false, json!({ "when": ["explorer:over-item"], "keys": [{ "hotkey": "X", "id": "delete", "does": "x" }] })),
        set("web", false, json!({ "keys": [{ "hotkey": "Ctrl+K", "id": "web", "does": "x" }, { "hotkey": "Ctrl+K", "id": "web-blender", "when": [{ "app": "blender.exe" }], "does": "x" }] })),
        set("mine", true, json!({ "keys": [{ "hotkey": "Ctrl+K", "id": "mine", "does": "x" }], "changes": [{ "of": "explorer/delete", "hotkey": "Delete" }] })),
    ]);
    assert_eq!(t.go("X"), "X↓, X↑");
    // The user has changed its key.
    t.world.said.insert("explorer:over-item".into());
    assert_eq!(t.go("X Delete"), "X↓, X↑, delete");
    // The user's own goes before that of a program, and one that asks for more before both.
    assert_eq!(t.go("LCtrl↓ K LCtrl↑"), "LCtrl↓, mine, LCtrl↑");
    t.world.app = "blender.exe".into();
    assert_eq!(t.go("LCtrl↓ K LCtrl↑"), "LCtrl↓, web-blender, LCtrl↑");
}

#[test]
fn what_contexts_ask_for() {
    let mut w = World { app: "blender.exe".into(), window: "untitled - Blender 5.2".into(), ..Default::default() };
    w.tracks.insert("app.idle".into(), json!(420));
    w.variables.insert("mode".into(), json!("draw"));
    let now = Now::fixed("2026-11-18T23:10"); // a Wednesday
    let holds = |w: &World, c: serde_json::Value| w.holds(&serde_json::from_value(c).unwrap(), &now);
    for (c, is) in [
        (json!({ "app": ["excel.exe", "Blender"] }), true),
        (json!({ "window": "blender 5" }), true),
        (json!({ "window": "excel" }), false),
        (json!({ "variable": "mode", "is": "draw" }), true),
        (json!({ "variable": "mode" }), true),
        (json!({ "variable": "other" }), false),
        (json!({ "track": "app.idle", "is": ">300" }), true),
        (json!({ "track": "app.idle", "is": "3..5" }), false),
        (json!({ "hours": ["22:00", "06:00"] }), true),
        (json!({ "hours": ["06:00", "22:00"] }), false),
        (json!({ "days": ["wed", "sun"] }), true),
        (json!({ "days": ["mon"] }), false),
        (json!({ "not": { "text-field": true } }), true),
        (json!("app:blender.exe"), true),
        (json!("!explorer:over-item"), true),
    ] {
        assert_eq!(holds(&w, c.clone()), is, "{c}");
    }
    w.selected.insert("rating".into(), json!(4));
    assert!(holds(&w, json!({ "if": "rating > 3" })) && !holds(&w, json!({ "if": "rating > 4" })));
}

#[test]
fn clashes_and_risks() {
    let t = Table::new(
        vec![set("a", false, json!({ "keys": [
            { "hotkey": "Ctrl+B", "id": "one", "does": "x" }, { "hotkey": "Ctrl+B", "id": "two", "does": "x" }, { "hotkey": "Ctrl+B", "id": "up", "type": "release", "does": "x" },
            { "hotkey": "Ctrl+B", "id": "there", "when": [{ "app": "x.exe" }], "does": "x" }, { "hotkey": "G", "id": "letter", "does": "x" }, { "hotkey": "Bla", "id": "none", "does": "x" }] }))],
        &|_| None,
    );
    let name = |n: usize| t.all[n].id.clone();
    assert_eq!(t.clashes().into_iter().map(|(a, b)| (name(a), name(b))).collect::<Vec<_>>(), [("a/one".to_string(), "a/two".to_string())]);
    assert!(t.get("a/letter").unwrap().is_risky() && !t.get("a/one").unwrap().is_risky());
    assert_eq!(t.wrong.len(), 1);
}
