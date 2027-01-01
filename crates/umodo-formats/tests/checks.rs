//! What each type finds in its files beyond their shape: names that don't exist, things that don't go together. For every
//! one there is a file with that fault and no other, so that nothing is said without a reason either.

use serde_json::{Value, json};
use umodo_formats::registry;

/// `faults`: where each one is, and some words of what is said about it.
fn case(name: &str, file: Value, faults: &[(&str, &str)]) {
    let lines = name.ends_with(".stak") || name.ends_with(".boxy");
    let text = if lines { file.as_array().unwrap().iter().map(|l| format!("{l}\n")).collect() } else { format!("{file:#}\n") };
    let r = registry::check(&text, Some(name));
    let said: Vec<String> = r.problems.iter().map(|p| p.to_string()).collect();
    assert_eq!(r.problems.len(), faults.len(), "{name}: {said:#?}\n{text}");
    for ((at, words), p) in faults.iter().zip(&r.problems) {
        assert!(p.at.ends_with(at) && p.say.contains(words), "{name}: {p}\nand not {at}: {words}");
    }
}

fn menu(slots: Value) -> Value {
    json!({"umodo": "menu/1", "layout": {"column": slots}})
}

#[test]
fn menus() {
    case(
        "a.umenu",
        json!({"umodo": "menu/1", "center": {"button": "A"}, "left": [{"steps": [{"button": "B"}]}]}),
        &[("/left", "belongs to the type \"wings\", but this menu is \"standard\"")],
    );
    case("a.umenu", json!({"umodo": "menu/1"}), &[("the top", "the menu has no slots")].map(|x| ("", x.1)));
    case("a.umenu", menu(json!([{"auto": "recent"}])), &[("/layout/column/0/auto", "`autos` says nothing of \"recent\"")]);
    case(
        "a.umenu",
        json!({"umodo": "menu/1", "layout": {"column": [{"button": "A"}]}, "autos": [{"auto": "recent", "runs": "r.py"}]}),
        &[("/autos/0", "no slot is for it: {\"auto\": \"recent\"}")],
    );
    case(
        "a.umenu",
        json!({"umodo": "menu/1", "layout": {"column": [{"button": "A", "name": "a"}]}, "joined": [{"menu": "b.umenu", "slot": "b"}]}),
        &[("/joined/0/slot", "no slot has the `name` \"b\"")],
    );
    case(
        "a.umenu",
        json!({"umodo": "menu/1", "layout": {"column": [{"button": "A"}]}, "look": {"colors": {"acent": "#ff0000", "mine:own": "#ff0000"}}}),
        &[("/look/colors/acent", "did you mean \"accent\"?")],
    );
    case("a.umenu", json!({"umodo": "menu/1", "layout": {"button": "A"}, "width": 300}), &[]);
    case("a.umenu", json!({"umodo": "menu/1", "type": "wings", "center": {"button": "A"}, "width": 300}), &[("/width", "only counts for standard menus")]);
    case(
        "a.umenu",
        json!({"umodo": "menu/1", "layout": {"button": "A"}, "width": 300, "max-width": 400}),
        &[("/max-width", "doesn't count, because `width` says how wide it is")],
    );
}

/// An automenu grows in its own pane or band, so nothing else is in it.
#[test]
fn automenus_have_their_pane_to_themselves() {
    let auto = |k: &str, v: Value, more: Value| {
        let mut m = json!({"umodo": "menu/1", k: v, "autos": [{"auto": "recent", "runs": "r.py"}]});
        more.as_object().unwrap().iter().for_each(|(k, v)| m[k] = v.clone());
        m
    };
    let recent = json!({"auto": "recent", "max": 8});
    let own = json!({"stacked": [{"category": "Recent"}, recent.clone(), {"column": [{"button": "A"}, {"button": "B"}]}]});
    case("a.umenu", auto("layout", own, json!({})), &[]);
    case("a.umenu", auto("layout", json!({"column": [recent.clone()]}), json!({})), &[]);
    let say = "an automenu has its pane or its band to itself, but there are other slots beside \"recent\"";
    let row = json!({"stacked": [{"button": "A"}, {"row": [{"button": "B"}, recent.clone()]}]});
    case("a.umenu", auto("layout", row, json!({})), &[("/layout/stacked/1/row/1", say)]);
    let rings = |curves: Value| auto("rings", json!([{"curves": curves}]), json!({"type": "rings"}));
    case("a.umenu", rings(json!([recent.clone(), {"button": "A"}])), &[]);
    case("a.umenu", rings(json!([{"row": [recent.clone(), {"button": "A"}]}])), &[("/rings/0/curves/0/row/0", say)]);
    let steps = json!([{"steps": [{"button": "A"}, {"row": [{"button": "B"}, recent]}]}]);
    case("a.umenu", auto("left", steps, json!({"type": "wings"})), &[("/left/0/steps/1/row/1", say)]);
    let slot = json!([{"auto": "recent", "runs": "r.py", "slot": {"dial": 0}}]);
    case("a.umenu", auto("layout", json!({"auto": "recent"}), json!({"autos": slot})), &[("/autos/0/slot", "a dial needs")]);
}

