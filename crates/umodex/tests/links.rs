//! Links that still lead to their files after these were moved.

mod common;
use common::{Dir, until};
use std::fs;
use umodex::link::{Sure, To, Way};

#[test]
fn links() {
    let d = Dir::new("links");
    let text = |n: usize| format!("file {n} {}", "x".repeat(n * 70_000));
    let files: Vec<String> = (0..6).map(|i| d.write(&format!("work/{i}.bin"), &text(i))).collect();
    let folder = d.path("work");
    let u = d.open("pc");
    let t: Vec<_> = files.iter().map(|f| u.link_to(f, &d.path("links")).unwrap()).collect();
    let to_folder = u.link_to(&folder, &d.path("links")).unwrap();
    assert_eq!(t[1].file.as_deref(), Some("../work/1.bin"));
    let go = |t: &umodo_formats::types::common::Target, from: &str| u.follow(t, &d.path(from), &|_: &str| None);
    let file = |p: &str, sure, way| Some(To::File { path: d.path(p), folder: false, sure, way });
    // Nothing has moved; and then the link itself.
    assert_eq!(go(&t[0], "links"), file("work/0.bin", Sure::Same, Way::Beside));
    assert_eq!(go(&t[0], "links/deeper"), file("work/0.bin", Sure::Same, Way::Device));
    assert_eq!(go(&to_folder, "links"), Some(To::File { path: folder.clone(), folder: true, sure: Sure::Same, way: Way::Beside }));
    // Changed, in its place.
    fs::write(&files[1], "something else").unwrap();
    assert_eq!(go(&t[1], "links"), file("work/1.bin", Sure::Place, Way::Beside));
    // Moved and renamed on the same disk.
    fs::create_dir_all(d.path("else")).unwrap();
    fs::rename(&files[2], d.path("else/two.bin")).unwrap();
    let numbered = !t[2].ids.is_empty();
    let way = if numbered { Way::Number } else { Way::Content };
    until("moved", || go(&t[2], "links") == file("else/two.bin", Sure::Same, way));
    // Copied somewhere else and deleted: another number, the same name.
    fs::copy(&files[3], d.path("else/3.bin")).unwrap();
    fs::remove_file(&files[3]).unwrap();
    until("copied", || go(&t[3], "links") == file("else/3.bin", Sure::Same, Way::Name));
    // The same under another name.
    fs::copy(&files[4], d.path("else/four")).unwrap();
    fs::remove_file(&files[4]).unwrap();
    until("the same content", || go(&t[4], "links") == file("else/four", Sure::Same, Way::Content));
    // Gone; another file of the same name and size isn't it.
    fs::remove_file(&files[5]).unwrap();
    fs::write(d.path("else/5.bin"), "y".repeat(text(5).len())).unwrap();
    until("the wrong one is known", || common::found(&u, "whole:5.bin").len() == 1);
    assert_eq!(go(&t[5], "links"), None);
    let mut web = t[5].clone();
    web.web.push("https://example.org/5.bin".into());
    assert_eq!(go(&web, "links"), Some(To::Web("https://example.org/5.bin".into())));
}
