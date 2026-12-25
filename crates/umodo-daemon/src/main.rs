//! The daemon of Gates 2 and 3, to try by hand. Press CapsLock & Space (or
//! Ctrl+Alt+Space) anywhere: a menu opens at the pointer without taking the
//! focus from the window you are in. Its items run doos with an input and an
//! output, type a doo's output into that window, and show what the daemon
//! read about it.

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("The daemon is built for Windows and Linux so far.");
}

#[cfg(any(windows, target_os = "linux"))]
fn main() {
    // The keyboard helper is the same program, run by the system's administrator.
    #[cfg(target_os = "linux")]
    if let Some(socket) = std::env::args().skip_while(|a| a != "--keys").nth(1) {
        if let Err(e) = umodo_daemon::linux::keys::run(&socket) {
            eprintln!("keyboard helper: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = app::main() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(any(windows, target_os = "linux"))]
mod app {
    use serde_json::{Map, Value};
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use umodo_daemon::doo::Doo;
    use umodo_daemon::draw::{self, Item, MenuView, Style};
    use umodo_daemon::hotkey::{Key, Trigger};
    use umodo_daemon::os::{self, Event, HookMsg, Hooks, Popup, PopupEvent, WindowInfo};

    const ITEMS: [(char, &str); 4] = [('a', "Window title in capitals"), ('s', "Type today's date here"), ('d', "About this window"), ('q', "Quit the daemon")];

    const HELP: &str = "umodo-daemon [--hotkey \"Ctrl+Alt+Space\"]...

Opens a menu at the pointer when the hotkey is pressed, without taking the
focus from the window you are in. Hotkeys are chords (\"Ctrl+Alt+Space\",
\"Win+F2\") or combinations (\"CapsLock & Space\": CapsLock pressed alone
still switches capitals). Without --hotkey: CapsLock & Space, Ctrl+Alt+Space.

In the menu: the letter of an item, or Up, Down, Tab and Enter or Space;
Esc or a click elsewhere closes it.";

    /// A doo that has finished, for the loop.
    struct Done {
        item: usize,
        result: Result<String, String>,
        took: Duration,
    }

    struct App {
        style: Style,
        popup: Popup,
        view: MenuView,
        at: (i32, i32),
        open: bool,
        /// The window that was active when the menu opened. It still is: the
        /// menu never takes the focus.
        target: Option<WindowInfo>,
        /// The doo of each item, if it has one.
        doos: Vec<Option<Doo>>,
        tx: mpsc::Sender<Done>,
        rx: mpsc::Receiver<Done>,
        thread: u32,
    }

    pub fn main() -> Result<(), String> {
        os::dpi_aware();
        let mut keys: Vec<String> = Vec::new();
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--hotkey" => keys.push(args.next().ok_or("--hotkey needs a value, as \"Ctrl+Alt+Space\"")?),
                "--help" | "-h" => {
                    println!("{HELP}");
                    return Ok(());
                }
                other => return Err(format!("unknown argument: {other}\n\n{HELP}")),
            }
        }
        if keys.is_empty() {
            keys = vec!["CapsLock & Space".into(), "Ctrl+Alt+Space".into()];
        }
        let triggers = keys.iter().map(|k| Trigger::parse(k)).collect::<Result<Vec<_>, _>>()?;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../doos");
        let load = |name: &str| match Doo::load(dir.join(name)) {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("{e}");
                None
            }
        };
        let doos = vec![load("upper.py"), load("today.py"), None, None];
        let hooks = Hooks::install(triggers, false)?;
        let (tx, rx) = mpsc::channel();
        let mut app = App { style: Style::builtin(), popup: Popup::new()?, view: MenuView::default(), at: (0, 0), open: false, target: None, doos, tx, rx, thread: os::thread_id() };
        println!("Umodo daemon. Press {} anywhere for the menu.", keys.join(" or "));
        println!("Esc closes the menu. Q in the menu, or Ctrl+C here, ends the daemon.");
        // Scripts that try the daemon post its messages to this thread (tools/daemon-try.ps1).
        println!("thread {}", app.thread);
        os::run(|e| app.handle(e));
        drop(hooks);
        Ok(())
    }

    fn menu_keys() -> Vec<Key> {
        ITEMS.iter().filter_map(|(k, _)| Key::of_char(*k)).chain([Key::UP, Key::DOWN, Key::TAB, Key::ENTER, Key::SPACE, Key::ESC]).collect()
    }

    impl App {
        /// One event of the loop; false ends the daemon.
        fn handle(&mut self, e: Event) -> bool {
            match e {
                Event::Hook(HookMsg::Hotkey(_)) => {
                    if self.open {
                        self.close();
                    } else {
                        self.open_menu();
                    }
                }
                Event::Hook(HookMsg::MenuKey { key, shift, repeat }) => return self.key(key, shift, repeat),
                Event::Hook(HookMsg::MenuClose) => self.close(),
                Event::Hook(HookMsg::SendKeys) => {
                    os::send_keys(&os::take_sends(), true);
                }
                Event::Hook(HookMsg::Wake) => self.finished(),
                Event::Popup(PopupEvent::Hover(h)) => {
                    self.view.hover = h;
                    self.draw();
                }
                Event::Popup(PopupEvent::Choose(i)) => return self.choose(i),
            }
            true
        }

        fn open_menu(&mut self) {
            let target = os::active_window();
            let pointer = os::cursor();
            let (title, subtitle) = match &target {
                Some(w) => {
                    let title = if w.title.is_empty() { "(a window without a title)".to_string() } else { w.title.clone() };
                    (title, format!("{} · process {}", w.exe.as_deref().unwrap_or("?"), w.pid))
                }
                None => ("No window is active".to_string(), String::new()),
            };
            let items = ITEMS.iter().map(|(k, l)| Item { key: *k, label: l.to_string(), enabled: true }).collect();
            self.view = MenuView { title, subtitle, items, mark: Some(0), hover: None, note: None, scale: os::scale_at(pointer) };
            self.target = target;
            let pic = draw::menu(&self.view, &self.style);
            self.at = os::place(&pic, pointer);
            self.open = true;
            self.popup.show(&pic, self.at);
            os::menu_opened(menu_keys(), self.popup.rect());
            if let Some(t) = os::fired_at() {
                println!("menu on screen {:.1} ms after the key", t.elapsed().as_secs_f64() * 1000.0);
            }
        }

        fn draw(&mut self) {
            if self.open {
                let pic = draw::menu(&self.view, &self.style);
                self.popup.show(&pic, self.at);
                // A note can make the menu larger: the hook learns where it is now.
                os::menu_opened(menu_keys(), self.popup.rect());
            }
        }

        fn close(&mut self) {
            if self.open {
                self.open = false;
                self.popup.hide();
                os::menu_closed();
            }
        }

        fn key(&mut self, key: Key, shift: bool, repeat: bool) -> bool {
            let n = self.view.items.len();
            let mark = self.view.mark.unwrap_or(0);
            let step = |forward: bool| if forward { (mark + 1) % n } else { (mark + n - 1) % n };
            match key {
                Key::ESC => self.close(),
                Key::UP | Key::DOWN | Key::TAB => {
                    self.view.mark = Some(step(key == Key::DOWN || (key == Key::TAB && !shift)));
                    self.draw();
                }
                Key::ENTER | Key::SPACE if !repeat => return self.choose(mark),
                k if !repeat => {
                    if let Some(i) = ITEMS.iter().position(|(c, _)| Key::of_char(*c) == Some(k)) {
                        return self.choose(i);
                    }
                }
                _ => {}
            }
            true
        }

        fn choose(&mut self, item: usize) -> bool {
            self.view.mark = Some(item);
            match item {
                // The title in capitals, shown in the menu.
                0 => {
                    let title = self.target.as_ref().map(|w| w.title.clone()).unwrap_or_default();
                    self.view.note = Some("Running the doo…".into());
                    self.draw();
                    self.start(item, "text", title);
                }
                // The date, typed into the window that is still active.
                1 => {
                    self.close();
                    self.start(item, "format", "%Y-%m-%d".into());
                }
                2 => {
                    let note = match &self.target {
                        Some(w) => format!("{} · class {} · {} × {}", w.path.as_deref().unwrap_or("?"), w.class, w.rect[2] - w.rect[0], w.rect[3] - w.rect[1]),
                        None => "No window is active".into(),
                    };
                    println!("{note}");
                    self.view.note = Some(note);
                    self.draw();
                }
                3 => {
                    self.close();
                    return false;
                }
                _ => {}
            }
            true
        }

        /// Runs the doo of an item on a thread of its own, with one input.
        fn start(&mut self, item: usize, input: &str, value: String) {
            let Some(doo) = self.doos.get(item).cloned().flatten() else {
                self.view.note = Some("This item's doo is missing".into());
                self.draw();
                return;
            };
            let (tx, thread) = (self.tx.clone(), self.thread);
            let mut inputs = Map::new();
            inputs.insert(input.to_string(), Value::String(value));
            std::thread::spawn(move || {
                let t = Instant::now();
                let result = doo.run(&inputs, Duration::from_secs(10)).map_err(|e| e.to_string()).map(|out| out.get("text").and_then(Value::as_str).unwrap_or("").to_string());
                let _ = tx.send(Done { item, result, took: t.elapsed() });
                os::wake(thread);
            });
        }

        fn finished(&mut self) {
            while let Ok(d) = self.rx.try_recv() {
                println!("the doo of \"{}\" took {} ms: {:?}", ITEMS[d.item].1, d.took.as_millis(), d.result);
                match (d.item, d.result) {
                    (0, Ok(text)) => {
                        self.view.note = Some(format!("→ {text}"));
                        self.draw();
                    }
                    (1, Ok(text)) => {
                        os::send_text(&text);
                    }
                    (_, Err(e)) => {
                        if self.open {
                            self.view.note = Some(e);
                            self.draw();
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
