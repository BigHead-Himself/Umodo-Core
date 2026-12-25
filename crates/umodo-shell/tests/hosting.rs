//! Stages B and G: an app on a thread and an app as a separate program draw
//! through the hand-over and take input; an app that ends leaves its last
//! picture and the shell running.

mod common;
use common::*;
use umodo_layout::Command;
use umodo_shell::Act;

#[test]
fn an_app_on_a_thread_draws_and_takes_clicks() {
    let mut shell = shell();
    // The starter layout has Notes as a tab behind Hotkeys: bring it to the front.
    let (tab, notes) = find_app(&shell, "notes");
    shell.perform(Act::Cmd(Command::TabActivate { tab }));
    let mut h = harness(shell);
    wait_until(&mut h, "Notes has drawn", |s| s.hosts.status(notes).is_some_and(|st| st.has_picture));
    h.step();
    shot(&mut h, "02-notes-on-a-thread");

    // The first thing in the document view is the "Count" button. The app
    // answers while the frame of the click waits for it (up to 50 ms here, for
    // slow test machines; 4 ms in use), so the answer shows in that frame.
    h.state_mut().hosts.wait = std::time::Duration::from_millis(50);
    let content = content_of(h.state(), "document");
    let frames = h.state().hosts.status(notes).expect("Notes is hosted").frames;
    click(&mut h, content.x + 40.0, content.y + 20.0);
    let status = h.state().hosts.status(notes).expect("Notes is hosted");
    assert!(status.notes.iter().any(|n| n == "count=1"), "the click reached the app within its frame: {:?}", status.notes);
    assert!(status.frames > frames, "and the app's new picture came back within it");
    // That picture shows the button pressed; the count it shows comes with the
    // app's next picture, as in any egui app.
    let shown = status.frames;
    wait_until(&mut h, "the app has drawn the new count", |s| s.hosts.status(notes).is_some_and(|st| st.frames > shown));
    h.step();
    println!("Notes on a thread: drew in {} µs, answered input in {:?}", status.draw_micros, status.latency);
    shot(&mut h, "03-notes-after-a-click");
}

#[test]
fn an_app_that_ends_leaves_its_picture_and_the_shell_running() {
    let mut shell = shell();
    let area = shell.session.ws.focus.expect("something is focused").area;
    shell.perform(Act::Cmd(Command::AppOpen { app: "tracker".into(), area, tab: None }));
    let (_, tracker) = find_app(&shell, "tracker");
    let mut h = harness(shell);
    wait_until(&mut h, "Tracker has drawn or failed to start", |s| s.hosts.status(tracker).is_some_and(|st| st.has_picture || !st.running));
    let status = h.state().hosts.status(tracker).expect("Tracker is hosted");
    assert!(status.running, "Tracker did not start: {:?}", status.why);
    let before = status.frames;
    wait_until(&mut h, "Tracker has drawn again on its own", |s| s.hosts.status(tracker).is_some_and(|st| st.frames > before + 2));
    shot(&mut h, "04-tracker-as-a-program");

    // End the program from outside, as Task Manager would.
    assert!(h.state_mut().hosts.kill(tracker));
    wait_until(&mut h, "the shell noticed", |s| s.hosts.status(tracker).is_some_and(|st| !st.running));
    let status = h.state().hosts.status(tracker).expect("Tracker is still listed");
    assert!(status.has_picture, "the last picture is kept");
    println!("Tracker as a program: {} drawings, {} bytes received; then {}", status.frames, status.bytes, status.why.unwrap_or_default());
    h.step();
    shot(&mut h, "05-tracker-ended");

    // A click on the stopped app starts it again.
    let content = content_of(h.state(), "timeline");
    click(&mut h, content.x + content.w / 2.0, content.y + content.h / 2.0);
    wait_until(&mut h, "Tracker runs again", |s| s.hosts.status(tracker).is_some_and(|st| st.running && st.has_picture));
}

/// A box that is asleep shows its last picture, and a click wakes its app. If
/// that is quick, the click can be kept and handed on, so that even such a box
/// answers the first click.
#[test]
fn a_click_wakes_an_app_soon() {
    let mut shell = shell();
    let area = shell.session.ws.focus.expect("something is focused").area;
    shell.perform(Act::Cmd(Command::AppOpen { app: "tracker".into(), area, tab: None }));
    let (_, tracker) = find_app(&shell, "tracker");
    let mut h = harness(shell);
    let mut took = Vec::new();
    for _ in 0..8 {
        wait_until(&mut h, "Tracker has drawn", |s| s.hosts.status(tracker).is_some_and(|st| st.running && st.has_picture));
        assert!(h.state_mut().hosts.kill(tracker));
        wait_until(&mut h, "the shell noticed", |s| s.hosts.status(tracker).is_some_and(|st| !st.running));
        let content = content_of(h.state(), "timeline");
        let t = std::time::Instant::now();
        click(&mut h, content.x + content.w / 2.0, content.y + content.h / 2.0);
        while !h.state().hosts.status(tracker).is_some_and(|st| st.running && st.has_picture) {
            assert!(t.elapsed().as_secs() < 10, "it never drew again");
            std::thread::sleep(std::time::Duration::from_millis(1));
            h.step();
        }
        took.push(t.elapsed().as_millis());
    }
    took.sort();
    println!("From the click on a sleeping app to its first new picture, ms: {took:?}");
}
