//! Drawdoos: the plan of a kitchen, a storyboard, ideas for a logo, a garden, how a week goes, and a snip.

use crate::{Chance, DAY, HOUR, MINUTE};
use draw_core::file::{Open, path_of, space_file};
use draw_core::model::{Doc, Kind, Object, On, Picture, Point, Space};
use serde_json::json;
use std::path::Path;
use umodo_formats::time::utc_text;

type P = (f64, f64);

const WHITE: [f64; 4] = [0.0, 0.0, 96.0, 100.0];
const GREY: [f64; 4] = [220.0, 8.0, 62.0, 100.0];
const RED: [f64; 4] = [6.0, 72.0, 94.0, 100.0];
const ORANGE: [f64; 4] = [30.0, 78.0, 98.0, 100.0];
const YELLOW: [f64; 4] = [48.0, 70.0, 98.0, 100.0];
const GREEN: [f64; 4] = [128.0, 52.0, 80.0, 100.0];
const TEAL: [f64; 4] = [176.0, 58.0, 82.0, 100.0];
const BLUE: [f64; 4] = [212.0, 62.0, 98.0, 100.0];
const PURPLE: [f64; 4] = [266.0, 44.0, 98.0, 100.0];

/// A color with less of it: for insides.
fn thin(c: [f64; 4], a: f64) -> [f64; 4] {
    [c[0], c[1], c[2] * 0.85, a]
}

struct Pen {
    doc: Doc,
    /// When the next object is drawn.
    at: i64,
    c: Chance,
}

impl Pen {
    /// `ago`: before the moment at which the clock stands still.
    fn new(name: &str, now: i64, ago: i64) -> Pen {
        let at = (now - ago) / 1000;
        Pen { doc: Doc::new(name.into(), at, Space { on: On::Canvas, ..Default::default() }), at, c: Chance::new(name.len() as u64 + 31) }
    }

    fn add(&mut self, kind: Kind, name: &str, color: [f64; 4], w: f64, bend: f64, l: &[P]) -> &mut Object {
        self.at += 9_000 + self.c.whole(0, 22_000);
        let id = self.doc.ids.object();
        let mut o = Object::new(id, kind, self.at);
        o.color = color;
        if !name.is_empty() {
            (o.name, o.renamed) = (name.into(), true);
        }
        o.points = l.iter().map(|p| Point::new(self.doc.ids.point(), p.0, p.1, w, bend, self.at)).collect();
        self.doc.objects.push(o);
        self.doc.objects.last_mut().unwrap()
    }

