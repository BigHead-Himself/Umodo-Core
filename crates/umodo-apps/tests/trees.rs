//! Files as a tree: what is in the folders that are open, as it is on the disk now, and what a search has found below the folders
//! that it is in. One test in a file, since a process has one core.

mod seen;
use seen::*;
use std::fs;

/// The names in the tree, each as far in as it stands.
fn rows(q: &Quiet) -> Vec<String> {
    let mut l: Vec<(f32, f32, String)> = q.stage.texts.iter().filter(|t| t.1.min.x > 212.0 && t.1.min.x < 900.0 && t.1.min.y > 158.0 && t.1.max.y < LOW.0 && t.0.chars().any(char::is_alphabetic) && t.0.is_ascii()).map(|t| (t.1.min.y, t.1.min.x, t.0.clone())).collect();
    l.sort_by(|a, b| (a.0.round(), a.1).partial_cmp(&(b.0.round(), b.1)).unwrap());
    l.dedup_by(|b, a| (a.0 - b.0).abs() < 3.0);
    let left = l.iter().map(|t| t.1).fold(f32::MAX, f32::min);
    l.into_iter().map(|(_, x, s)| format!("{}{s}", "  ".repeat(((x - left) / metalcore::outline::STEP).round() as usize))).collect()
}

fn turn(q: &mut Quiet, title: &str) {
    let r = one(q, title);
    q.click_at(r.center().x, r.center().y);
    rest(q);
}

#[test]
fn files_as_a_tree() {
    let w = World::new("file-trees");
    let all = w.home.join("studio/Harbor Lights");
    fs::create_dir_all(all.join("Notes/Older")).unwrap();
    fs::write(all.join("Notes/plan.txt"), "a").unwrap();
    fs::write(all.join("Notes/Older/plan 1.txt"), "a").unwrap();
    // As the Explorer goes into a folder: only what is right in it is asked for.
    let folder = all.to_string_lossy().replace('\\', "/");
    let mut q = w.window("explorer", "contents", json!({ "at": folder, "levels": 0, "seek": { "umodo": "seek/1" } }));
    q.size(WIDE, 1000.0);
    until(&mut q, "the folder", |q| row(q).iter().any(|t| t.0 == "6 things"));
    press(&mut q, "Tree");
    until(&mut q, "the new folder", |q| !at(q, "Notes").is_empty());
    assert_eq!(rows(&q), ["Footage", "Notes", "Script", "Sound", "Stills", "Harbor Lights rough cut.mp4"]);
    turn(&mut q, "Notes");
    assert_eq!(rows(&q)[1..5], ["Notes", "  Older", "  plan.txt", "Script"]);
    turn(&mut q, "Older");
    assert_eq!(rows(&q)[2..5], ["  Older", "    plan 1.txt", "  plan.txt"]);

    // What happens in a folder that is open shows by itself, also if only what is right in the one above is asked for.
    fs::write(all.join("Notes/Older/plan 10.txt"), "a").unwrap();
    fs::write(all.join("Notes/Older/plan 2.txt"), "a").unwrap();
    fs::create_dir(all.join("Notes/Older/Attic")).unwrap();
    until(&mut q, "two files and a folder", |q| rows(q).len() == 12);
    assert_eq!(rows(&q)[2..8], ["  Older", "    Attic", "    plan 1.txt", "    plan 2.txt", "    plan 10.txt", "  plan.txt"]);
    fs::remove_file(all.join("Notes/Older/plan 10.txt")).unwrap();
    until(&mut q, "one file less", |q| at(q, "plan 10.txt").is_empty());
    fs::write(all.join("Notes/Older/Attic/plan 3.txt"), "a").unwrap();
    until(&mut q, "something in the folder that came", |_| w.core.index().unwrap().files().with(|d| d[0].at_path(&all.join("Notes/Older/Attic/plan 3.txt").to_string_lossy().replace('\\', "/")).is_some()));
    turn(&mut q, "Attic");
    assert_eq!(rows(&q)[3..5], ["    Attic", "      plan 3.txt"]);

    // A search shows what it has found, and only the folders above that.
    q.hot("Ctrl+F");
    q.write("plan");
    until(&mut q, "only plans", |q| at(q, "Footage").is_empty());
    assert_eq!(rows(&q), ["Notes", "  Older", "    Attic", "      plan 3.txt", "    plan 1.txt", "    plan 2.txt", "  plan.txt"]);
    turn(&mut q, "Older");
    assert_eq!(rows(&q), ["Notes", "  Older", "  plan.txt"]);
    fs::write(all.join("Script/plan b.txt"), "a").unwrap();
    until(&mut q, "one more", |q| !at(q, "plan b.txt").is_empty());
    assert_eq!(rows(&q), ["Notes", "  Older", "  plan.txt", "Script", "  plan b.txt"]);

    // A tag holds what has it, and the tags in it what has those.
    for (file, tag) in [("plan.txt", "trip"), ("Older/plan 1.txt", "trip/first"), ("Older/plan 2.txt", "trip/first/rest")] {
        w.core.say_about(&[all.join("Notes").join(file).to_string_lossy().replace('\\', "/")], "tag", Some(json!([tag]))).unwrap();
    }
    let mut q = w.window("explorer", "contents", json!({ "tree": 1, "at": "trip", "seek": { "umodo": "seek/1", "view": { "as": "tree" } } }));
    q.size(WIDE, 1000.0);
    until(&mut q, "the tag in it", |q| rows(q).len() == 2);
    assert_eq!(rows(&q), ["first", "plan.txt"]);
    turn(&mut q, "first");
    assert_eq!(rows(&q), ["first", "  rest", "  plan 1.txt", "plan.txt"]);
}