/// Radial menus: a step, a ray, a head or a curve is one row, or a single slot.
#[test]
fn bands() {
    let (a, b) = (json!({"button": "A"}), json!({"button": "B"}));
    let wings = |steps: Value| json!({"umodo": "menu/1", "type": "wings", "left": [{"steps": steps}]});
    case("a.umenu", wings(json!([a, {"row": [a, b], "widths": [0.6, 0.4]}])), &[]);
    case("a.umenu", wings(json!([{"row": [a, b], "widths": [0.6]}])), &[("/left/0/steps/0/widths", "row has 2 slots, but 1 widths")]);
    case("a.umenu", wings(json!([{"row": [a, {"dial": 0}]}, {"dial": 0}])), &[("/left/0/steps/0/row/1", "a dial"), ("/left/0/steps/1", "a dial")]);
    let one = "a step, a ray, a head or a curve is a single `row` of slots";
    case("a.umenu", wings(json!([a, {"column": [a, b]}])), &[("/left/0/steps/1/column", one)]);
    case("a.umenu", wings(json!([{"row": [a, {"row": [a, b]}]}])), &[("/left/0/steps/0/row/1/row", one)]);
    let shine = json!({"umodo": "menu/1", "type": "shine", "pies": [{"rays": [{"dial": 0}], "heads": [{"row": [a, {"dial": 0}]}]}], "center": {"dial": 0}});
    case("a.umenu", shine, &[("/pies/0/rays/0", "a dial"), ("/pies/0/heads/0/row/1", "a dial"), ("/center", "a dial")]);
    let rings = json!({"umodo": "menu/1", "type": "rings", "rings": [{"curves": [a, {"row": [a, b], "arc": [0.25, 0.5], "height": 40, "sizes": "fit"}]}]});
    case("a.umenu", rings, &[]);
}

/// Only slots lie in a row or a column. Panes that somebody wrote into one are read as they were meant.
#[test]
fn panes_in_a_row_come_out_of_it() {
    use umodo_formats::doc::File;
    use umodo_formats::types::{info::Seek, menu::Menu, text::Line, work::Work};
    let (a, b, c) = (json!({"button": "A"}), json!({"button": "B"}), json!({"button": "C"}));
    let layout = |l: Value| json!({"umodo": "menu/1", "layout": l});
    let read = |l: Value| {
        let f = File::<Menu>::read(&layout(l).to_string()).unwrap();
        (serde_json::to_value(&f.data.layout).unwrap(), f.notes.iter().map(|p| p.to_string()).collect::<Vec<_>>())
    };
    let (l, said) = read(json!({"title": "T", "row": [a, {"column": [b, c]}, b, c], "widths": [0.4, 0.2, 0.1, 0.3], "sizes": "fit"}));
    assert_eq!(l, json!({"beside": [a, {"column": [b, c]}, {"row": [b, c], "widths": [0.25, 0.75], "sizes": "fit"}], "widths": [0.4, 0.2, 0.4], "title": "T"}));
    assert_eq!(said, ["odd at /layout: only slots lie in a row, so what lies in it is `beside` now"]);
    // Those further inside, too.
    let (l, said) = read(json!({"column": [{"row": [a, {"column": [b, c]}]}, a, {"button": "D", "menu": {"row": [a, {"row": [b]}]}}]}));
    assert_eq!(l, json!({"stacked": [{"beside": [a, {"column": [b, c]}]}, {"column": [a, {"button": "D", "menu": {"beside": [a, {"row": [b]}]}}]}]}));
    assert_eq!(said.len(), 3, "{said:?}");
    // It is one thing to say, not one for each key.
    case("a.umenu", layout(json!({"row": [a, {"column": [b, c]}]})), &[("/layout", "only slots lie in a row")]);
    case("a.umenu", layout(json!({"beside": [a, {"column": [b, c]}]})), &[]);
    // In an app's own data these words mean what the app wants.
    let own = json!({"umodo": "work/1", "areas": {"area": "Page", "state": {"row": [{"column": [1]}]}}});
    case("a.uwork", own.clone(), &[]);
    assert_eq!(File::<Work>::read(&own.to_string()).unwrap().data.areas, serde_json::from_value(own["areas"].clone()).unwrap());

    // Apps, areas and boxes only lie beside each other or on top of each other.
    let work =
        json!({"umodo": "work/1", "apps": {"row": [{"app": "Idex", "areas": {"column": [{"area": "Page"}, {}], "heights": [0.5, 0.5]}}, {"app": "Explorer"}]}});
    let f = File::<Work>::read(&work.to_string()).unwrap();
    assert_eq!(
        serde_json::to_value(&f.data.apps).unwrap(),
        json!({"beside": [{"app": "Idex", "areas": {"stacked": [{"area": "Page"}, {}], "heights": [0.5, 0.5]}}, {"app": "Explorer"}]})
    );
    case("a.uwork", work, &[("/apps", "only slots lie in a row"), ("/apps/beside/0/areas", "only slots lie in a column")]);
    // On a line of its own, and in a search.
    let page = json!([{"umodo": "stak/1"}, {"panes": {"row": ["a", {"column": ["b", "c"]}]}}, {"text": "A", "slot": "b"}]);
    case("a.stak", page, &[("line 2/panes", "only slots lie in a row")]);
    let line: Line = serde_json::from_value(json!({"panes": {"beside": ["a", {"column": ["b", {}]}]}})).unwrap();
    assert_eq!(serde_json::to_value(line).unwrap(), json!({"panes": {"beside": ["a", {"column": ["b", {}]}]}}));
    let seek = json!({"umodo": "seek/1", "view": {"custom": {"column": [{"row": [a, b]}, c]}}});
    let f = File::<Seek>::read(&seek.to_string()).unwrap();
    assert_eq!(serde_json::to_value(&f.data.view.unwrap().custom).unwrap(), json!({"stacked": [{"row": [a, b]}, c]}));
}

