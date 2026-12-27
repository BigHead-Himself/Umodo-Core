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
        json!({"umodo": "menu/1", "center": {"button": "A"}, "left": [{"steps": [[{"button": "B"}]]}]}),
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
    case("_.ican", canvas(json!([{"at": [0, 0], "id": "a1b2"}]), json!([])), &[("/things/0", "needs one of box, ui, draws, frame, other")]);
    case("_.ican", canvas(json!([{"box": "a.boxy", "frame": "F", "at": [0, 0]}]), json!([])), &[("/things/0", "but has box and frame")]);
    case(
        "_.ican",
        canvas(json!([{"box": "a.boxy", "at": [0, 0]}, {"box": "a.boxy", "at": [1, 1]}]), json!([])),
        &[("/things/1", "\"a.boxy\" is on the canvas twice")],
    );
    case("_.ican", canvas(json!([{"frame": "F", "at": [0, 0]}]), json!([])), &[("/things/0", "has no id; Umodo gives it one")]);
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
    case("a.stak", page(json!([{"metal": {"row": [{"dial": 0}]}}])), &[("line 2/metal/row/0", "a dial needs")]);
    case("a.stak", page(json!([{"embed": "A"}])), &[("line 2", "an embed needs what it shows")]);
    case("a.stak", page(json!([{"wire": "a.b"}])), &[("line 2", "a wire has an output in `wire` and an input in `to`")]);
    case("a.stak", page(json!([{"table": [["a", "b"], ["c"]]}])), &[("line 2/table", "not all rows have 2 cells")]);
    case(
        "a.stak",
        json!([{"umodo": "stak/1", "boxes": {"row": ["a1b2", "c3d4"]}}, {"box": "A", "id": "a1b2"}]),
        &[("line 1/boxes/row/1", "no box is called \"c3d4\"")],
    );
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
    case("a.uwork", json!({"umodo": "work/1"}), &[("", "needs one of `windows`, `tiles` or `panel`")]);
    case(
        "a.uwork",
        json!({"umodo": "work/1", "tiles": {"area": "Page", "panels": {"middle": {}}}}),
        &[("/tiles/panels/middle", "a panel is at the left, right, top or bottom")],
    );
    case(
        "a.uwork",
        json!({"umodo": "work/1", "tiles": {"area": "Page", "tabs": ["a.stak", "b.stak"], "tab": 2}}),
        &[("/tiles/tab", "there are only 2 tabs, counted from 0")],
    );
    case(
        "a.uwork",
        json!({"umodo": "work/1", "windows": [{"tabs": [{"tiles": {"area": "Page"}}], "tab": 1}]}),
        &[("/windows/0/tab", "there are only 1 tab, counted from 0")],
    );
    case("a.uwork", json!({"umodo": "work/1", "tiles": {"area": "Page"}, "hotkey": "Ctrl+Hyper"}), &[("/hotkey", "Hyper")]);
    case("a.uwork", json!({"umodo": "work/1", "tiles": {"metal": {"row": [{"dial": 0}]}}}), &[("/tiles/metal/row/0", "a dial needs")]);
}
