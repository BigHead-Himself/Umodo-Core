//! Recodoos: what somebody said and showed on the screen, and the tasks that an AI made of it. Each has its recording, with
//! everything that Mindoo keeps of one but the film and the voice themselves.

use crate::{Chance, DAY, HOUR, MINUTE, life};
use egui::{Color32, ColorImage};
use serde_json::{Value, json};
use std::path::Path;
use umodo_formats::time::utc_text;

const SECOND: i64 = 1_000_000;

struct Talk {
    number: u32,
    project: &'static str,
    name: &'static str,
    title: &'static str,
    summary: &'static str,
    /// When it was recorded, before the moment at which the clock stands still.
    ago: i64,
    /// "waits", "started", "taken", or "" for one that a single AI wrote and did.
    ai2: &'static str,
    branch: &'static str,
    issues: &'static [u32],
    said: &'static [&'static str],
    task: &'static str,
    done: &'static str,
    app: (&'static str, &'static str),
}

const TALKS: &[Talk] = &[
    Talk {
        number: 5,
        project: "Field-Guide",
        name: "a-page-for-each-plate",
        title: "A page for each plate",
        summary: "Every plate on the website gets a page of its own, with the drawing large, its names, and where the plant grows.",
        ago: 3 * HOUR,
        ai2: "waits",
        branch: "plate-pages",
        issues: &[],
        said: &[
            "So this is the page with all the plates, and when I click on one of them nothing happens.",
            "I want each plate to have a page of its own, with the drawing as large as it fits.",
            "Below it come the names, the Latin one in italics, and then where the plant grows.",
            "The text for that is already in the folder with the chapters, one file for each family.",
            "And at the bottom there are two arrows, to the plate before and to the next one.",
            "The grid stays as it is, only the cards become links.",
            "Take the fern as the first one, that is the plate that everybody asks for.",
        ],
        task: "# A page for each plate\n\nThe website shows all plates in a grid, but a click on one does nothing. Each plate gets a page of its own.\n\n## What the page has\n\n- The drawing, as large as it fits.\n- The names below it, with the Latin one in italics, and then where the plant grows. The texts are in the folder with the chapters, one file for each family.\n- Two arrows at the bottom, to the plate before and to the next one.\n\n![The grid as it is now](screenshots/f0002.png)\n\n## What stays\n\n- The grid stays as it is. Only its cards become links.\n\n## Where to begin\n\n- Take the fern first: that is the plate that everybody asks for.\n",
        done: "",
        app: ("Field Guide - Plates", "firefox.exe"),
    },
    Talk {
        number: 4,
        project: "Kiln-and-Co",
        name: "prices-with-two-decimals",
        title: "Prices with two decimals, everywhere",
        summary: "Prices show two decimals in the shop, in the basket and in the mail, with a comma or a point as the language has it.",
        ago: DAY + 2 * HOUR,
        ai2: "started",
        branch: "two-decimals",
        issues: &[31, 32],
        said: &[
            "The blue jug costs forty two euros fifty, but here it says forty two point five.",
            "Prices always have two decimals, in the shop, in the basket, and in the mail that goes out.",
            "In German it is a comma, in English a point, that comes from the language of the page.",
            "And the postage is missing in the sum of the basket, please have a look why.",
        ],
        task: "# Prices with two decimals, everywhere\n\nThe blue jug costs 42.50, but the shop says 42.5.\n\n## Issue 1: Two decimals\n\nPrices always have two decimals: in the shop, in the basket, and in the mail that goes out. A comma or a point comes from the language of the page.\n\n![The price of the blue jug](screenshots/f0002.png)\n\n## Issue 2: The postage is missing in the sum\n\nThe sum of the basket leaves the postage out. Find out why.\n",
        done: "",
        app: ("Kiln & Co - Basket", "firefox.exe"),
    },
    Talk {
        number: 3,
        project: "Harbor-Lights",
        name: "titles-at-the-left",
        title: "The titles go to the left",
        summary: "All titles of the film stand at the left edge, as high as the horizon, and fade in more slowly.",
        ago: 4 * DAY + HOUR,
        ai2: "taken",
        branch: "",
        issues: &[],
        said: &[
            "The titles are in the middle now, and they cover the lighthouse.",
            "Put all of them to the left edge, about as high as the horizon.",
            "And they come in too fast, make that one second instead of half a second.",
        ],
        task: "# The titles go to the left\n\n- The titles cover the lighthouse. All of them go to the left edge, about as high as the horizon.\n- They fade in too fast: one second instead of half a second.\n\n![A title over the lighthouse](screenshots/f0002.png)\n",
        done: "All 9 titles were moved, and they fade in within a second",
        app: ("harbor-lights.prproj - Premiere Pro", "Adobe Premiere Pro.exe"),
    },
    Talk {
        number: 2,
        project: "Field-Guide",
        name: "check-the-latin-names",
        title: "Check the Latin names",
        summary: "All Latin names of the book were compared with the current list. Four of them have changed.",
        ago: 9 * DAY,
        ai2: "",
        branch: "",
        issues: &[],
        said: &["Go through all Latin names in the chapters and compare them with the current list.", "Names do change, so tell me which ones are old, but don't change them yet."],
        task: "# Check the Latin names\n\nCompare all Latin names in the chapters with the current list. Say which ones are old, and leave the text as it is.\n",
        done: "4 of 118 names are old. They are listed in names.md",
        app: ("2 Woodland.md - Obsidian", "Obsidian.exe"),
    },
];

