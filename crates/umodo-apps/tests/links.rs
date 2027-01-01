//! Links between areas: offered as an area is added where areas of all apps lie side by side, made and taken away by hand,
//! and kept with an arrangement. One test, since a process has one core.

use egui::{Modifiers, PointerButton, Rect};
use serde_json::{Value, json};
use std::path::Path;
use umodo_host::{Args, How};
use umodo_shell::layout::InnerGeo;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &mut Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.drawn();
        q.save(&format!("{p}/links-{name}.png"));
    }
}

/// The areas of a kind, from the left.
fn all(q: &Quiet, kind: &str) -> Vec<InnerGeo> {
    let mut l: Vec<InnerGeo> = q.shell.live[&q.win].geo.inner.iter().filter(|i| i.kind == kind).cloned().collect();
    l.sort_by(|a, b| (a.rect.min.x, a.rect.min.y).partial_cmp(&(b.rect.min.x, b.rect.min.y)).unwrap());
    l
}

fn one(q: &Quiet, kind: &str) -> InnerGeo {
    all(q, kind).into_iter().next().unwrap_or_else(|| panic!("there is no {kind:?}"))
}

/// Where an area says something.
fn within(q: &Quiet, r: Rect, s: &str) -> Option<Rect> {
    q.stage.texts.iter().find(|t| r.contains(t.1.center()) && t.0.contains(s)).map(|t| t.1)
}

fn click_in(q: &mut Quiet, r: Rect, s: &str) {
    let c = within(q, r, s).unwrap_or_else(|| panic!("{s:?} isn't there: {:?}", q.stage.texts)).center();
    q.click_at(c.x, c.y);
    rest(q);
}

/// Something is chosen in the list, and the area of this kind shows it in the end.
fn follows(q: &mut Quiet, kind: &str, of: &str, says: &str) {
    let list = one(q, "contents").rect;
    click_in(q, list, of);
    let r = one(q, kind).rect;
    until(q, says, |q| within(q, r, says).is_some());
}

/// A button of a toast.
fn answer(q: &mut Quiet, toast: &str, button: &str) {
    let at = q.need(toast).center();
    let b = q.stage.texts.iter().filter(|t| t.0 == button && (t.1.center().y - at.y).abs() < 20.0 && t.1.min.x > at.x).map(|t| t.1).next();
    let c = b.unwrap_or_else(|| panic!("no {button:?} beside {toast:?}: {:?}", q.stage.texts)).center();
    q.click_at(c.x, c.y);
    rest(q);
}

/// The spiral of an area.
fn spiral(q: &Quiet, of: &InnerGeo) -> (f32, f32) {
    let c = metalcore::icons::find("spline").unwrap();
    let r = q.stage.texts.iter().filter(|t| of.rect.contains(t.1.center()) && t.0.contains(c)).map(|t| t.1).min_by(|a, b| a.min.y.total_cmp(&b.min.y)).unwrap_or_else(|| panic!("the {} has no spiral", of.kind));
    (r.center().x, r.center().y)
}

/// Lists at the left, an area that something is put into at the right, where areas of all apps lie side by side.
fn beside(w: &World, app: &str, kind: &str, state: Value, tile: &str) -> Quiet {
    let mut q = w.window("omni", "empty", Value::Null);
    let empty = one(&q, "empty").area;
    q.shell.open(app, kind, How::Beside, Some(empty), state);
    rest(&mut q);
    assert!(!q.says("Link "), "nothing is there yet that it could be linked with");
    // It is at the left from the beginning on, and the other one is put into what is empty.
    let r = one(&q, "empty").rect;
    q.stage.mouse(r.center().x, r.center().y);
    for _ in 0..40 {
        if within(&q, r, tile).is_some() {
            break;
        }
        q.wheel(-160.0);
        rest(&mut q);
    }
    click_in(&mut q, r, tile);
    q
}

fn words(q: &Quiet) -> Vec<(String, Option<String>)> {
    let mut l: Vec<_> = q.shell.window(q.win).unwrap().now().tabs().map(|t| (t.kind.clone(), t.link.clone())).collect();
    l.sort();
    l
}

fn write(p: &Path, l: &[(&str, &str)]) {
    std::fs::create_dir_all(p).unwrap();
    l.iter().for_each(|(n, t)| std::fs::write(p.join(n), t).unwrap());
}