#[test]
fn default_metal() {
    for (slot, at, say) in [
        (json!({"dropdown": "a"}), "", "a dropdown needs `choices`"),
        (json!({"radio": "c", "choices": ["a", {"choice": "b", "title": "B"}]}), "/radio", "\"c\" isn't one of the choices"),
        (json!({"slider": 5, "min": 0, "max": 1}), "/slider", "5 lies outside of `min` and `max`"),
        (json!({"dial": 0.5, "max": 1}), "", "a dial needs `min` and `max`"),
        (json!({"name": "x", "tip": "What is it?"}), "", "no key says what this is"),
        (json!({"button": "A", "only-if": "rating >"}), "/only-if", "the formula can't be read"),
        (json!({"label": "A", "from": "=(1"}), "/from", "the formula can't be read"),
        (json!({"button": "A", "menu": {"row": [{"dial": 0.5, "min": 0}]}}), "/menu/row/0", "a dial needs"),
        (json!({"button": "A", "keys": [{"hotkey": "Ctrl+Hyper", "does": "a.py"}]}), "/keys/0/hotkey", "Hyper"),
        (json!({"button": "A", "does": {}}), "", ""),
    ] {
        if say.is_empty() {
            continue;
        }
        case("a.umenu", menu(json!([slot])), &[(&format!("/layout/column/0{at}"), say)]);
    }
    // Slots that lie beside each other, and their shares.
    let shares = |s: Value| json!({"umodo": "menu/1", "layout": {"row": [{"button": "A"}, {"button": "B"}], "widths": s}});
    case("a.umenu", shares(json!([0.5, 0.5])), &[]);
    case("a.umenu", shares(json!([0.5])), &[("/layout/widths", "row has 2 slots, but 1 widths")]);
    case("a.umenu", shares(json!([0.5, 0.9])), &[("/layout/widths", "the widths make 1.40 together instead of 1")]);
    let panes = |s: Value| json!({"umodo": "menu/1", "layout": {"stacked": [{"button": "A"}, {"beside": [{"button": "A"}, {"column": [{"button": "B"}]}], "widths": s}]}});
    case("a.umenu", panes(json!([0.7, 0.3])), &[]);
    case("a.umenu", panes(json!([1])), &[("/layout/stacked/1/widths", "beside has 2 panes, but 1 widths")]);
    // An empty slot, and one that is higher than what is in it.
    case("a.umenu", menu(json!([{"button": "A", "height": 80}, {}, {"height": 40}])), &[]);
    // Heights come from what is in them.
    case(
        "a.umenu",
        json!({"umodo": "menu/1", "layout": {"stacked": [{"button": "A"}, {"button": "B"}], "heights": [0.5, 0.5]}}),
        &[("/layout/heights", "doesn't know the key \"heights\" here")],
    );
}

#[test]
fn what_runs_and_when() {
    let does = |d: Value| json!({"umodo": "when/1", "on": {"every": "1h"}, "does": d});
    case("a.uwhen", does(json!({"with": {"a": 1}})), &[("/does", "nothing says what runs")]);
    case("a.uwhen", does(json!(["a.py", {"doo": "a.py", "menu": "b.umenu"}])), &[("/does/1", "only one thing can run, but there are doo and menu")]);
    case("a.uwhen", does(json!({"send": "Ctrl+Hyper"})), &[("/does/send", "Hyper")]);
    let on = |o: Value| json!({"umodo": "when/1", "on": o, "does": "a.py"});
    case("a.uwhen", on(json!({})), &[("/on", "needs exactly one of at, every, track, finds, event, program")]);
    case("a.uwhen", on(json!({"every": "1h", "finds": "a"})), &[("/on", "but has every and finds")]);
    case("a.uwhen", on(json!({"track": "app"})), &[("/on", "`track` and `is` belong together")]);
    case("a.uwhen", on(json!({"finds": "@file dm:yesterdai"})), &[("/on/finds", "yesterdai")]);
    let when = |w: Value| json!({"umodo": "when/1", "on": {"every": "1h"}, "does": "a.py", "when": [w]});
    case("a.uwhen", when(json!({"is": "x"})), &[("/when/0/is", "`is` compares a `track` or a `variable`")]);
    case("a.uwhen", when(json!({"if": "(1"})), &[("/when/0/if", "the formula can't be read")]);
    case("a.uwhen", when(json!({"not": {"hours": ["8:00", "24:61"]}})), &[("/when/0/not/hours/1", "\"24:61\" isn't a time of the day")]);
}

#[test]
fn hotkeys() {
    let keys = |k: Value| json!({"umodo": "keys/1", "keys": k});
    for (k, at, say) in [
        (json!({"hotkey": "A", "hotstring": "b", "does": "a.py"}), "", "is either a hotkey or a hotstring"),
        (json!({"does": "a.py"}), "", "needs `hotkey` (keys that are pressed) or `hotstring`"),
        (json!({"hotkey": "Ctrl+", "does": "a.py"}), "/hotkey", ""),
        (json!({"hotstring": "", "does": "a.py"}), "/hotstring", "no letters are named"),
        (json!({"hotkey": "A"}), "", "does nothing: `does` is missing"),
        (json!({"hotkey": "A", "type": "twice", "does": "a.py"}), "", "the type \"twice\" needs `does-twice`"),
        (json!({"hotkey": "A", "does": "a.py", "does-twice": "b.py"}), "", "`does-twice` only counts for the type \"twice\""),
        (json!({"hotkey": "A", "does": "a.py", "within": "1s"}), "/within", "only counts for the type twice or quick"),
        (json!({"hotkey": "A", "does": "a.py", "still": 5}), "/still", "only counts for the type quick"),
        (json!({"hotkey": "A", "does": "a.py", "every": "1s"}), "/every", "only counts for the type loop"),
        (json!({"hotkey": "A", "does": "a.py", "times": 3}), "/times", "only counts for the type loop"),
        (json!({"hotkey": "A", "does": "a.py", "does-after": "b.py"}), "/does-after", "only counts for the type drag"),
    ] {
        case("a.ukeys", keys(json!([k])), &[(&format!("/keys/0{at}"), say)]);
    }
    let two = |b: Value| keys(json!([{"hotkey": "Ctrl+Shift+A", "does": "a.py", "when": [{"area": "Page"}]}, b]));
    case(
        "a.ukeys",
        two(json!({"hotkey": "Shift+Ctrl+A", "does": "b.py", "when": [{"area": "Page"}]})),
        &[("/keys/1", "the same keys in the same contexts as /keys/0")],
    );
    case("a.ukeys", two(json!({"hotkey": "Ctrl+Shift+A", "does": "b.py", "when": [{"area": "Canvas"}]})), &[]);
    case("a.ukeys", two(json!({"hotkey": "Ctrl+Shift+A", "off": true, "when": [{"area": "Page"}]})), &[]);
}

