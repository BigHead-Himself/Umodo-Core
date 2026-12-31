//! Doos that lie in a space themselves: they are nodes without being added, with what was set for them in a file beside them.
//! What comes out can be a picture, can fail, and can be stopped. One test, since a process has one core.

mod wires;

use wires::*;

#[test]
fn doos_that_lie_in_a_space() {
    let (w, space) = world("node-files");
    let doo = |name: &str, code: &str, side: Value| {
        std::fs::write(space.join(name), format!("import json, sys, time, struct, os\ngiven = json.load(sys.stdin)\n{code}\n")).unwrap();
        std::fs::write(space.join(format!("{name}.udoo")), side.to_string()).unwrap();
    };
    doo("square.py", "n = int(given['size'])\np = os.path.abspath('square.bmp')\nopen(p, 'wb').write(b'BM' + struct.pack('<IHHIIiiHHIIiiII', 54 + n * n * 4, 0, 0, 54, 40, n, n, 1, 32, 0, 0, 0, 0, 0, 0) + bytes([40, 160, 240, 255]) * (n * n))\nprint(json.dumps({'picture': p}))",
        json!({"umodo": "doo/1", "title": "Square", "inputs": [{"input": "size", "title": "Size", "type": "number", "needed": true, "min": 1, "max": 200}], "outputs": [{"output": "picture", "title": "Picture", "type": "file", "files": ["bmp"]}]}));
    doo("slow.py", "time.sleep(30)", json!({"umodo": "doo/1", "title": "Slow", "outputs": [{"output": "end", "title": "End"}]}));
    doo("wrong.py", "raise ValueError('the milk is sour')", json!({"umodo": "doo/1", "title": "Wrong", "inputs": [{"input": "text", "title": "Text"}]}));
    // A script that nobody has described is a file like any other.
    std::fs::write(space.join("plain.py"), "print('hello')\n").unwrap();
    std::fs::create_dir_all(space.join("_space/idex")).unwrap();
    std::fs::write(space.join("_space/idex/_.ican"), json!({"umodo": "ican/1", "things": [
        {"box": "square.py", "at": [-420, -300], "size": [300, 0], "placed": true}, {"box": "slow.py", "at": [-60, -300], "size": [300, 0], "placed": true},
        {"box": "wrong.py", "at": [-60, -100], "size": [300, 0], "placed": true}, {"box": "plain.py", "at": [-60, 100], "size": [300, 0], "placed": true}]}).to_string()).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    until(&mut q, "all of them", |q| q.says("Square") && q.says("Slow") && q.says("Wrong") && q.says("print('hello')"));
    look(&q, "files");
    let at = spot(&q, "Size");
    q.click_at(at.0 + 120.0, at.1);
    q.hot("Ctrl+A");
    q.write("60");
    q.hot("Escape");
    // What was set is in a file beside it, which the canvas shows as the same box.
    let at = spot(&q, "Square");
    q.click_at(at.0, at.1);
    q.hot("Ctrl+Enter");
    until(&mut q, "a picture came out", |q| q.says("square.bmp"));
    let f = space.join("square.py.boxy");
    until(&mut q, "what was set", |_| std::fs::read_to_string(&f).is_ok_and(|t| t.contains("\"size\"")));
    look(&q, "files-set");
    let ican = std::fs::read_to_string(space.join("_space/idex/_.ican")).unwrap();
    assert!(ican.contains("\"square.py\"") && !ican.contains("square.py.boxy"), "{ican}");
    // One that takes long can be stopped.
    let at = spot(&q, "Slow");
    q.click_at(at.0, at.1);
    q.hot("Ctrl+Enter");
    until(&mut q, "it runs", |q| q.says("Stop"));
    look(&q, "files-slow");
    let since = std::time::Instant::now();
    q.hot("Ctrl+Enter");
    until(&mut q, "it has ended", |q| !q.says("Stop"));
    assert!(since.elapsed().as_secs() < 8);
    // One that fails says why.
    let at = spot(&q, "Wrong");
    q.click_at(at.0, at.1);
    q.hot("Ctrl+Enter");
    until(&mut q, "why it failed", |q| q.stage.texts.iter().any(|t| t.0.contains("the milk is sour")));
    look(&q, "files-wrong");
}