#[test]
fn links() {
    let w = World::new("links");
    let place = w.home.join("studio/Pairs");
    write(&place, &[("alpha.txt", "The first file"), ("beta.txt", "The second file"), ("gamma.txt", "The third file"), ("note.md", "# A note\n\nIn plain words.\n")]);
    let files = || json!({ "path": place });
    let ask = "Link Preview to Contents?";

    // ----- a preview is put beside a list: the toast, and what comes of it.
    let mut q = beside(&w, "explorer", "contents", files(), "Preview");
    until(&mut q, "the files", |q| q.says("gamma.txt"));
    assert!(q.says(ask), "{:?}", q.stage.texts);
    look(&mut q, "asked");
    let (list, pre) = (one(&q, "contents"), one(&q, "preview"));
    assert!(within(&q, pre.rect, "It isn't linked yet").is_some());
    click_in(&mut q, list.rect, "alpha.txt");
    assert!(within(&q, pre.rect, "The first file").is_none(), "nothing follows without a link");
    answer(&mut q, ask, "Link");
    until(&mut q, "what is chosen", |q| within(q, pre.rect, "The first file").is_some());
    assert!(!q.says(ask), "the question is answered");
    look(&mut q, "linked");
    follows(&mut q, "preview", "beta.txt", "The second file");
    follows(&mut q, "preview", "gamma.txt", "The third file");

    // ----- kept with the arrangement, also with only the areas. Each that comes of it keeps to itself.
    q.shell.run("", "save-workspace", Args(json!({ "what": "app", "name": "Pair", "bare": true })), None);
    rest(&mut q);
    let f: Value = serde_json::from_str(&w.file("assets/workspaces/app-omni/Pair.uwork")).unwrap();
    let l = &f["apps"]["areas"]["beside"];
    assert_eq!((&l[0]["link"], &l[1]["link"]), (&json!("contents"), &json!("contents")), "{f}");
    let (win, slot) = (q.win, list.slot);
    q.shell.load(Some((win, list.group, slot)), "app/omni", "Pair", How::Tab);
    rest(&mut q);
    let some = |s: &str| Some(s.to_string());
    let of = |k: &str, l: &str| (k.to_string(), some(l));
    assert_eq!(words(&q), [of("contents", "contents"), of("contents", "contents 2"), of("preview", "contents"), of("preview", "contents 2")]);
    assert!(!q.says(ask), "what comes with an arrangement is as it was made");

    // ----- "Not now": only the question goes. By hand: with the spiral, and back with Ctrl.
    let mut q = beside(&w, "explorer", "contents", files(), "Preview");
    until(&mut q, "the files", |q| q.says("gamma.txt"));
    answer(&mut q, ask, "Not now");
    assert!(!q.says(ask) && words(&q).iter().all(|x| x.1.is_none()));
    let (list, pre) = (one(&q, "contents"), one(&q, "preview"));
    click_in(&mut q, list.rect, "alpha.txt");
    assert!(within(&q, pre.rect, "It isn't linked yet").is_some());
    let from = spiral(&q, &pre);
    q.at(from.0, from.1);
    look(&mut q, "hover-free");
    q.hold(from, (list.rect.center().x, list.rect.center().y + 120.0));
    look(&mut q, "dragged");
    q.stage.button(list.rect.center().x, list.rect.center().y + 120.0, PointerButton::Primary, false);
    rest(&mut q);
    until(&mut q, "it is linked", |q| within(q, pre.rect, "The first file").is_some());
    q.at(from.0, from.1);
    look(&mut q, "hover-linked");
    let ctrl = |q: &mut Quiet, p: (f32, f32)| {
        q.stage.hold(Modifiers::COMMAND | Modifiers::CTRL);
        q.click_at(p.0, p.1);
        q.stage.hold(Modifiers::NONE);
        rest(q);
    };
    ctrl(&mut q, from);
    assert_eq!(words(&q), [of("contents", "contents"), of("preview", "")]);
    click_in(&mut q, list.rect, "beta.txt");
    assert!(within(&q, pre.rect, "The first file").is_some(), "it keeps what it shows");
    // Like other changes of areas, that can be taken back.
    q.shell.run("", "undo-tiling", Args(Value::Null), None);
    until(&mut q, "it follows again", |q| within(q, pre.rect, "The second file").is_some());
    q.shell.run("", "undo-tiling", Args(Value::Null), None);
    rest(&mut q);
    assert!(words(&q).iter().all(|x| x.1.is_none()));

    // ----- other kinds of areas: a page for files, code for doos, and a preview for the things of any app.
    let mut q = beside(&w, "explorer", "contents", files(), "Page");
    until(&mut q, "the files", |q| q.says("gamma.txt"));
    answer(&mut q, "Link Page to Contents in Explorer?", "Link");
    follows(&mut q, "page", "note.md", "In plain words.");
    follows(&mut q, "page", "beta.txt", "The second file");
    look(&mut q, "page");
    // What somebody has gone to since is still there after a restart: here another file than the one that is chosen.
    q.wait(2.2);
    let was = serde_json::to_string(&q.shell.as_work()).unwrap();
    let was = was.replace("beta.txt\",\"follows\"", "alpha.txt\",\"follows\"");
    assert!(was.contains("alpha.txt\",\"follows\""), "{was}");
    let mut n = w.window("omni", "empty", Value::Null);
    let win = n.win;
    n.shell.open_work(&serde_json::from_str(&was).unwrap(), Some(win));
    until(&mut n, "the page", |q| all(q, "page").first().is_some_and(|p| within(q, p.rect, "The first file").is_some()));
    rest(&mut n);
    assert!(within(&n, one(&n, "page").rect, "The first file").is_some());
    follows(&mut n, "page", "gamma.txt", "The third file");

    let mut q = beside(&w, "doos", "explore", Value::Null, "Code");
    answer(&mut q, "Link Code to Doos?", "Link");
    let (list, code) = (one(&q, "explore"), one(&q, "code"));
    for (doo, says) in [("Palette", "colorsys"), ("Timecode", "as a timecode")] {
        click_in(&mut q, list.main, doo);
        until(&mut q, doo, |q| within(q, code.rect, says).is_some());
    }
    look(&mut q, "code");
    let mut q = beside(&w, "doos", "explore", Value::Null, "Preview");
    let (list, pre) = (one(&q, "explore"), one(&q, "preview"));
    // The page that says so has a button for the same. That answers the question too.
    let b = q.stage.texts.iter().find(|t| t.0 == "Link" && pre.rect.contains(t.1.center())).unwrap().1.center();
    q.click_at(b.x, b.y);
    rest(&mut q);
    assert!(!q.says("Link Preview to Doos?") && within(&q, pre.rect, "Nothing is chosen").is_some());
    click_in(&mut q, list.main, "Palette");
    until(&mut q, "a doo in the preview", |q| within(q, pre.rect, "Palette").is_some() && within(q, pre.rect, "Open").is_some());
    look(&mut q, "doo");
    // The next one, from within the preview: the list goes on.
    q.at(pre.rect.center().x, pre.rect.center().y);
    q.click_at(pre.rect.center().x, pre.rect.center().y);
    q.hot("D");
    until(&mut q, "the one after it", |q| within(q, pre.rect, "Resize").is_some());

    // ----- in an app by itself everything is as it was: a preview follows what is beside it, until somebody pins it.
    let mut q = w.window("explorer", "contents", files());
    until(&mut q, "the files", |q| q.says("gamma.txt"));
    let list = one(&q, "contents");
    q.shell.open("explorer", "preview", How::Beside, Some(list.area), Value::Null);
    rest(&mut q);
    assert!(!q.says("Link "));
    follows(&mut q, "preview", "alpha.txt", "The first file");
    follows(&mut q, "preview", "beta.txt", "The second file");
    let (list, pre) = (one(&q, "contents"), one(&q, "preview"));
    // So narrow, they have no spiral here. The menu of its icon has the same.
    assert!(!pre.spiral && pre.links);
    q.click_at(pre.rect.min.x + 14.0, pre.rect.min.y + 13.0);
    q.over("Links");
    rest(&mut q);
    look(&mut q, "menu");
    assert!(q.says("Linked with"));
    q.click("Take its links away");
    rest(&mut q);
    click_in(&mut q, list.rect, "gamma.txt");
    assert!(within(&q, pre.rect, "The second file").is_some() && within(&q, pre.rect, "The third file").is_none(), "pinned");
    look(&mut q, "pinned");
    // After a restart it still shows that, and nothing else.
    q.wait(2.2);
    let was = q.shell.as_work();
    let mut n = w.window("explorer", "contents", Value::Null);
    let win = n.win;
    n.shell.open_work(&was, Some(win));
    until(&mut n, "the pinned file", |q| all(q, "preview").first().is_some_and(|p| within(q, p.rect, "The second file").is_some()));
    follows(&mut n, "contents", "alpha.txt", "alpha.txt");
    assert!(within(&n, one(&n, "preview").rect, "The second file").is_some());
    // Wide enough, it has one. Two lists: it follows the one used last, or the one that it is linked with by hand.
    n.size(2300.0, 900.0);
    rest(&mut n);
    let (list, pre) = (one(&n, "contents"), one(&n, "preview"));
    let from = spiral(&n, &pre);
    n.drag(from, (list.main.center().x, list.main.center().y + 200.0));
    until(&mut n, "linked again", |q| within(q, pre.rect, "The first file").is_some());
    n.shell.open("explorer", "contents", How::Beside, Some(pre.area), files());
    rest(&mut n);
    let l = all(&n, "contents");
    assert_eq!(l.len(), 2);
    let pre = one(&n, "preview");
    click_in(&mut n, l[1].main, "gamma.txt");
    assert!(within(&n, pre.rect, "The first file").is_some(), "only the one that it is linked with");
    look(&mut n, "two");
}