#[test]
fn doos() {
    let doo = |more: Value| {
        let mut d = json!({"umodo": "doo/1", "inputs": [{"input": "width", "type": "number"}, {"input": "file", "type": "file"}], "outputs": [{"output": "made", "type": "file"}]});
        more.as_object().unwrap().iter().for_each(|(k, v)| d[k] = v.clone());
        d
    };
    case("a.py.udoo", doo(json!({})), &[]);
    case("a.py.udoo", doo(json!({"inputs": [{"input": "a"}, {"input": "a"}]})), &[("/inputs/1", "there is another input called \"a\"")]);
    case("a.py.udoo", doo(json!({"outputs": [{"output": "a"}, {"output": "b"}, {"output": "a"}]})), &[("/outputs/2", "another output called \"a\"")]);
    case(
        "a.py.udoo",
        doo(json!({"metal": {"column": [{"holds": "widht"}]}})),
        &[("/metal/column/0/holds", "no input or output is called \"widht\"; did you mean \"width\"?")],
    );
    case(
        "a.py.udoo",
        doo(json!({"runs": {"command": ["python", "{doo}", "{folder}", "{width}", "{height}"]}})),
        &[("/runs/command/4", "no input is called \"height\"")],
    );
    case("a.py.udoo", doo(json!({"examples": [{"with": {"width": 1, "height": 2}}]})), &[("/examples/0/with/height", "no input is called \"height\"")]);
    case("a.py.udoo", doo(json!({"when": [{"hours": ["8", "9:00"]}]})), &[("/when/0/hours/0", "isn't a time of the day")]);

    let group = |nodes: Value, wires: Value| json!({"umodo": "doos/1", "nodes": nodes, "wires": wires});
    let two = json!([{"node": "a", "does": "a.py"}, {"node": "b", "does": "b.py"}]);
    case("a.udoos", group(two.clone(), json!([{"from": "in.x", "to": "a.x"}, {"from": "a.y", "to": "b.x"}, {"from": "b.y", "to": "out.y"}])), &[]);
    case("a.udoos", group(json!([{"node": "a"}, {"node": "a"}]), json!([])), &[("/nodes/1", "another node called \"a\"")]);
    case(
        "a.udoos",
        group(json!([{"node": "in"}, {"node": "a.b"}]), json!([])),
        &[("/nodes/0/node", "are the group itself"), ("/nodes/1/node", "can't have a dot")],
    );
    case("a.udoos", group(json!([{"node": "a", "does": {"doo": "a.py", "send": "A"}}]), json!([])), &[("/nodes/0/does", "only one thing can run")]);
    case("a.udoos", group(two.clone(), json!([{"from": "a.y", "to": "c.x"}])), &[("/wires/0/to", "no node is called \"c\"")]);
    case("a.udoos", group(two, json!([{"from": "a.y", "to": "b.x"}, {"from": "b.y", "to": "a.x"}])), &[("/wires", "the wires go in a circle: ")]);
}

#[test]
fn drawings_and_canvases() {
    let draw = |o: Value| json!({"umodo": "draw/1", "space": {"on": "canvas"}, "objects": o});
    let line = |id: &str| json!({"object": "line", "id": id, "points": [[0, 0], [1, 1]]});
    case("a.draw", draw(json!([line("a1b2"), line("a1b2")])), &[("/objects/1/id", "another object is called \"a1b2\" too")]);
    case("a.draw", draw(json!([{"object": "line", "id": "a1b2", "points": []}])), &[("/objects/0/points", "an object needs a point")]);
    case(
        "a.draw",
        draw(json!([{"object": "line", "id": "a1b2", "closed": true, "points": [[0, 0], [1, 1]]}])),
        &[("/objects/0/closed", "it takes three points to close an object")],
    );
    let inside = |a: &str, b: &str| {
        draw(json!([{"object": "line", "id": "a1b2", "in": a, "points": [[0, 0]]}, {"object": "line", "id": "c3d4", "in": b, "points": [[0, 0]]}]))
    };
    case("a.draw", inside("c3d4", "zzzz"), &[("/objects/1/in", "no object is called \"zzzz\"")]);
    case("a.draw", inside("c3d4", "a1b2"), &[("/objects/0/in", "it is inside of itself"), ("/objects/1/in", "it is inside of itself")]);

    let canvas = |things: Value, wires: Value| json!({"umodo": "ican/1", "things": things, "wires": wires});
    case("_.ican", canvas(json!([{"at": [0, 0], "id": "a1b2"}]), json!([])), &[("/things/0", "needs one of box, ui, draws, frame, screen, other")]);
    case("_.ican", canvas(json!([{"box": "a.boxy", "frame": "F", "at": [0, 0]}]), json!([])), &[("/things/0", "but has box and frame")]);
    case(
        "_.ican",
        canvas(json!([{"box": "a.boxy", "at": [0, 0]}, {"box": "a.boxy", "at": [1, 1]}]), json!([])),
        &[("/things/1", "\"a.boxy\" is on the canvas twice")],
    );
    case("_.ican", canvas(json!([{"frame": "F", "at": [0, 0]}]), json!([])), &[("/things/0", "has no id; Umodo gives it one")]);
    case("_.ican", canvas(json!([{"screen": "a.draw", "id": "a1b2", "at": [0, 0], "size": [1920, 1080]}]), json!([])), &[]);
    case("_.ican", canvas(json!([{"screen": "a.draw", "box": "a.draw", "at": [0, 0]}]), json!([])), &[("/things/0", "but has box and screen")]);
    case(
        "_.ican",
        canvas(json!([{"box": "a.boxy", "at": [0, 0]}]), json!([{"from": "a.boxy", "to": "b.boxy"}, {"from": "a.boxy.out", "to": "a.boxy"}])),
        &[("/wires/0/to", "\"b.boxy\" isn't on the canvas")],
    );
}