    fn rect(&mut self, name: &str, color: [f64; 4], [x, y, w, h]: [f64; 4], round: f64, fill: Option<[f64; 4]>) -> &mut Object {
        let o = self.add(Kind::Rectangle, name, color, 3.0, 0.0, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
        (o.closed, o.fill) = (true, fill);
        for p in &mut o.points {
            (p.round, p.even) = ([round; 2], true);
        }
        o
    }

    fn ellipse(&mut self, name: &str, color: [f64; 4], (x, y): P, (a, b): P, fill: Option<[f64; 4]>) -> &mut Object {
        let kind = if a == b { Kind::Circle } else { Kind::Ellipse };
        let o = self.add(kind, name, color, 3.0, 1.0, &[(x - a, y), (x, y - b), (x + a, y), (x, y + b)]);
        (o.closed, o.fill) = (true, fill);
        o
    }

    fn arrow(&mut self, name: &str, color: [f64; 4], l: &[P]) -> &mut Object {
        self.add(Kind::Arrow, name, color, 5.0, 1.0, l)
    }

    fn line(&mut self, name: &str, color: [f64; 4], w: f64, l: &[P]) -> &mut Object {
        self.add(Kind::Line, name, color, w, 1.0, l)
    }

    /// Something round that grew: by hand, around a middle.
    fn blob(&mut self, name: &str, color: [f64; 4], (x, y): P, (a, b): P, fill: f64) {
        let l: Vec<P> = (0..9).map(|i| {
            let (s, c) = (i as f64 / 9.0 * std::f64::consts::TAU).sin_cos();
            let r = self.c.between(0.84, 1.12);
            (x + c * a * r, y + s * b * r)
        }).collect();
        let o = self.add(Kind::Free, name, color, 3.0, 1.0, &l);
        (o.closed, o.fill) = (true, Some(thin(color, fill)));
    }

    fn save(mut self, space: &Path) -> Result<(), String> {
        self.doc.modified = self.at;
        let to = path_of(space, &self.doc.name);
        std::fs::write(&to, Open::text_of(&self.doc, space, |_| None)).map_err(|e| format!("{}: {e}", to.display()))
    }
}

/// A folder that is a space, always with the same id.
fn space(all: &Path, name: &str, id: &str, made: i64, opens: &str) -> Result<std::path::PathBuf, String> {
    let to = all.join(name);
    let f = space_file(&to);
    std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&f, serde_json::to_string_pretty(&json!({"umodo": "space/1", "id": id, "draw": format!("{opens}.draw"), "made": utc_text(made)})).unwrap()).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn make(all: &Path, now: i64) -> Result<(), String> {
    kitchen(&space(all, "Kitchen", "01kdraw0kitchen", now - 16 * DAY, "Plan")?, now)?;
    storyboard(&space(all, "Harbor Lights", "01kdraw00harbor1", now - 5 * DAY, "Shot 1")?, now)?;
    logo(&space(all, "Kiln & Co", "01kdraw00000logo", now - 9 * DAY, "Three ideas")?, now)?;
    garden(&space(all, "Garden", "01kdraw000garden", now - 30 * DAY, "Beds in spring")?, now)?;
    week(&space(all, "space-00001", "01kdraw0000week1", now - 2 * DAY, "How the week goes")?, now)?;
    std::fs::write(all.join(".last-space-number"), "1").map_err(|e| e.to_string())?;
    snip(&space(&all.join("snips"), "2026-11-17", "01kdraw000snips1", now - DAY, "Chart")?, now)
}

fn kitchen(to: &Path, now: i64) -> Result<(), String> {
    let mut p = Pen::new("Plan", now, 3 * DAY + 2 * HOUR);
    p.rect("Room", WHITE, [0.0, 0.0, 760.0, 520.0], 0.0, None).points.iter_mut().for_each(|p| p.thickness = 7.0);
    p.rect("Counter", TEAL, [20.0, 20.0, 470.0, 86.0], 8.0, Some(thin(TEAL, 22.0)));
    p.rect("Fridge", BLUE, [506.0, 20.0, 92.0, 86.0], 8.0, Some(thin(BLUE, 35.0)));
    p.rect("Sink", GREY, [70.0, 38.0, 110.0, 50.0], 16.0, None);
    for (i, (x, y)) in [(300.0, 48.0), (344.0, 48.0), (300.0, 80.0), (344.0, 80.0)].into_iter().enumerate() {
        p.ellipse(["Stove", "", "", ""][i], RED, (x, y), (13.0, 13.0), None);
    }
    p.rect("Shelves", TEAL, [20.0, 180.0, 60.0, 300.0], 6.0, Some(thin(TEAL, 22.0)));
    p.ellipse("Table", ORANGE, (440.0, 320.0), (130.0, 84.0), Some(thin(ORANGE, 28.0)));
    for (x, y) in [(300.0, 262.0), (300.0, 372.0), (584.0, 262.0), (584.0, 372.0)] {
        p.ellipse("", ORANGE, (x, y), (22.0, 22.0), None);
    }
    p.line("Door", YELLOW, 4.0, &[(660.0, 520.0), (668.0, 450.0), (740.0, 432.0)]);
    p.arrow("Way in", GREEN, &[(700.0, 560.0), (690.0, 440.0), (610.0, 180.0)]).comments = vec!["Keep this free".into(), "At least 90 cm".into()];
    p.arrow("", GREEN, &[(600.0, 160.0), (420.0, 176.0), (200.0, 130.0)]);
    p.save(to)?;

    let mut p = Pen::new("Lamp over the table", now, 2 * DAY + 5 * HOUR);
    p.line("Ceiling", WHITE, 7.0, &[(0.0, 0.0), (420.0, 0.0)]);
    p.line("Cable", GREY, 3.0, &[(210.0, 0.0), (214.0, 70.0), (210.0, 150.0)]);
    let o = p.add(Kind::Shape, "Lamp", YELLOW, 4.0, 0.0, &[(170.0, 150.0), (250.0, 150.0), (300.0, 220.0), (120.0, 220.0)]);
    (o.closed, o.fill) = (true, Some(thin(YELLOW, 45.0)));
    for (a, b) in [(130.0, 60.0), (170.0, 140.0), (250.0, 280.0), (290.0, 360.0)] {
        p.line("", thin(YELLOW, 55.0), 3.0, &[(a, 236.0), (b, 360.0)]);
    }
    p.line("Table", ORANGE, 9.0, &[(20.0, 400.0), (400.0, 400.0)]);
    p.save(to)
}

fn storyboard(to: &Path, now: i64) -> Result<(), String> {
    let frame = |p: &mut Pen, sky: [f64; 4]| p.rect("Frame", WHITE, [0.0, 0.0, 640.0, 360.0], 0.0, Some(sky)).points.iter_mut().for_each(|p| p.thickness = 5.0);
    let mut p = Pen::new("Shot 1", now, DAY + 4 * HOUR);
    frame(&mut p, [232.0, 48.0, 22.0, 100.0]);
    p.ellipse("Moon", YELLOW, (120.0, 80.0), (30.0, 30.0), Some(thin(YELLOW, 70.0)));
    let o = p.add(Kind::Free, "Rock", GREY, 4.0, 1.0, &[(330.0, 300.0), (380.0, 246.0), (470.0, 226.0), (560.0, 250.0), (610.0, 300.0)]);
    (o.closed, o.fill) = (true, Some(thin(GREY, 55.0)));
    let o = p.add(Kind::Shape, "Lighthouse", WHITE, 4.0, 0.0, &[(446.0, 232.0), (456.0, 96.0), (488.0, 96.0), (500.0, 232.0)]);
    (o.closed, o.fill) = (true, Some(thin(RED, 75.0)));
    p.rect("Lamp", YELLOW, [452.0, 66.0, 40.0, 28.0], 6.0, Some(thin(YELLOW, 90.0)));
    let o = p.add(Kind::Shape, "Beam", thin(YELLOW, 40.0), 2.0, 0.0, &[(450.0, 76.0), (30.0, 150.0), (30.0, 230.0), (450.0, 86.0)]);
    (o.closed, o.fill) = (true, Some(thin(YELLOW, 22.0)));
    for (i, y) in [306.0, 322.0, 338.0].into_iter().enumerate() {
        let l: Vec<P> = (0..9).map(|k| (14.0 + k as f64 * 76.0, y + if (k + i) % 2 == 0 { 5.0 } else { -5.0 })).collect();
        p.line(["Sea", "", ""][i], BLUE, 3.0, &l);
    }
    p.arrow("Camera goes in", RED, &[(250.0, 430.0), (320.0, 340.0), (420.0, 200.0)]).comments = vec!["Slowly, 6 seconds".into()];
    p.save(to)?;

    let mut p = Pen::new("Shot 2", now, DAY + 3 * HOUR);
    frame(&mut p, [24.0, 46.0, 62.0, 100.0]);
    p.ellipse("Sun", ORANGE, (320.0, 200.0), (64.0, 64.0), Some(thin(ORANGE, 90.0)));
    p.line("Horizon", WHITE, 3.0, &[(4.0, 210.0), (636.0, 210.0)]);
    for (n, x, y, s) in [("Boat 1", 170.0, 250.0, 1.0), ("Boat 2", 400.0, 236.0, 0.7), ("Boat 3", 520.0, 226.0, 0.45)] {
        let o = p.add(Kind::Shape, n, PURPLE, 4.0 * s, 0.5, &[(x - 70.0 * s, y), (x + 70.0 * s, y), (x + 44.0 * s, y + 30.0 * s), (x - 46.0 * s, y + 30.0 * s)]);
        (o.closed, o.fill) = (true, Some(thin(PURPLE, 80.0)));
        p.line("", PURPLE, 4.0 * s, &[(x, y), (x, y - 90.0 * s)]);
        let o = p.add(Kind::Triangle, "", WHITE, 3.0 * s, 0.2, &[(x + 5.0 * s, y - 88.0 * s), (x + 52.0 * s, y - 12.0 * s), (x + 5.0 * s, y - 12.0 * s)]);
        (o.closed, o.fill) = (true, Some(thin(WHITE, 70.0)));
    }
    p.arrow("They leave", GREEN, &[(260.0, 320.0), (420.0, 310.0), (570.0, 260.0)]);
    p.save(to)
}

fn logo(to: &Path, now: i64) -> Result<(), String> {
    let mut p = Pen::new("Three ideas", now, 6 * DAY + HOUR);
    p.ellipse("Seed", GREEN, (110.0, 120.0), (90.0, 90.0), Some(thin(GREEN, 100.0)));
    p.line("", WHITE, 12.0, &[(66.0, 160.0), (104.0, 128.0), (112.0, 84.0), (160.0, 74.0)]);
    let o = p.add(Kind::Free, "Leaf", TEAL, 4.0, 1.0, &[(300.0, 200.0), (310.0, 90.0), (440.0, 36.0), (424.0, 160.0)]);
    (o.closed, o.fill) = (true, Some(thin(TEAL, 90.0)));
    p.line("", WHITE, 8.0, &[(306.0, 208.0), (356.0, 140.0), (416.0, 66.0)]);
    let o = p.add(Kind::Hexagon, "Cell", ORANGE, 12.0, 0.0, &[(620.0, 30.0), (698.0, 75.0), (698.0, 165.0), (620.0, 210.0), (542.0, 165.0), (542.0, 75.0)]);
    o.closed = true;
    o.points.iter_mut().for_each(|p| (p.round, p.even) = ([18.0; 2], true));
    p.ellipse("", ORANGE, (620.0, 120.0), (24.0, 24.0), Some(thin(ORANGE, 100.0)));
    p.arrow("This one", RED, &[(420.0, 320.0), (372.0, 296.0), (364.0, 234.0)]).comments = vec!["Also works in one color".into()];
    p.save(to)
}

fn garden(to: &Path, now: i64) -> Result<(), String> {
    let mut p = Pen::new("Beds in spring", now, 20 * DAY);
    p.rect("Fence", GREY, [0.0, 0.0, 820.0, 480.0], 0.0, None);
    p.blob("Lawn", GREEN, (420.0, 270.0), (210.0, 130.0), 18.0);
    for (n, c, x, y, a, b) in [("Tomatoes", RED, 110.0, 110.0, 80.0, 60.0), ("Beans", GREEN, 280.0, 80.0, 60.0, 44.0), ("Lavender", PURPLE, 710.0, 120.0, 74.0, 66.0), ("Pumpkins", ORANGE, 120.0, 370.0, 86.0, 66.0), ("Herbs", TEAL, 700.0, 380.0, 78.0, 56.0)] {
        p.blob(n, c, (x, y), (a, b), 42.0);
    }
    p.line("Path", YELLOW, 14.0, &[(410.0, 478.0), (380.0, 400.0), (450.0, 300.0), (520.0, 190.0), (500.0, 4.0)]);
    p.ellipse("Pond", BLUE, (470.0, 330.0), (56.0, 34.0), Some(thin(BLUE, 60.0)));
    p.save(to)
}

fn week(to: &Path, now: i64) -> Result<(), String> {
    let mut p = Pen::new("How the week goes", now, 5 * HOUR);
    for (i, (n, c)) in [("Write", BLUE), ("Plates", PURPLE), ("Film", RED), ("Cut", ORANGE), ("Kiln", GREEN)].into_iter().enumerate() {
        let x = i as f64 * 190.0;
        let y = if i % 2 == 0 { 0.0 } else { 70.0 };
        p.rect(n, c, [x, y, 130.0, 74.0], 14.0, Some(thin(c, 34.0)));
        if i < 4 {
            let to = if i % 2 == 0 { 107.0 } else { 37.0 };
            p.arrow("", WHITE, &[(x + 134.0, y + 37.0), (x + 160.0, (y + 37.0 + to) / 2.0), (x + 186.0, to)]);
        }
    }
    p.arrow("What we learned", GREY, &[(824.0, 90.0), (620.0, 240.0), (240.0, 230.0), (66.0, 86.0)]).comments = vec!["Every Friday".into()];
    p.save(to)
}

/// A piece of the screen with a chart, and what was drawn on it.
fn snip(to: &Path, now: i64) -> Result<(), String> {
    let (w, h) = (420usize, 240usize);
    let bars = [70, 96, 88, 132, 120, 168, 190];
    let mut i = egui::ColorImage::filled([w, h], egui::Color32::from_rgb(246, 247, 250));
    for y in 0..h {
        for x in 0..w {
            let k = (x / 58).min(6);
            let bar = x % 58 > 18 && x > 10 && y < 220 && y >= 220 - bars[k];
            if bar {
                i.pixels[y * w + x] = if k == 6 { egui::Color32::from_rgb(230, 120, 60) } else { egui::Color32::from_rgb(92, 134, 214) };
            } else if y == 220 {
                i.pixels[y * w + x] = egui::Color32::from_gray(150);
            }
        }
    }
    std::fs::create_dir_all(to.join("pictures")).map_err(|e| e.to_string())?;
    std::fs::write(to.join("pictures/chart.png"), metalcore::render::png(&i)).map_err(|e| e.to_string())?;
    let mut p = Pen::new("Chart", now, 22 * HOUR + 10 * MINUTE);
    let o = p.add(Kind::Picture, "", WHITE, 0.0, 0.0, &[(0.0, 0.0), (w as f64, 0.0), (w as f64, h as f64), (0.0, h as f64)]);
    (o.closed, o.picture) = (true, Some(Picture::new("pictures/chart.png".into(), w as u32, h as u32)));
    p.ellipse("Best week", RED, (385.0, 120.0), (40.0, 112.0), None);
    p.arrow("", RED, &[(250.0, 30.0), (300.0, 20.0), (340.0, 44.0)]);
    p.save(to)
}
