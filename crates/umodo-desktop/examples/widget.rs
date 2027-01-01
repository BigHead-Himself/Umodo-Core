//! An area that is shown over the screen itself and can be dragged, and a line over the windows of all programs, on a real desktop
//! where nobody is disturbed: they lie beside all screens, and only the windows of this try get messages of a mouse.
//!
//! `cargo run -p umodo-desktop --example widget -- <folder for pictures>`

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    windows::main()
}

#[cfg(windows)]
mod windows {
    use egui::{Sense, Ui, vec2};
    use serde_json::{Value, json};
    use std::ptr::null_mut;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use umodo_host::*;
    use umodo_shell::{Desk, Shell};
    use windows_sys::Win32::Foundation as F;
    use windows_sys::Win32::Graphics::Gdi as G;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging as W;

    const AT: [i32; 4] = [-7000, 100, -6700, 220];
    const TAKES: [i32; 4] = [-7000, 100, -6888, 136];

    /// A screen beside all screens, with the mouse on it.
    struct Aside;
    impl Desk for Aside {
        fn mouse(&self) -> Option<((i32, i32), [i32; 4], f32)> {
            Some(((-7400, 500), [-8000, 0, -6400, 900], 1.0))
        }
    }

    struct Small(u32);

    impl App for Small {
        fn manifest(&self) -> Manifest {
            let mut m = Manifest::new("small", "Small", "mic", 265.0, "Is small");
            m.areas.push(AreaKind::new("widget", "Widget", "mic", "").hidden());
            m.awake = true;
            m
        }
        fn start(&mut self, cx: &mut Cx) {
            let _ = cx.call("in-recordings", json!({"on": false}));
            cx.say(Say::Over(Some(Over { kind: "widget".into(), at: AT, scale: 1.0, shows: true, moves: true, takes: vec![TAKES], ..Default::default() })));
        }
        fn view(&mut self, ui: &mut Ui, _: &mut Cx, _: &View) {
            let (r, got) = ui.allocate_exact_size(vec2(112.0, 36.0), Sense::click());
            ui.painter().rect_filled(r, 10.0, egui::Color32::from_rgb(40, 90, 70));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("clicked {}", self.0), egui::FontId::proportional(14.0), egui::Color32::WHITE);
            if got.clicked() {
                self.0 += 1;
                println!("clicked");
            }
        }
        fn event(&mut self, _: &mut Cx, name: &str, with: &Value) {
            println!("{name}: {with}");
        }
    }

    fn all(class: &str) -> Vec<F::HWND> {
        let c: Vec<u16> = class.encode_utf16().chain([0]).collect();
        let mut l = vec![];
        let mut h = null_mut();
        loop {
            h = unsafe { W::FindWindowExW(null_mut(), h, c.as_ptr(), std::ptr::null()) };
            if h.is_null() {
                return l;
            }
            let mut p = 0;
            unsafe { W::GetWindowThreadProcessId(h, &mut p) };
            if p == std::process::id() {
                l.push(h);
            }
        }
    }

    fn at(h: F::HWND) -> [i32; 4] {
        let mut r = F::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { W::GetWindowRect(h, &mut r) };
        [r.left, r.top, r.right, r.bottom]
    }

    /// What a window shows, as it is put together on the graphics card.
    fn picture(h: F::HWND, to: &str) {
        unsafe {
            let r = at(h);
            let (w, t) = (r[2] - r[0], r[3] - r[1]);
            let screen = G::GetDC(null_mut());
            let (dc, mut i): (_, G::BITMAPINFO) = (G::CreateCompatibleDC(screen), std::mem::zeroed());
            i.bmiHeader = G::BITMAPINFOHEADER { biSize: size_of::<G::BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -t, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let b = G::CreateDIBSection(dc, &i, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            G::SelectObject(dc, b);
            let ok = PrintWindow(h, dc, 2);
            let px = std::slice::from_raw_parts(bits as *const u8, (w * t * 4) as usize);
            println!("picture {to}: {ok}, {w} x {t}, {} pixels have something", px.chunks(4).filter(|p| p[..3].iter().any(|v| *v != 0)).count());
            let rgba = px.chunks(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect::<Vec<u8>>();
            let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(to).unwrap()), w as u32, t as u32);
            e.set_color(png::ColorType::Rgba);
            e.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }

    pub fn main() {
        let to = std::env::args().nth(1).unwrap_or(".".into());
        let options = umodo_desktop::Options { stays: Some(Box::new(|| true)), ..Default::default() };
        umodo_desktop::run(options, |t| {
            let bell = t.clone();
            let mut s = Shell::new(Hello::default(), Arc::new(move || bell.ring()), Arc::new(Aside));
            s.add(Arc::new(NoServices), || Box::new(Small(0)));
            let t2 = t.clone();
            std::thread::spawn(move || {
                let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
                let began = Instant::now();
                t2.with(|s| s.apps.wake());
                while all("UmodoOver").is_empty() && began.elapsed() < Duration::from_secs(20) {
                    wait(5);
                }
                wait(600);
                let (catch, seen) = (all("UmodoOver")[0], all("UmodoOverSeen")[0]);
                picture(seen, &format!("{to}/widget.png"));
                let mouse = |msg: u32, x: i32, y: i32| unsafe { W::PostMessageW(catch, msg, 0, ((y << 16) | (x & 0xFFFF)) as isize) };
                let hover = |x: i32, y: i32| {
                    t2.with(move |s| {
                        let w = s.windows[0].id;
                        s.over_input.push((w, vec![egui::Event::PointerMoved(egui::pos2((AT[0] + x) as f32, (AT[1] + y) as f32))]));
                    });
                    wait(100);
                };
                hover(50, 18);
                mouse(W::WM_LBUTTONDOWN, 50, 18);
                wait(50);
                mouse(W::WM_LBUTTONUP, 50, 18);
                wait(300);
                println!("after a click it is at {:?}", at(catch));
                // Dragged by 60 and 40, in steps. Each place is told as it is on the window, which has come along by then.
                mouse(W::WM_LBUTTONDOWN, 50, 18);
                wait(30);
                for _ in 0..6 {
                    mouse(W::WM_MOUSEMOVE, 60, 25);
                    wait(30);
                }
                mouse(W::WM_LBUTTONUP, 50, 18);
                wait(300);
                println!("dragged to {:?}, and what is seen to {:?}", at(catch), at(seen));
                picture(seen, &format!("{to}/widget-dragged.png"));
                let began = Instant::now();
                t2.with(|s| {
                    s.note("small", Note { icon: "mic".into(), text: "This is said beside the mouse".into(), seconds: Some(1.5), ..Default::default() });
                    s.note("small", Note { name: "corner".into(), icon: "bot".into(), text: "And this in the corner, for as long as it is so. It is a longer one, which doesn't fit into one line.".into(), corner: true, ..Default::default() });
                });
                while all("UmodoOverSeen").iter().filter(|h| unsafe { W::IsWindowVisible(**h) } != 0).count() < 3 && began.elapsed() < Duration::from_secs(5) {
                    wait(2);
                }
                println!("the lines are there after {:?}", began.elapsed());
                wait(200);
                for (n, h) in all("UmodoOverSeen").into_iter().filter(|h| *h != seen).enumerate() {
                    println!("line {n} at {:?}", at(h));
                    picture(h, &format!("{to}/line-{n}.png"));
                }
                wait(1600);
                println!("{} lines are left", all("UmodoOverSeen").len() - 1);
                t2.with(|s| {
                    s.note("small", Note { name: "corner".into(), ..Default::default() });
                    s.over("small", None);
                });
                wait(300);
                println!("all gone: {}", all("UmodoOver").is_empty() && all("UmodoOverSeen").is_empty());
                t2.quit();
            });
            s
        })
        .unwrap();
    }
}