#[test]
fn pages() {
    let page = |l: Value| {
        let mut p = vec![json!({"umodo": "stak/1"})];
        p.extend(l.as_array().unwrap().iter().cloned());
        Value::Array(p)
    };
    case("a.stak", page(json!([{"text": "a", "bullet": "b"}])), &[("line 2", "one line is one block, but this one is ")]);
    case(
        "a.stak",
        page(json!([{"box": "A", "id": "a1b2"}, {"box": "B", "id": "c3d4", "level": 3}])),
        &[("line 3/level", "goes from level 1 to 3; the box is shown at level 2")],
    );
    case("a.stak", page(json!([{"box": "A"}])), &[("line 2", "the box has no id")]);
    case("a.stak", page(json!([{"box": "A", "id": "a1b2"}, {"box": "B", "id": "a1b2"}])), &[("line 3/id", "another box is called \"a1b2\" too")]);
    case("a.stak", page(json!([{"box": "A", "id": "a.b"}])), &[("line 2/id", "an id has only letters and digits")]);
    case("a.stak", page(json!([{"text": "A", "id": "a1b2"}])), &[("line 2/id", "only boxes, embeds and controls have ids")]);
    case("a.stak", page(json!([{"panes": {"row": ["a", "a"]}}])), &[("line 2/panes/row/1", "the slot \"a\" is there twice")]);
    case("a.stak", page(json!([{"panes": {"row": ["a", "b"], "widths": [0.1, 0.1]}}])), &[("line 2/panes/widths", "make 0.20 together")]);
    case("a.stak", page(json!([{"panes": {"row": ["a", "b"]}}, {"text": "A", "slot": "c"}])), &[("line 3/slot", "names the slot \"c\"")]);
    // A new box has slots of its own.
    case(
        "a.stak",
        page(json!([{"panes": {"row": ["a", "b"]}}, {"box": "B", "id": "a1b2"}, {"text": "A", "slot": "a"}])),
        &[("line 4/slot", "names the slot \"a\"")],
    );
    // A slot holds text, which can have several lines, or a single embed or control.
    let slots = |l: Value| {
        let mut p = vec![json!({"panes": {"beside": ["a", {"column": ["b", "c"]}]}})];
        p.extend(l.as_array().unwrap().iter().cloned());
        page(json!(p))
    };
    let (embed, dial) = (json!({"embed": "A", "file": "a.png", "id": "e1", "slot": "b"}), json!({"metal": {"button": "A"}, "slot": "c"}));
    case("a.stak", slots(json!([{"text": "A", "slot": "a"}, {"bullet": "B", "slot": "a"}, {"title": "C", "slot": "a"}, embed, dial])), &[]);
    let taken = "is taken: it holds text, or a single embed or control";
    case("a.stak", slots(json!([embed, {"text": "A", "slot": "b"}])), &[("line 4/slot", taken)]);
    case("a.stak", slots(json!([dial, dial])), &[("line 4/slot", taken)]);
    case("a.stak", slots(json!([{"metal": {"row": [{"button": "A"}, {"button": "B"}]}, "slot": "a"}])), &[("line 3/metal", "a slot holds a single control")]);
    case("a.stak", page(json!([{"metal": {"row": [{"dial": 0}]}}])), &[("line 2/metal/row/0", "a dial needs")]);
    case("a.stak", page(json!([{"embed": "A"}])), &[("line 2", "an embed needs what it shows")]);
    case("a.stak", page(json!([{"wire": "a.b"}])), &[("line 2", "a wire has an output in `wire` and an input in `to`")]);
    case("a.stak", page(json!([{"table": [["a", "b"], ["c"]]}])), &[("line 2/table", "not all rows have 2 cells")]);
    let boxes = |b: Value| json!([{"umodo": "stak/1", "boxes": b}, {"box": "A", "id": "a1b2"}, {"box": "B", "id": "c3d4"}, {"box": "C", "id": "e5f6"}]);
    case("a.stak", boxes(json!({"beside": ["a1b2", {"stacked": ["c3d4", "e5f6"]}], "widths": [0.6, 0.4]})), &[]);
    case("a.stak", boxes(json!({"beside": ["a1b2", "c3d4"]})), &[]);
    case("a.stak", boxes(json!({"beside": ["a1b2", "g7h8"]})), &[("line 1/boxes/beside/1", "no box is called \"g7h8\"")]);
    case("a.stak", boxes(json!({"beside": ["a1b2", "a1b2"]})), &[("line 1/boxes/beside/1", "the box \"a1b2\" is there twice")]);
    case("a.stak", boxes(json!({"beside": ["a1b2", "c3d4"], "widths": [0.6]})), &[("line 1/boxes/widths", "beside has 2 panes, but 1 widths")]);
    case("a.stak", boxes(json!({"beside": ["c3d4", "a1b2"]})), &[("line 1/boxes/beside/1", "\"a1b2\" comes after \"c3d4\" here, but before it in the file")]);
    case("a.stak", boxes(json!({"row": ["a1b2", "c3d4"]})), &[("line 1/boxes", "only slots lie in a row, so what lies in it is `beside` now")]);
    case("a.boxy", json!([{"umodo": "boxy/1"}, {"box": "A", "id": "a1b2"}]), &[("line 2", "a boxy is a single box")]);
}

