//! What keys do, without pressing any: `keys <main folder> "app=notepad.exe in=blender:over/dopesheet Ctrl+Enter CapsLock+H"…`
//! Each text is a moment of its own: the program in front, contexts, what the window says (`window=…`), and then hotkeys, one
//! after the other. Without texts, it lists all hotkeys that hold everywhere, those that clash, and those that are wrong.

use bindcore::{Code, Input, Matcher, World};
use std::path::Path;
use umodo_core::{Core, Home};
use umodo_formats::keys::Keys;

fn main() {
    let mut a = std::env::args().skip(1);
    let home = Home::open(Path::new(&a.next().expect("a main folder"))).unwrap();
    let core = Core::open(home, umodo_core::os::sys(), vec![]).share();
    let t = core.keys.global();
    let texts: Vec<String> = a.collect();
    for (id, why) in &t.wrong {
        println!("wrong: {id}: {why}");
    }
    if texts.is_empty() {
        for b in &t.all {
            println!("{}{:28} {:22} {:8} {}", if b.off { "off " } else { "    " }, b.id, b.hotkey.hotkey.as_deref().or(b.hotkey.hotstring.as_deref()).unwrap_or_default(), format!("{:?}", b.kind), serde_json::to_string(&b.when).unwrap());
        }
        for (x, y) in t.clashes() {
            println!("clash: {} and {}", t.all[x].id, t.all[y].id);
        }
    }
    let now = core.now();
    for text in texts {
        let mut w = World::default();
        let (mut m, mut time) = (Matcher::new(t.clone()), 0.0);
        println!("{text}");
        for word in text.split_whitespace() {
            match word.split_once('=') {
                Some(("app", v)) => w.app = v.into(),
                Some(("window", v)) => w.window = v.replace('_', " "),
                Some(("in", v)) => w.said.extend(v.split(',').map(str::to_string)),
                _ => {
                    let keys = Keys::read(word).unwrap_or_else(|e| panic!("{word}: {e}"));
                    let l: Vec<Code> = keys.held.iter().chain([&keys.key]).map(|k| Code::of(k, &|c| core.sys.layout(c)).unwrap_or_else(|| panic!("{word}: no such key"))).collect();
                    let mut says = vec![];
                    for (code, down) in l.iter().map(|c| (*c, true)).chain(l.iter().rev().map(|c| (*c, false))) {
                        time += 40.0;
                        let v = m.feed(Input { code: Some(code), down, time, ..Default::default() }, |b| b.when.iter().all(|c| w.holds(c, &now)));
                        let way = if down { "down" } else { "up" };
                        says.extend(v.send.iter().map(|(c, d)| format!("sends {} {}", c.name(), if *d { "down" } else { "up" })));
                        says.push(format!("{} {way}{}", code.name(), if v.pass { "" } else { " taken" }));
                        says.extend(v.fires.iter().map(|f| format!("=> {} {:?}", t.all[f.n].id, f.phase)));
                    }
                    time += 1000.0;
                    says.extend(m.tick(time).fires.iter().map(|f| format!("=> {} {:?}", t.all[f.n].id, f.phase)));
                    println!("  {word:18} {}", says.join(", "));
                }
            }
        }
    }
}