/// The lines of a track, in the order of time.
struct Track(&'static str, Vec<Value>);

impl Track {
    fn save(mut self, to: &Path, file: &str) -> Result<(), String> {
        self.1.sort_by_key(|r| r["t"].as_i64());
        let head = json!({"umodo": "track/1", "track": format!("{}/mindoo/mindoo.{}", life::DEVICE, self.0), "kind": format!("mindoo.{}/1", self.0), "shape": if self.0 == "mouse" { "state" } else { "event" }, "source": {"app": "mindoo", "version": "0.1.0"}});
        let text = std::iter::once(head).chain(self.1).map(|v| v.to_string() + "\n").collect::<String>();
        std::fs::write(to.join(format!("{file}.tcore")), text).map_err(|e| e.to_string())
    }
}

const W: usize = 960;
const H: usize = 540;

/// A screen with a program on it. Texts are bars: what they say is in the tracks.
fn screen(seed: u64, step: usize) -> ColorImage {
    let mut i = ColorImage::filled([W, H], Color32::from_rgb(38, 46, 60));
    let mut rect = |x: usize, y: usize, w: usize, h: usize, c: [u8; 3]| {
        for y in y..(y + h).min(H) {
            i.pixels[y * W + x.min(W)..y * W + (x + w).min(W)].fill(Color32::from_rgb(c[0], c[1], c[2]));
        }
    };
    let mut c = Chance::new(seed);
    rect(40, 26, 880, 480, [250, 250, 248]);
    rect(40, 26, 880, 30, [226, 228, 232]);
    for (n, x) in [[232u8, 104, 92], [240, 190, 80], [110, 190, 100]].iter().zip([52, 70, 88]) {
        rect(x, 36, 10, 10, *n);
    }
    rect(130, 33, 420, 16, [250, 250, 250]);
    rect(72, 76, 210, 18, [70, 78, 92]);
    if step % 4 < 2 {
        // A grid of cards. One of them is what it is about.
        for n in 0..8 {
            let (x, y) = (72 + (n % 4) * 208, 112 + (n / 4) * 188);
            let it = n == 1 + step % 3;
            rect(x, y, 192, 172, if it { [255, 222, 150] } else { [232, 234, 238] });
            rect(x + 6, y + 6, 180, 116, [(120 + c.whole(0, 90)) as u8, (140 + c.whole(0, 80)) as u8, (120 + c.whole(0, 90)) as u8]);
            rect(x + 10, y + 132, 60 + c.whole(0, 90) as usize, 9, [92, 100, 112]);
            rect(x + 10, y + 148, 40 + c.whole(0, 60) as usize, 7, [168, 174, 184]);
        }
    } else {
        // One of them, large, with its text.
        rect(72, 112, 400, 360, [(120 + c.whole(0, 90)) as u8, 170, (120 + c.whole(0, 90)) as u8]);
        for n in 0..9 {
            rect(500, 120 + n * 30, 180 + c.whole(0, 200) as usize, 9, if n == 2 + step % 3 { [214, 120, 60] } else { [130, 138, 150] });
        }
    }
    rect(0, 516, W, 24, [24, 28, 36]);
    for n in 0..7 {
        rect(390 + n * 28, 520, 16, 16, [(90 + c.whole(0, 140)) as u8, (90 + c.whole(0, 140)) as u8, (90 + c.whole(0, 140)) as u8]);
    }
    i
}

fn recording(t: &Talk, now: i64, raw: &Path) -> Result<(String, i64, i64), String> {
    let mut c = Chance::new(t.number as u64 * 97);
    let start = now - t.ago;
    let stamp = {
        let d = utc_text(start);
        format!("{}__{}-000", &d[..10], d[11..19].replace(':', "-"))
    };
    let to = raw.join(&stamp);
    std::fs::create_dir_all(to.join("frames")).map_err(|e| e.to_string())?;
    let [mut words, mut said, mut input, mut mouse, mut windows, mut browser, mut clip, mut frames] = [("word", "words"), ("said", "transcript"), ("input", "input"), ("mouse", "mouse"), ("windows", "windows"), ("browser", "browser"), ("clipboard", "clipboard"), ("frame", "frames")].map(|(k, _)| Track(k, vec![]));
    windows.1.push(json!({"t": start, "v": {"window": 1310, "title": t.app.0, "app": t.app.1, "area": [80, 52, 1760, 960], "class": "Window", "maximized": false}}));
    if t.app.1 == "firefox.exe" {
        browser.1.push(json!({"t": start, "v": {"window": 1310, "app": t.app.1, "title": t.app.0, "url": format!("http://localhost:8080/{}", t.project.to_lowercase())}}));
    }
    let mut at = start + 1_800_000;
    let (mut x, mut y) = (960.0, 540.0);
    for (n, s) in t.said.iter().enumerate() {
        let from = at;
        for w in s.split(' ') {
            let d = 90_000 + 52_000 * w.len() as i64;
            words.1.push(json!({"t": at, "d": d, "v": {"word": w, "sure": (c.between(0.82, 0.99) * 100.0).round() / 100.0, "phrase": n + 1}}));
            at += d + c.whole(20_000, 110_000);
        }
        said.1.push(json!({"t": from, "d": at - from, "v": {"text": s, "chunk": 1, "timed": "whisper"}}));
        // While it is said, the mouse goes to what it is about, and clicks there.
        let (tx, ty) = (c.between(240.0, 1640.0), c.between(240.0, 880.0));
        let hit = from + (at - from) * 2 / 3;
        for k in 0..=24 {
            let f = k as f64 / 24.0;
            let f = f * f * (3.0 - 2.0 * f);
            mouse.1.push(json!({"t": from + ((hit - from) as f64 * k as f64 / 24.0) as i64, "v": [(x + (tx - x) * f).round(), (y + (ty - y) * f).round()]}));
        }
        (x, y) = (tx, ty);
        let thing = ["Card", "Price", "Names", "Next", "Heading", "Basket"][(n + t.number as usize) % 6];
        input.1.push(json!({"t": hit, "v": {"event": "button-down", "button": "left", "x": x.round(), "y": y.round(), "window": 1310, "title": t.app.0, "app": t.app.1}}));
        input.1.push(json!({"t": hit, "v": {"event": "element", "x": x.round(), "y": y.round(), "element": {"name": thing, "type": "Link", "area": [(x - 60.0).round(), (y - 20.0).round(), 120, 40]}}}));
        input.1.push(json!({"t": hit + 90_000, "v": {"event": "button-up", "button": "left", "x": x.round(), "y": y.round()}}));
        for (t, why) in [(from, "speech"), (hit, "left click")] {
            let id = format!("f{:04}", frames.1.len() + 1);
            let file = format!("frames/{id}.png");
            std::fs::write(to.join(&file), metalcore::render::png(&screen(n as u64 / 2 + 5, frames.1.len()))).map_err(|e| e.to_string())?;
            frames.1.push(json!({"t": t, "v": {"id": id, "why": why, "file": file}}));
        }
        if n == 2 {
            for (k, code) in [("Ctrl", 162), ("C", 67)] {
                input.1.push(json!({"t": at, "v": {"event": "key-down", "key": k, "code": code, "with": if k == "C" { json!(["Ctrl"]) } else { json!([]) }}}));
            }
            clip.1.push(json!({"t": at + 30_000, "v": {"app": t.app.1, "formats": 3, "text": s.split(' ').take(5).collect::<Vec<_>>().join(" ")}}));
            windows.1.push(json!({"t": at + 200_000, "v": {"window": 1344, "title": "Chapters", "app": "explorer.exe", "area": [300, 180, 1100, 700], "class": "Window", "maximized": false}}));
            windows.1.push(json!({"t": at + 4_200_000, "v": {"window": 1310, "title": t.app.0, "app": t.app.1, "area": [80, 52, 1760, 960], "class": "Window", "maximized": false}}));
        }
        at += c.whole(500_000, 1_900_000);
    }
    let end = at + SECOND;
    for (t, f) in [(words, "words"), (said, "transcript"), (input, "input"), (mouse, "mouse"), (windows, "windows"), (browser, "browser"), (clip, "clipboard"), (frames, "frames")] {
        if !t.1.is_empty() {
            t.save(&to, f)?;
        }
    }
    let put = |name: &str, v: Value| std::fs::write(to.join(name), umodo_formats::json::print(&v)).map_err(|e| e.to_string());
    put("capture.recodoo", json!({"umodo": "recodoo/1", "from": utc_text(start), "to": utc_text(end), "mindoo:monitors": [{"area": [0, 0, 1920, 1080], "work-area": [0, 0, 1920, 1032], "dpi": 96}]}))?;
    put("_.recodoo", json!({"umodo": "recodoo/1", "id": stamp, "title": t.name, "from": utc_text(start), "to": utc_text(end), "places": [{"title": t.project}], "mindoo:status": "processed"}))?;
    Ok((stamp, start, end))
}

pub fn make(all: &Path, now: i64) -> Result<(), String> {
    let raw = all.join("raw");
    for t in TALKS {
        let (stamp, start, end) = recording(t, now, &raw)?;
        let to = all.join(format!("{}__{}", t.project, t.name));
        std::fs::create_dir_all(to.join("screenshots")).map_err(|e| e.to_string())?;
        let id = format!("recodoo-{:05}", t.number);
        let mut files = vec![];
        if t.task.contains("f0002.png") {
            std::fs::copy(raw.join(&stamp).join("frames/f0002.png"), to.join("screenshots/f0002.png")).map_err(|e| e.to_string())?;
            files.push("screenshots/f0002.png");
        }
        std::fs::write(to.join(format!("{id}.md")), t.task).map_err(|e| e.to_string())?;
        let web = format!("https://example.org/{}", t.project.to_lowercase());
        let ai = if t.ai2.is_empty() {
            json!([{"does": "write and do the task", "model": "opus", "effort": "high"}])
        } else {
            json!([{"does": "write the task", "model": "opus", "effort": "medium"}, {"does": "do the task", "model": "opus", "effort": "high"}])
        };
        let mut v = json!({
            "umodo": "recodoo/1", "id": id, "title": t.title, "from": utc_text(start), "to": utc_text(end), "summary": t.summary, "task": format!("{id}.md"),
            "places": [{"title": t.project, "branch": t.branch, "web": web}], "ai": ai, "files": files,
            "issues": t.issues.iter().map(|n| format!("{web}/issues/{n}")).collect::<Vec<_>>(),
        });
        if t.branch.is_empty() {
            v["places"][0].as_object_mut().unwrap().remove("branch");
        }
        if !t.done.is_empty() {
            v["done"] = json!([{"about": t.done}]);
        }
        v["mindoo:created"] = json!(utc_text(end + 3 * MINUTE + 12 * SECOND));
        v["mindoo:name"] = json!(t.name);
        v["mindoo:session"] = json!(stamp);
        if !t.ai2.is_empty() {
            v["mindoo:ai2"] = json!(t.ai2);
            v["mindoo:ai2-since"] = json!(utc_text(end + 4 * MINUTE));
        }
        std::fs::write(to.join("_.recodoo"), umodo_formats::json::print(&v)).map_err(|e| e.to_string())?;
    }
    // One that the first AI is still writing down.
    let at = now - 6 * MINUTE;
    let to = raw.join("2026-11-18__14-24-00-000");
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    std::fs::write(to.join("_.recodoo"), umodo_formats::json::print(&json!({"umodo": "recodoo/1", "id": "2026-11-18__14-24-00-000", "title": "opening-hours-in-the-footer", "from": utc_text(at), "to": utc_text(at + 74 * SECOND), "places": [{"title": "Kiln-and-Co"}], "ai": [{"does": "write the task", "model": "opus", "effort": "medium"}, {"does": "do the task", "model": "opus", "effort": "high"}], "mindoo:status": "ai1"}))).map_err(|e| e.to_string())
}