#[test]
fn searches_and_infos() {
    let seek = |k: &str, v: Value| json!({"umodo": "seek/1", k: v});
    case("a.seek", seek("search", json!({"find": "dm:yesterdai"})), &[("/search/find", "yesterdai")]);
    case("a.seek", seek("search", json!({"filters": [{"filter": "A", "find": "regex:("}]})), &[("/search/filters/0/find", "")]);
    case("a.seek", seek("show", json!(["rating", "=1 +"])), &[("/show/1", "")]);
    case("a.seek", seek("view", json!({"sort": ["rating desc", "=("]})), &[("/view/sort/1", "")]);
    case("a.seek", seek("view", json!({"group": ["=("]})), &[("/view/group/0", "")]);
    case("a.seek", seek("view", json!({"split": "=("})), &[("/view/split", "")]);
    case("a.seek", seek("view", json!({"into": "tabs"})), &[("/view/into", "needs `split`")]);
    case("a.seek", seek("view", json!({"custom": {"row": [{"dial": 0}]}})), &[("/view/custom/row/0", "a dial needs")]);
    case("a.seek", seek("hotkey", json!("Ctrl+Hyper")), &[("/hotkey", "Hyper")]);

    let each = |e: Value| json!({"umodo": "jinfo/1", "each": [e]});
    case(
        "_.jinfo",
        each(json!({"files": "{artist}/{title}.flac", "title": "{titel}"})),
        &[("/each/0", "{titel} isn't named in `files`; there are {artist}, {title}, ")],
    );
    case("_.jinfo", each(json!({"files": "{artist/{title}.flac"})), &[("/each/0/files", "")]);
    case("_.jinfo", each(json!({"files": "*.flac", "except": ["a.flac", "{b"]})), &[("/each/0/except/1", "")]);
    let info = |k: Value| json!({"umodo": "jinfo/1", "infos": {"rating": [4, 7]}, "keys": [k]});
    case("a.txt.jinfo", info(json!({"key": "rating", "type": "number", "many": true})), &[]);
    case(
        "a.txt.jinfo",
        info(json!({"key": "rating", "type": "number"})),
        &[("/infos/rating", "has 2 values, but `keys` doesn't say that rating can have `many`")],
    );
    case("a.txt.jinfo", info(json!({"key": "rating", "type": "number", "many": true, "max": 5})), &[("/infos/rating", "7 lies outside of what `keys` allows")]);
}

#[test]
fn edits_and_kiips() {
    let edit = |tracks: Value| json!({"umodo": "cura/1", "tracks": tracks});
    let track = |clips: Value| edit(json!([{"track": "picture", "clips": clips}]));
    case("a.cura", json!({"umodo": "cura/1", "fps": "fast", "tracks": []}), &[("/fps", "isn't a number of frames")]);
    case("a.cura", track(json!([{"length": 5}])), &[("/clips/0", "needs one of media, text, draw, edit, gap, transition")]);
    case("a.cura", track(json!([{"media": "a.mp4", "text": "a", "length": 5}])), &[("/clips/0", "but has media and text")]);
    case("a.cura", track(json!([{"media": "a.mp4"}, {"media": "b.mp4", "length": 5}])), &[("/clips/0", "`length` is missing: only the last clip of a track")]);
    case(
        "a.cura",
        track(json!([{"media": "a.mp4", "length": 5}, {"media": "b.mp4"}])),
        &[("/clips/1", "`length` is missing: no other track goes on for longer")],
    );
    case(
        "a.cura",
        track(json!([{"media": "a.mp4", "length": 5}, {"transition": "fade"}, {"media": "b.mp4", "length": 5}])),
        &[("/clips/1", "`length` is missing: how long it takes")],
    );
    case(
        "a.cura",
        track(json!([{"transition": "fade", "length": 1}, {"media": "b.mp4", "length": 5}])),
        &[("/clips/0", "a transition stands between two clips")],
    );
    case(
        "a.cura",
        track(json!([{"media": "a.mp4", "length": 5}, {"text": "a", "start": 3, "length": 1}])),
        &[("/clips/1", "begins at 3 s, before the clip before it ends at 5 s")],
    );
    // Music for as long as the film goes on, and a picture, which has no length.
    let film = json!({"track": "picture", "clips": [{"media": "a.mp4", "length": 5}, {"gap": 1}, {"media": "b.mp4", "length": 10}]});
    case("a.cura", edit(json!([film, {"track": "sound", "clips": [{"gap": 2}, {"media": "music.mp3", "gain": -10}]}])), &[]);
    case("a.cura", json!({"umodo": "cura/1", "length": 0, "tracks": [{"track": "picture", "clips": [{"media": "a.png"}]}]}), &[]);

    let kiip = |play: Value| json!({"umodo": "kiip/1", "media": {"a": {"title": "A", "length": 100, "web": ["https://example.org/a"]}}, "play": [play]});
    case("a.kiip", kiip(json!({"of": "b"})), &[("/play/0/of", "`media` has nothing called \"b\"")]);
    case("a.kiip", kiip(json!({"of": "a", "from": 20, "to": 10})), &[("/play/0", "ends at 10 s, before it begins at 20 s")]);
    case("a.kiip", kiip(json!({"of": "a", "from": 20, "to": 200})), &[("/play/0", "but the medium is only 100 s long")]);
    case("a.kiip", json!({"umodo": "kiip/1", "media": {"a": {"title": "A"}}, "play": []}), &[("/media/a", "nothing says how to find it")]);
}

