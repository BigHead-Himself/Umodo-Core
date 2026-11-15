//! Stages B and G: an app on a thread and an app as a separate program draw
//! through the hand-over and take input; an app that ends leaves its last
//! picture and the shell running.

mod common;
use common::*;
use umodo_layout::{Command, InstanceId, Rect, TabId, plan_window};
use umodo_shell::{Act, Shell};

/// The app tab and the instance of the first open app with this id.
fn find_app(shell: &Shell, app: &str) -> (TabId, InstanceId) {
    let ws = &shell.session.ws;
    ws.areas
        .values()
        .flat_map(|a| a.stack.tabs.iter())
        .find_map(|t| {
            let frame = t.frame?;
            (ws.app_of_frame(frame) == Some(app)).then(|| (t.id, ws.instance_of_frame(frame).expect("a frame has an instance")))
        })
        .unwrap_or_else(|| panic!("the app {app} is not open"))
}

/// The rectangle that the first view of this kind fills.
fn content_of(shell: &Shell, kind: &str) -> Rect {
    let ws = &shell.session.ws;
    let plan = plan_window(ws, &ws.windows[0], Rect::new(0.0, 0.0, SIZE[0], SIZE[1]), &shell.theme.metrics);
    plan.areas
        .iter()
        .flat_map(|a| a.frame.iter().flat_map(|f| f.iares.iter()))
        .find(|i| ws.iares[&i.iare].stack.get(i.tab).is_some_and(|t| t.kind.as_deref() == Some(kind)))
        .map(|i| i.content)
        .unwrap_or_else(|| panic!("no view of kind {kind} is shown"))
}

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

    // The first thing in the document view is the "Count" button.
    let content = content_of(h.state(), "document");
    click(&mut h, content.x + 40.0, content.y + 20.0);
    wait_until(&mut h, "the click reached the app", |s| s.hosts.status(notes).is_some_and(|st| st.notes.iter().any(|n| n == "count=1")));
    let status = h.state().hosts.status(notes).expect("Notes is hosted");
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
