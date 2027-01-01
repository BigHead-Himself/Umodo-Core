//! Pictures of menus, without a window: `menus <folder> [names or files…]`. A file takes the place of the menu with its name.

use egui::{Color32, ColorImage};
use serde_json::Map;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use umodo_core::menus::Ask;
use umodo_core::menus::front::{Front, Happened, Overlay, Stand};
use umodo_core::sys::{Clip, Screen, Sys, Window};
use umodo_core::{Core, Home};
use umodo_host::Manifest;

struct Fake;

impl Sys for Fake {
    fn windows(&self) -> Vec<Window> {
        let w = |id, title: &str, path: &str| Window { id, title: title.into(), app: path.rsplit('/').next().unwrap().into(), path: path.into(), ..Default::default() };
        vec![w(1, "Trip to Lisbon - Page", "C:/Windows/explorer.exe"), w(2, "budget-2026.xlsx - Excel", "C:/Windows/System32/notepad.exe"), w(3, "untitled.blend - Blender 5.2", "C:/Windows/System32/mspaint.exe"), w(4, "A window whose title is so long that it can't be shown as a whole in a menu", "C:/Windows/System32/cmd.exe"), w(5, "Something else", "C:/Windows/System32/charmap.exe"), w(6, "Letter - Notepad", "C:/Windows/System32/notepad.exe"), w(7, "Kiln plan - Paint", "C:/Windows/System32/mspaint.exe"), w(8, "Recipes - Obsidian", "C:/Windows/System32/write.exe"), w(9, "Shop - Browser", "C:/Windows/explorer.exe"), w(10, "Mail", "C:/Windows/System32/charmap.exe"), w(11, "Calculator", "C:/Windows/System32/calc.exe"), w(12, "Photos of June", "C:/Windows/explorer.exe"), w(13, "Radio", "C:/Windows/System32/notepad.exe"), w(14, "Terminal", "C:/Windows/System32/cmd.exe")]
    }
    fn shortcuts(&self, folder: &std::path::Path) {
        umodo_core::os::sys().shortcuts(folder)
    }
    fn icon(&self, path: &std::path::Path, size: u32) -> Option<ColorImage> {
        umodo_core::os::sys().icon(path, size)
    }
    fn mouse(&self) -> (i32, i32) {
        (900, 500)
    }
    fn screen(&self, _: (i32, i32)) -> Screen {
        Screen { work: [0, 0, 1920, 1040], whole: [0, 0, 1920, 1080], scale: 1.5 }
    }
}

