//! Gate 2 on Windows: a hotkey through the keyboard hook, a menu at a point
//! that does not take the focus, and the active window. The keys sent here
//! have codes that no keyboard has (vk97 to vk99), so nothing reaches the
//! apps that are open.
#![cfg(windows)]

use std::sync::mpsc;
use std::time::{Duration, Instant};
use umodo_daemon::draw::{self, Item, MenuView};
use umodo_daemon::hotkey::{Key, Trigger};
use umodo_daemon::win::{self, Event, HookMsg, Hooks, Popup, PopupEvent};

#[test]
fn a_hotkey_fires_through_the_keyboard_hook() {
    let (tx, rx) = mpsc::channel::<(String, Instant)>();
    let (ready_tx, ready_rx) = mpsc::channel();
    // The hooks run on a thread of their own with its message loop, as in the daemon.
    let hook_thread = std::thread::spawn(move || {
        let triggers = vec![Trigger::parse("vk97").unwrap(), Trigger::parse("vk98 & vk99").unwrap()];
        let hooks = Hooks::install(triggers, true);
        ready_tx.send((win::thread_id(), hooks.as_ref().err().cloned())).unwrap();
        if hooks.is_err() {
            return;
        }
        win::run(|e| match e {
            Event::Hook(HookMsg::Hotkey(i)) => tx.send((format!("fired {i}"), Instant::now())).is_ok(),
            Event::Hook(HookMsg::SendKeys) => {
                let keys = win::take_sends();
                win::send_keys(&keys, true);
                tx.send((format!("sent {keys:?}"), Instant::now())).is_ok()
            }
            _ => true,
        });
        drop(hooks);
    });
    let (thread, error) = ready_rx.recv().unwrap();
    assert_eq!(error, None, "the hooks are installed");
    let key = |k: u16, down: bool| (Key(k), down);
    let next = || rx.recv_timeout(Duration::from_secs(2)).map(|(s, at)| (s, at)).expect("the hook answers");

    let sent = Instant::now();
    if win::send_keys(&[key(0x97, true), key(0x97, false)], false) == 0 {
        eprintln!("the system takes no sent keys now (a locked screen?): skipped");
        win::quit(thread);
        hook_thread.join().unwrap();
        return;
    }
    let (what, at) = next();
    assert_eq!(what, "fired 0");
    eprintln!("from the key sent to the loop of the daemon: {} µs", (at - sent).as_micros());

    // A combination: the prefix held while the other key is pressed.
    win::send_keys(&[key(0x98, true), key(0x99, true), key(0x99, false), key(0x98, false)], false);
    assert_eq!(next().0, "fired 1");
    // The prefix alone does its own job: it is sent again when let go.
    win::send_keys(&[key(0x98, true), key(0x98, false)], false);
    assert_eq!(next().0, "sent [(Key(152), true), (Key(152), false)]");

    win::quit(thread);
    hook_thread.join().unwrap();
}

#[test]
fn the_menu_shows_at_a_point_without_taking_the_focus() {
    win::dpi_aware();
    let before = win::foreground();
    let point = (240, 200);
    let item = |key: char, label: &str| Item { key, label: label.into(), enabled: true };
    let view = MenuView {
        title: "Gate 2".into(),
        subtitle: "a menu that leaves the focus where it is".into(),
        items: vec![item('a', "Window title in capitals"), item('s', "Type today's date here"), item('d', "About this window")],
        mark: Some(0),
        hover: None,
        note: Some("→ UMODO".into()),
        scale: win::scale_at(point),
    };
    let t0 = Instant::now();
    let pic = draw::menu(&view, &draw::Style::builtin());
    let drawn = t0.elapsed();
    let mut popup = Popup::new().unwrap();
    popup.show(&pic, win::place(&pic, point));
    let shown = t0.elapsed();
    eprintln!("menu drawn in {:.1} ms, on screen in {:.1} ms", drawn.as_secs_f64() * 1e3, shown.as_secs_f64() * 1e3);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("24-gate2-menu.png"), pic.png().expect("the picture encodes")).unwrap();

    assert!(popup.visible());
    let ex = popup.ex_style();
    let (noactivate, topmost, layered) = (0x0800_0000, 0x8, 0x8_0000);
    assert!(ex & noactivate != 0 && ex & topmost != 0 && ex & layered != 0, "extended style {ex:#x}");
    assert_eq!(win::foreground(), before, "showing the menu leaves the focus where it was");
    assert!(shown < Duration::from_millis(250), "the menu shows within a few frames");

    // A click on the second item, delivered as the system would deliver it.
    let [x, y, w, h] = pic.items[1];
    popup.post_click((x + w / 2.0) as i32, (y + h / 2.0) as i32);
    let mut chosen = None;
    win::pump(Duration::from_secs(2), |e| {
        if let Event::Popup(PopupEvent::Choose(i)) = e {
            chosen = Some(i);
            return false;
        }
        true
    });
    assert_eq!(chosen, Some(1));
    assert_eq!(win::foreground(), before, "clicking the menu leaves the focus where it was");

    // The details of a window, as they are read for the active one.
    let info = win::window_info(popup.hwnd()).unwrap();
    assert_eq!(info.class, "UmodoMenu");
    assert_eq!(info.pid, std::process::id());
    assert!(info.exe.as_deref().is_some_and(|e| e.ends_with(".exe")), "{:?}", info.exe);
    popup.hide();
    assert!(!popup.visible());
}

#[test]
fn the_active_window_is_read() {
    match win::active_window() {
        Some(w) => {
            assert!(w.pid != 0);
            assert!(w.rect[2] >= w.rect[0] && w.rect[3] >= w.rect[1]);
            eprintln!("the active window: {:?} of {:?} ({})", w.title, w.exe, w.class);
        }
        None => eprintln!("no window is active now (a locked screen?)"),
    }
}