/// Files from an AI that has put something around them, and one whose first line isn't the first.
#[test]
fn lines_with_something_around_them() {
    let read = |text: &str| {
        let r = registry::check(text, Some("a.stak"));
        (r.good(), r.problems.iter().map(|p| p.to_string()).collect::<Vec<_>>(), registry::tidy(text, Some("a.stak")).unwrap())
    };
    let (head, line) = (r#"{"umodo":"stak/1","title":"A"}"#, r#"{"text":"b"}"#);
    let (good, said, tidy) = read(&format!("```jsonl\n{head}\n\n{line}\n```\n"));
    assert!(good && said.len() == 1 && said[0].contains("line 1: took off the Markdown fence"), "{said:?}");
    assert_eq!(tidy, format!("{head}\n{line}\n"));
    let (good, said, tidy) = read(&format!("{line}\n{head}\n"));
    assert!(good && said.len() == 1 && said[0].contains("line 2: says what the file is, so it is the first line"), "{said:?}");
    assert_eq!(tidy, format!("{head}\n{line}\n"));
    // Nothing is thrown away.
    let (good, said, tidy) = read(&format!("<file>\n{head}\n{line}\n</file>\n"));
    assert!(!good && said.len() == 3 && said[1].contains("line 1: can't be read") && said[2].contains("line 4: can't be read"), "{said:?}");
    assert_eq!(tidy, format!("{head}\n<file>\n{line}\n</file>\n"));
    // Lines are counted as they are in the file.
    let (_, said, _) = read(&format!("{head}\n\n\n{{\"box\":\"A\"}}\n"));
    assert!(said.len() == 1 && said[0].contains("line 4: the box has no id"), "{said:?}");
}

/// The clips of a track one after the other, and a last one that goes on for as long as the others.
#[test]
fn times_of_an_edit() {
    let e: umodo_formats::types::media::Edit = serde_json::from_value(json!({
        "umodo": "cura/1",
        "tracks": [
            {"track": "picture", "clips": [{"media": "a.mp4", "length": 5}, {"transition": "fade", "length": 1}, {"media": "b.mp4", "length": 10.5}]},
            {"track": "sound", "clips": [{"gap": 2}, {"media": "music.mp3"}]},
            {"track": "text", "clips": [{"text": "a", "start": 3, "length": 1}, {"text": "b", "length": 1}]}
        ]
    }))
    .unwrap();
    let times: Vec<_> = e.tracks.good().map(|t| e.times(t)).collect();
    assert_eq!(e.lasts(), 15.5);
    assert_eq!(times[0], [Some((0.0, 5.0)), None, Some((5.0, 15.5))]);
    assert_eq!(times[1], [Some((0.0, 2.0)), Some((2.0, 15.5))]);
    assert_eq!(times[2], [Some((3.0, 4.0)), Some((4.0, 5.0))]);
}

#[test]
fn workspaces() {
    let of = |k: &str, v: Value| json!({"umodo": "work/1", k: v});
    case("a.uwork", json!({"umodo": "work/1"}), &[("", "needs one of `windows`, `apps`, `areas` or `panel`")]);
    case("a.uwork", json!({"umodo": "work/1", "apps": {}, "areas": {}}), &[("", "needs one of `windows`, `apps`, `areas` or `panel`")]);
    // A window with two apps, one of which has two areas and a panel.
    let links = json!({"tabs": [{"section": "Links"}, {"section": "Infos", "app": "Explorer"}], "tab": 1, "size": 200});
    let idex = json!({
        "app": "Idex",
        "areas": {"stacked": [{"area": "Page", "opens": "a.stak"}, {"area": "Contents", "app": "Explorer"}], "heights": [0.6, 0.4]},
        "panels": {"right": [{"size": 300, "sections": [{"section": "Space Overview"}, links], "inactive": ["Comments"]}, {"hover": true, "closed": true}]}
    });
    case("a.uwork", of("apps", json!({"beside": [idex, {}], "widths": [0.7, 0.3]})), &[]);
    case("a.uwork", of("windows", json!([{"apps": idex, "size": [0.5, 1]}, {"app": "zotero.exe", "opens": "a.pdf"}])), &[]);
    case(
        "a.uwork",
        of("areas", json!({"area": "Page", "panels": {"middle": []}})),
        &[("/areas/panels/middle", "a panel is at the left, right, top or bottom")],
    );
    case(
        "a.uwork",
        of("apps", json!({"app": "Idex", "panels": {"left": [{"sections": [{"closed": true}, {"tabs": [{"section": "A"}], "tab": 1}]}]}})),
        &[("/panels/left/0/sections/0", "a section has a name, `section`, or `tabs`"), ("/panels/left/0/sections/1/tab", "there are only 1 tab")],
    );
    case(
        "a.uwork",
        of("areas", json!({"area": "Page", "tabs": [{"opens": "a.stak"}, {"opens": "b.stak"}], "tab": 2})),
        &[("/areas/tab", "there are only 2 tabs, counted from 0")],
    );
    case("a.uwork", of("windows", json!([{"tabs": [{"apps": idex}], "tab": 1}])), &[("/windows/0/tab", "there are only 1 tab, counted from 0")]);
    case(
        "a.uwork",
        of("apps", json!({"app": "Idex", "tabs": [{"app": "Explorer"}]})),
        &[("/apps", "an app is one of the `tabs` here, so what is said beside them belongs into one")],
    );
    case("a.uwork", of("areas", json!({"beside": [{"area": "Page"}, {}], "widths": [0.7]})), &[("/areas/widths", "beside has 2 panes, but 1 widths")]);
    case("a.uwork", json!({"umodo": "work/1", "areas": {"area": "Page"}, "hotkey": "Ctrl+Hyper"}), &[("/hotkey", "Hyper")]);
    case("a.uwork", of("areas", json!({"metal": {"row": [{"dial": 0}]}})), &[("/areas/metal/row/0", "a dial needs")]);
    case(
        "a.uwork",
        of("panel", json!({"divisions": [{"sections": [{"tab": 3, "section": "A"}]}], "app": "Idex", "side": "right"})),
        &[("/panel/divisions/0/sections/0/tab", "there are only 0 tabs")],
    );
    // An area can't be where an app is, but what is meant can be told.
    case("a.uwork", of("apps", json!({"area": "Page"})), &[("/apps/area", "doesn't know the key \"area\" here")]);
}

/// Parts of apps in boxes, on canvases and in searches: an inner area, or a whole app with its panels.
#[test]
fn parts_of_apps() {
    use umodo_formats::types::work::Ui;
    let read = |v: Value| serde_json::from_value::<Ui>(v).unwrap();
    assert!(matches!(read(json!({"area": "Contents", "app": "Explorer", "part": "left"})), Ui::Area(a) if a.part.as_deref() == Some("left")));
    assert!(matches!(read(json!({"app": "Explorer", "areas": {"area": "Contents"}})), Ui::App(a) if a.areas.is_some()));
    assert!(matches!(read(json!({"metal": {"button": "A"}})), Ui::Area(a) if a.metal.is_some()));
    let embed = |ui: Value| json!([{"umodo": "stak/1"}, {"embed": "A", "id": "a1b2", "ui": ui}]);
    case("a.stak", embed(json!({"area": "Contents", "app": "Explorer", "opens": "a", "height": 300})), &[]);
    case("a.stak", embed(json!({"app": "Explorer", "areas": {"area": "Contents"}, "panels": {"left": [{"size": 200}]}, "part": "left"})), &[]);
    case("a.stak", embed(json!({"app": "Explorer", "panels": {"under": []}})), &[("line 2/ui/panels/under", "a panel is at the left")]);
    let one = "this is one part of an app; several lie in the panes of a box";
    case("a.stak", embed(json!({"row": [{"area": "Contents"}, {"area": "Page"}]})), &[("line 2/ui/row", one)]);
    let canvas = |ui: Value| json!({"umodo": "ican/1", "things": [{"ui": ui, "at": [0, 0], "id": "a1b2"}]});
    case("_.ican", canvas(json!({"row": [{"area": "Contents", "app": "Explorer"}, {"app": "Mindoo"}]})), &[]);
    case("_.ican", canvas(json!({"row": [{"area": "Contents"}, {}], "widths": [1]})), &[("/things/0/ui/widths", "row has 2 slots, but 1 widths")]);
    case("a.seek", json!({"umodo": "seek/1", "ui": {"area": "Contents", "tab": 1}}), &[("/ui/tab", "there are only 0 tabs")]);
}

/// Spaces were called ideks before, in their files too.
#[test]
fn files_with_an_older_name() {
    use umodo_formats::doc::File;
    use umodo_formats::types::{draw::Drawing, own::Space, work::Work};
    let text = r#"{"umodo": "idek/1", "id": "0193f2a0", "made": "2026-12-24T10:00:00-03:00", "mine:x": 1}"#;
    let mut f = File::<Space>::read(text).unwrap();
    assert!(f.notes.is_empty() && f.data.id == "0193f2a0", "{:?}", f.notes);
    f.data.copy_of = Some("0193".into());
    let now: Value = serde_json::from_str(&f.text()).unwrap();
    assert_eq!((&now["umodo"], &now["mine:x"], &now["copy-of"]), (&json!("space/1"), &json!(1), &json!("0193")));
    let r = registry::check(text, Some("id.json"));
    assert!(r.good() && r.problems.is_empty() && r.kind.is_some_and(|k| k.name == "space"), "{:?}", r.problems);
    assert_eq!(registry::by_name("idek").map(|t| t.name), Some("space"));
    // Other names are other types still.
    assert!(File::<Space>::read(r#"{"umodo": "menu/1"}"#).is_err());
    // The space that a path starts from, in links.
    let old = r##"{"umodo": "draw/1", "space": {"on": "canvas"}, "objects": [{"object": "picture", "id": "a1b2", "points": [[0, 0], [9, 9]], "media": {"file": {"file": "a.png", "idek": "0193f2a0", "hash": "blake3:1"}}}]}"##;
    let mut f = File::<Drawing>::read(old).unwrap();
    let r = registry::check(old, Some("a.draw"));
    assert!(f.notes.is_empty() && r.problems.is_empty(), "{:?} {:?}", f.notes, r.problems);
    f.data.head.title = Some("A".into());
    let now: Value = serde_json::from_str(&f.text()).unwrap();
    assert_eq!(now["objects"][0]["media"]["file"], json!({"file": "a.png", "space-id": "0193f2a0", "hash": "blake3:1"}));
    // Anything else of that name isn't ours.
    let own = json!({"umodo": "work/1", "areas": {"area": "Page", "state": {"idek": "x"}}});
    assert_eq!(File::<Work>::read(&own.to_string()).unwrap().json(), own);
}