type Shots = Arc<Mutex<Vec<(isize, ColorImage, (i32, i32))>>>;
struct Paper(isize, Shots);
impl Overlay for Paper {
    fn show(&mut self, img: &ColorImage, at: (i32, i32)) {
        let mut l = self.1.lock().unwrap();
        l.retain(|x| x.0 != self.0);
        l.push((self.0, img.clone(), at));
    }
    fn hide(&mut self) {
        self.1.lock().unwrap().retain(|x| x.0 != self.0);
    }
    fn id(&self) -> isize {
        self.0
    }
}
struct Table(isize, Shots);
impl Stand for Table {
    fn overlay(&mut self) -> Result<Box<dyn Overlay>, String> {
        self.0 += 1;
        Ok(Box::new(Paper(self.0, self.1.clone())))
    }
    fn behind(&mut self, r: [i32; 4]) -> Option<ColorImage> {
        let [w, h] = [(r[2] - r[0]) as usize, (r[3] - r[1]) as usize];
        Some(ColorImage::new([w, h], (0..w * h).map(|i| if (i % w / 90 + i / w / 60) % 2 == 0 { Color32::from_rgb(230, 236, 245) } else { Color32::from_rgb(90, 130, 190) }).collect()))
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let to = PathBuf::from(a.next().expect("a folder for the pictures"));
    let mut only: Vec<String> = a.collect();
    std::fs::create_dir_all(&to).unwrap();
    let home = std::env::temp_dir().join(format!("umodo-menus-{}", std::process::id()));
    // Nobody's own files are in the pictures.
    let person = home.join("person");
    for f in &mut only {
        if let Some(n) = std::path::Path::new(f.as_str()).file_stem().filter(|_| f.ends_with(".umenu")).map(|n| n.to_string_lossy().into_owned()) {
            let own = home.join("your-stuff/assets/menus");
            std::fs::create_dir_all(&own).unwrap();
            std::fs::copy(&f, own.join(format!("{n}.umenu"))).unwrap();
            *f = n;
        }
    }
    for f in ["Downloads/Pictures", "Downloads/Old", "vaults/Garden", "vaults/Recipes", "roaming/obsidian"] {
        std::fs::create_dir_all(person.join(f)).unwrap();
    }
    for f in ["invoice.pdf", "photo of the sea.png", "notes.txt", "setup.exe", "table.xlsx", "song.mp3", "archive.zip"] {
        std::fs::write(person.join("Downloads").join(f), f.repeat(300)).unwrap();
    }
    let v = |n: &str| person.join("vaults").join(n).to_string_lossy().into_owned();
    std::fs::write(person.join("roaming/obsidian/obsidian.json"), serde_json::json!({"vaults": {"a": {"path": v("Garden"), "ts": 2, "open": true}, "b": {"path": v("Recipes"), "ts": 1}}}).to_string()).unwrap();
    unsafe {
        std::env::set_var("USERPROFILE", &person);
        std::env::set_var("APPDATA", person.join("roaming"));
    }
    let apps = [("idex", "Idex", "notebook-text", 265.0), ("explorer", "Explorer", "folder-search", 205.0), ("drawdoo", "Drawdoo", "pencil", 20.0), ("settings", "Settings", "settings", 220.0), ("menus", "Menus", "square-menu", 160.0), ("tracker", "Tracker", "activity", 340.0)].map(|(n, t, i, h)| Manifest::new(n, t, i, h, "An app of Umodo"));
    let core = Core::open(Home::open(&home).unwrap(), Arc::new(Fake), apps.to_vec()).share();
    core.clips.add(&Clip::text("https://example.org/a/page"), "chrome.exe", core.now().at - 60_000_000);
    core.clips.add(&Clip::text("#6ee7c5"), "Photoshop.exe", core.now().at - 9_000_000);
    core.clips.add(&Clip { picture: Some(Arc::new(ColorImage::new([160, 90], (0..160 * 90).map(|i| Color32::from_rgb((i % 160) as u8, (i / 160 * 2) as u8, 160)).collect()))), ..Default::default() }, "blender.exe", core.now().at - 5_000_000);
    core.clips.add(&Clip::text("The first line of a text that somebody copied,\nthe second one,\nand a third."), "notepad.exe", core.now().at);
    let shots: Shots = Default::default();
    let mut f = Front::new(core.clone(), Box::new(Table(0, shots.clone())));
    let mut l: Vec<String> = core.menus.all.read().unwrap().iter().map(|m| m.name.clone()).collect();
    l.retain(|n| only.is_empty() || only.contains(n));
    for n in l {
        let start = std::time::Instant::now();
        f.ask(Ask::Show { name: n.clone(), with: Map::new() });
        let took = start.elapsed();
        std::thread::sleep(std::time::Duration::from_millis(600));
        // The mouse rests on it, somewhat off its center.
        let s = shots.lock().unwrap().last().map(|s| (s.0, s.1.size));
        let Some((id, size)) = s else { println!("{n}: nothing"); continue };
        f.ask(Ask::Again);
        f.happened(id, Happened::Move(size[0] as f32 * 0.5 + 100.0, size[1] as f32 * 0.42));
        let again = std::time::Instant::now();
        f.draw_due();
        println!("{n}: there after {took:?}, drawn again in {:?}, {size:?}", again.elapsed());
        for (_, img, _) in shots.lock().unwrap().iter() {
            let back = Color32::from_rgb(58, 66, 82);
            let px = img.pixels.iter().map(|p| { let a = 255 - p.a() as u32; let m = |v: u8, b: u8| (v as u32 + b as u32 * a / 255).min(255) as u8; Color32::from_rgb(m(p.r(), back.r()), m(p.g(), back.g()), m(p.b(), back.b())) }).collect();
            std::fs::write(to.join(format!("{n}.png")), metalcore::render::png(&ColorImage::new(img.size, px))).unwrap();
        }
        f.ask(Ask::Close);
    }
    f.ask(Ask::End);
    let _ = std::fs::remove_dir_all(home);
}
