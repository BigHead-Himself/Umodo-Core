//! What the loop gets, whichever system it runs on.

use crate::hotkey::{Heard, Key};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowInfo {
    /// Windows' handle of the window; 0 on other systems.
    pub hwnd: isize,
    pub title: String,
    pub class: String,
    pub pid: u32,
    /// The program's file name, as "notepad.exe", and its full path.
    pub exe: Option<String>,
    pub path: Option<String>,
    /// Left, top, right, bottom on the screen.
    pub rect: [i32; 4],
}

/// What the hooks hand to the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookMsg {
    /// A hotkey fired, by its place in the list given to `Hooks::install`.
    Hotkey(usize),
    /// A key meant for the open menu. `repeat`: the key is held down.
    MenuKey { key: Key, shift: bool, repeat: bool },
    /// The menu should close: a click outside it, or a key it does not use.
    MenuClose,
    /// Keys are waiting to be sent: take them with `take_sends`.
    SendKeys,
    /// Another thread woke the loop.
    Wake,
}

impl From<Heard> for HookMsg {
    fn from(h: Heard) -> HookMsg {
        match h {
            Heard::Hotkey(i) => HookMsg::Hotkey(i),
            Heard::MenuKey { key, shift, repeat } => HookMsg::MenuKey { key, shift, repeat },
            Heard::MenuClose => HookMsg::MenuClose,
        }
    }
}

/// What happens on the menu window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupEvent {
    Hover(Option<usize>),
    Choose(usize),
}

/// Something for the loop: from the hooks, or from the menu window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Hook(HookMsg),
    Popup(PopupEvent),
}

/// Where to put a menu picture so that the menu's corner sits at the point,
/// kept inside the work area (left, top, right, bottom), clear of taskbars.
/// `panel`: where the menu itself is inside the picture (x, y, width, height).
pub fn place_in(work: [i32; 4], panel: [i32; 4], p: (i32, i32)) -> (i32, i32) {
    let [mx, my, pw, ph] = panel;
    let mut x = p.0 + 2;
    let mut y = p.1 + 2;
    if x + pw > work[2] {
        x = (p.0 - pw - 2).max(work[0]);
    }
    if y + ph > work[3] {
        y = (work[3] - ph).max(work[1]);
    }
    (x - mx, y - my)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_stays_inside_the_work_area() {
        let (work, panel) = ([0, 0, 1000, 700], [14, 14, 300, 200]);
        assert_eq!(place_in(work, panel, (100, 100)), (88, 88), "its corner sits at the pointer");
        assert_eq!(place_in(work, panel, (900, 100)).0 + 14, 598, "left of the pointer when the right has no room");
        assert_eq!(place_in(work, panel, (100, 650)).1 + 14, 500, "moved up when there is no room below");
    }
}
