//! A window over the screen, on a real desktop, where nobody is disturbed: it lies beside all screens. An app asks for it, its
//! panels are opened with a real message of the mouse, and a picture of what is seen is written down.
//!
//! `cargo run -p umodo-desktop --example over -- <picture.png>`

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    windows::main()
}

#[cfg(windows)]
mod windows {
    use egui::Ui;
    use serde_json::Value;
    use std::ptr::null_mut;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use umodo_host::*;
    use umodo_shell::{NoDesk, Shell};
    use windows_sys::Win32::Foundation as F;
    use windows_sys::Win32::Graphics::Gdi as G;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging as W;

    const AT: [i32; 4] = [-7000, 100, -5800, 800];

    struct Draws(u32);

    impl App for Draws {
        fn manifest(&self) -> Manifest {
            let mut m = Manifest::new("draws", "Draws", "pencil", 265.0, "Draws on the screen");
            m.areas.push(AreaKind::new("board", "Board", "pencil", "Where it draws").panel(Panel::at(Edge::Left).with(Division::new(220.0, &["tools"]))));
            m.sections = vec![Section::new("tools", "Tools", "pencil", "What it draws")];
            m.commands = vec![Command::new("undo", "Undo", "undo-2", &["Ctrl+Z"]).area("board").group("Edit")];
            m.tips = vec!["Something to know.".into()];
            m.awake = true;
            m
        }
        fn start(&mut self, cx: &mut Cx) {
            cx.say(Say::Over(Some(Over { kind: "board".into(), at: AT, scale: 1.0, tips: Some(TipsBar::default()), ..Default::default() })));
        }
        fn view(&mut self, ui: &mut Ui, _: &mut Cx, _: &View) {
            if ui.button(format!("Pressed {} times", self.0)).clicked() {
                self.0 += 1;
                println!("pressed");
            }
        }
        fn event(&mut self, _: &mut Cx, name: &str, with: &Value) {
            println!("{name}: {with}");
        }
    }

    fn find(class: &str) -> F::HWND {
        let c: Vec<u16> = class.encode_utf16().chain([0]).collect();
        unsafe { W::FindWindowW(c.as_ptr(), std::ptr::null()) }
    }

    /// What a window shows, as it is put together on the graphics card.
    fn picture(h: F::HWND, to: &str) {
        unsafe {
            let (w, t) = (AT[2] - AT[0], AT[3] - AT[1]);
            let screen = G::GetDC(null_mut());
            let (dc, mut i): (_, G::BITMAPINFO) = (G::CreateCompatibleDC(screen), std::mem::zeroed());
            i.bmiHeader = G::BITMAPINFOHEADER { biSize: size_of::<G::BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -t, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let b = G::CreateDIBSection(dc, &i, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            G::SelectObject(dc, b);
            // 2: also what DirectComposition shows.
            let ok = PrintWindow(h, dc, 2);
            let px = std::slice::from_raw_parts(bits as *const u8, (w * t * 4) as usize);
            println!("picture {ok}, {} of {} pixels have something", px.chunks(4).filter(|p| p[..3].iter().any(|v| *v != 0)).count(), w * t);
            let rgba = px.chunks(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect::<Vec<u8>>();
            let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(to).unwrap()), w as u32, t as u32);
            e.set_color(png::ColorType::Rgba);
            e.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }

    pub fn main() {
        let to = std::env::args().nth(1).unwrap_or("over.png".into());
        let options = umodo_desktop::Options { stays: Some(Box::new(|| true)), ..Default::default() };
        umodo_desktop::run(options, |t| {
            let bell = t.clone();
            let mut s = Shell::new(Hello::default(), Arc::new(move || bell.ring()), Arc::new(NoDesk));
            s.add(Arc::new(NoServices), || Box::new(Draws(0)));
            let t2 = t.clone();
            std::thread::spawn(move || {
                let began = Instant::now();
                t2.with(|s| s.apps.wake());
                while find("UmodoOver").is_null() && began.elapsed() < Duration::from_secs(20) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                println!("there after {:?}", began.elapsed());
                std::thread::sleep(Duration::from_millis(700));
                let (catch, seen) = (find("UmodoOver"), find("UmodoOverSeen"));
                picture(seen, &to);
                let under = |x: i32, y: i32| unsafe {
                    let r = G::CreateRectRgn(0, 0, 0, 0);
                    G::GetWindowRgn(catch, r);
                    let is = G::PtInRegion(r, x, y) != 0;
                    G::DeleteObject(r);
                    is
                };
                let mouse = |msg: u32, x: i32, y: i32| unsafe { W::PostMessageW(catch, msg, 0, ((y << 16) | (x & 0xFFFF)) as isize) };
                let click = |x: i32, y: i32| {
                    // A move as the system sends it would end at once: the real mouse isn't there. The app can say it too.
                    t2.with(move |s| {
                        let w = s.windows[0].id;
                        s.over_input.push((w, vec![egui::Event::PointerMoved(egui::pos2((AT[0] + x) as f32, (AT[1] + y) as f32))]));
                    });
                    std::thread::sleep(Duration::from_millis(120));
                    mouse(W::WM_LBUTTONDOWN, x, y);
                    std::thread::sleep(Duration::from_millis(60));
                    mouse(W::WM_LBUTTONUP, x, y);
                    std::thread::sleep(Duration::from_millis(500));
                };
                println!("in the middle {}, at the left edge {}, on the tips bar {}", under(600, 300), under(3, 340), under(600, 690));
                // The handle of the closed panel at the left.
                click(3, 340);
                println!("after a click on the handle: on the panel {}, beside it {}", under(100, 300), under(600, 300));
                picture(seen, &to.replace(".png", "-open.png"));
                for y in (10..90).step_by(16) {
                    click(60, y);
                }
                picture(seen, &to.replace(".png", "-pressed.png"));
                t2.with(|s| s.over("draws", None));
                std::thread::sleep(Duration::from_millis(300));
                println!("gone: {}", find("UmodoOver").is_null() && find("UmodoOverSeen").is_null());
                t2.quit();
            });
            s
        })
        .unwrap();
    }
}
