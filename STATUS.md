# Umodo Alpha: status and handoff

Read this first when continuing. The first prototype's status is in `tools/prototype/STATUS.md`.

## What is being built

Umodo's Alpha: the core with its core apps (Settings, Bridges, Plugins, Moapps, Themes, Launcher, Hotkeys, Menus, Doos, Triggers, Explorer, Omni, Idex), its main apps (Mindoo, Drawdoo, Tracker, Mofoods, Calendar, Training), six bridges and six automenus, on Windows and Linux; and Umobi, the same on Android. It has to compile for macOS and iOS too.

## How it is made

| Crate | What it is | State |
|---|---|---|
| `tmec` | The tiling mechanic, without drawing | done, 77 tests; `examples/demo` is the demo it comes from |
| `metalcore` | Default metal: theme, fonts, icons, controls, graphs, lanes, tables of settings; draws without a GPU too | done, 18 tests; `files.rs` draws metal that is described in files (`umodo_formats::types::metal`), without tests so far |
| `umodo-sdk` | What an app is made with: `App`, `Cx`, `Manifest`, views that it describes, results as in Explorer (`explore`), and things, tracks, periods and goals (`kit`). No drawing in it | main apps are moving over |
| `umodo-host` | For core apps, which draw by themselves, and for the way between them and the shell | done |
| `umodo-thin` | Stands for a thin app in the core: draws what it describes, shows its results with the Explorer, and tells it what somebody does | done, 5 tests |
| `umodo-shell` | Windows made of areas of any app, or of a single section of an area: tabs, tiling, panels, palette, cheat sheet, workspaces; `quiet::Quiet` uses them without a screen | works, 10 tests; with `Plan.touch` it is the shell of a phone: one narrow page, a small head, panels that lie over the area |
| `umodo-desktop` | Puts the shell's windows on the screen (winit, wgpu) | seen working on Windows, KDE and GNOME |
| `bindcore` | What a key press means: contexts, sets of hotkeys, hotstrings | done, 9 tests |
| `umodo-explore` | Results of anything in sixteen views, with filters, trees and saved searches | done, 3 tests |
| `boxcore` | Boxes: text as it is edited (`flat.rs`), pages (`page.rs`, `pageview.rs`), canvases (`canvasview.rs`), Markdown there and back (`md.rs`), files (`file.rs`), drawing (`draw.rs`), caret, keys and mouse (`edit.rs`), slots and panes by the tiling mechanic | works, 14 tests of its own, more in `umodo-apps/tests` |
| `umodo-core` | The core: main folder, settings, doos, hotkeys, menus, automenus, triggers, bridges with their companions (`assets/bridges`), clipboard, catalogue of packages (`packages.rs`), index of files (`index.rs`), work on files with a way back (`files.rs`); `os/win.rs` and `os/linux/` are all it has of a system, and `os/entries.rs` is what it leaves there: the start at login and the entry in the menu of programs | works on Windows, KDE and GNOME |
| `umodo-keys` | Linux only: the small program that the administrator lets have the keyboard. It decides nothing: it asks Umodo about each key, and passes it on after 250 ms if no answer came | works on KDE and GNOME; `umodo setup` installs it once, else the desktop asks for the password at every start |
| `umodo-apps` | The core apps on threads of the core: Launcher, Settings, Hotkeys, Doos, Triggers, Menus, Moapps, Plugins, Themes, Bridges, Explorer, Omni, Idex | works; used with mouse and keys on KDE and GNOME; Idex has spaces, pages, canvases, tiling mode, and parts of other apps in boxes |
| `umodo` | The program: `umodo help` (open, run, menu, ask, reload, quit; `--home --hidden --shy --for`), icon in the tray. At the top of a main folder it is the starter, which runs the version that `umodo.json` names (`core/<version>/code`) | works on Windows, KDE and GNOME, with all six main apps as processes |
| `umodo-pack` | `umodo-pack <program> --to <main folder>`: makes the package of an app that is a program of its own | done, with a test in which such an app comes and goes |
| `trakore` | What happens in time: tracks of records, one file per month, summaries per year, pins | done, tested; the recorder was tried live on Windows, KDE and GNOME (window in front, input, nobody at the computer), but not with music |
| `umodo-try` | Uses apps without a screen, for tests (`World`, `Quiet`, `until`) and pictures (`pictures`) | done |
| `umodo-demo` | A main folder of a made-up person with everything in it (`files/`, `studio.rs` makes pictures, sound, films, documents) at a pinned time, `NOW` | made in 1.4 s; it grows with every app |
| `umodo-formats`, `seekore`, `umodex` | File formats, index of files, searches | done before the Alpha |
| `umodo-daemon` | The prototype's daemon. Everything it did is in `umodo-core` and `umodo-keys` now | to be removed once the Alpha is in `main` |

The main apps have private repositories of their own, each with one crate, on their branch `umodo-alpha`: Umodo-Tracker, Umodo-Calendar, Umodo-Training and Umodo-Mofoods (first versions with everything in the plan but what stands under "Known gaps", each with a test that uses it), Umodo-Drawdoo and Umodo-Mindoo. These two were programs before the Alpha and still are: `umodo-drawdoo` and `umodo-mindoo` are apps of Umodo around the same code, and start the older program beside them for what happens over the whole screen (drawing on it, recording). `pack.ps1` in their repositories makes a package of both. All six pin one commit of this repository.

**Umobi** has its repository too (Umobi-Core): the crate `umobi` puts the core and the shell on the one page of a phone, with fingers instead of a mouse and Umokey instead of a keyboard; its `apps/` say which apps are in each of the eight phone apps (Core, Dev, and one for each main app).

The messages between Umodo and a main app that still draws by itself changed with the phones: it has to be built against the commit that Umodo was built from, or one with the same `umodo_host::LINK`.

## How to look at it

- **A main app**: `cargo run --example look -- <folder> "app/area;step;step"…` in its repository, with the same steps as below. To use this checkout's crates instead of the pinned commit: `cargo --config <file>` with a `[patch."https://github.com/BigHead-Himself/Umodo-Core"]` that names their paths.

- **Any app in the made-up world, without a screen**: `cargo run -p umodo-apps --example apps -- <folder> "app/area;step;step"…` writes one picture per scene. Steps: `state={json}` (`{umodo}` is the main folder) `size=900x600` `light` `name=x` `click=Text` `over=` `right=` `double=` `hot=Ctrl+F` `write=` `at=x,y` `drag=x,y,x2,y2` `run=[app:]command {json}` `wait=ms` `texts`.
- Other pictures: `cargo run -p umodo-explore --example results -- <folder>`, `cargo run -p umodo-shell --example look -- <folder>`, `cargo run -p metalcore --example gallery -- <folder>`, `cargo run -p umodo-core --example menus -- <folder> [names]` (menus that ship with Umodo, and how long each took).
- **On Windows**: `tools/try/windows.ps1 <umodo.exe> <umodo-demo.exe> <folder>` uses hotkeys and menus of the real program with F13 to F24, so nobody is disturbed; with `-Entries` it also looks at the start at login and the Start menu.
- **On Linux**: `tools/try/linux.sh <folder with umodo, umodo-keys, umodo-demo>` uses the real program on a desktop like a person does (keys and mouse through `ulp`, from `tools/linux-companion`), only for test machines. `tools/linux-build.sh -p umodo -p umodo-keys` makes programs that start on every distribution since 2021. `umodo setup` installs what Umodo needs there once: the keyboard helper, for which it asks for the password, and on GNOME the extension of `extras/gnome`, which GNOME loads at the next login. `umodo setup remove` takes both away.
- **On a phone**: see Umobi-Core's README.
- **All of it as somebody would have it** (Windows): `tools/alpha.ps1 -To <folder> -Apps <folder with the checkouts>` builds the core and the six main apps and lays out a main folder with the made-up world in it. It only ever replaces a folder that it made itself. On Linux, `tools/alpha.sh <folder to make> <folder with the programs>` does the same with programs that are built already. With `-Empty` (Windows) or `EMPTY=1` (Linux) it is one without the made-up world, for somebody who starts with Umodo; it takes the name of the computer when it is started for the first time.
- **A new version beside those that are there** (Windows): `tools/beside.ps1 -To <main folder> -Version 0.1.1-test.1 -Core -Apps tracker,drawdoo` builds and adds them, also while Umodo runs. The buttons for versions (right of the workspaces; right of an app's saved workspaces) then start them. Versions: `umodo-formats/src/versions.rs` (their order, how many are kept), `umodo-core/src/versions.rs` (which one runs: `umodo.json`, or the newest with the setting "Always open the newest versions").
- **The real program**: `cargo run -p umodo-demo -- <folder>` makes the made-up world, `umodo --home <folder> --shy --for 60` runs in it, beside the screens and with F13 to F24 as its only keys, and ends by itself.
- What keys do, without pressing any: `cargo run -p umodo-core --example keys -- <main folder> "app=notepad.exe CapsLock+H Ctrl+Enter"…`; without texts it lists all hotkeys that hold everywhere, with clashes and mistakes.
- A bridge alone: `cargo run -p umodo-core --example bridge -- <main folder> <bridge> [seconds] [doo {json}]…` (with `UMODO_PUT` set, its add-on is in the program for the time of the try); `node --test crates/umodo-core/tests/bridges.mjs` uses the companions of Obsidian, Premiere Pro and After Effects with a stand-in for the program.
- More steps: `show=<section>` `click-at=` `right-at=` `hold=` `wheel=x,y,by` `shift` `file=` `says=`.
- Tests: `cargo test -p <crate>`. `umodo-apps/tests/demo.rs` opens every area of every app in the made-up world and builds, moves and undoes things in it.

## Decisions made while building

- The icons in the corners of areas are all there only if the area is wide or has several tabs; otherwise the switcher and the eye.
- Areas say what can be chosen in them and what they can show of that (`AreaKind::gives`, `takes`). In an app by itself a preview follows the list beside it. Where areas of all apps lie side by side, nothing is linked until somebody does it: a toast offers it, and the spiral in the corner does it by hand. What is linked has the same word in the workspace file (`link`), and an empty one is linked with nothing (`umodo-shell/src/links.rs`).
- Keyboard focus follows the mouse unless a text field has the caret.
- Hotkeys inside windows are the commands of the apps' manifests; the core can change them. Hotkeys everywhere are bindcore's.
- A section can have an area for itself (`Area.part`). It is about the area of the same kind beside it, which then doesn't show it a second time.
- In a narrow area the panels at the sides stay closed until somebody opens them.
- Searching in a folder looks at everything below it; without a search the folder shows only what is right in it.
- Contexts can have a value after a slash: `blender:over/dopesheet`, `obsidian:vault/<name>`, `bridges:connected/<name>`, `plugins:on/<name>`, `moapps:installed/<name>`.
- Packages can add buttons to the windows: `adds` in their `manifest.json`, to the place `umodo:saved-workspaces` (right of the button for saved workspaces; in a narrow window, in the menu of the logo). Other places that are named there aren't shown yet.
- Changing something that ships with Umodo (a menu, a hotkey, a doo) makes a copy of one's own; "Back to how it came" removes it.
- Premiere Pro and After Effects have their companion as a CEP extension, Photoshop and Excel are used through COM (a PowerShell script that stays open), Blender has a startup script, Obsidian a plugin.

- The core apps, boxcore and Idex run inside the core's process, as threads; the plan has them as programs of their own.
- Pages and boxes are surfaces of the tiling mechanic, as windows and menus are. Idex is the only app that writes pages.
- A part of an app in a box: the host leaves a marker among its shapes, and the shell paints a "guest" of the other app there. The mouse reaches it at once, the wheel after a click into it, keys while it is entered; Esc leaves it.
- Jumping and diving (`umodo-shell/src/fly.rs`, `umodo-apps/src/idex/visit.rs`): vkc0 or Esc held and a drag of the mouse, or the menu of an area. The area keeps its number, so nothing is opened anew: as long as it flies, `Fly` has the workspace as it is with the area at full size, and the window shows the page or canvas with a guest that has taken the area over. The box on the page is one of `boxcore::guest`: kept with the window, not in the document, until it is moved, pinned or typed in.
- What happens in time is a track of trakore (`<device>/<source>/<kind>`), what exists is an item of Umodex. Main apps reach both only through the core's services `track.*` and `item.*`.
- What was said by hand about time is a record of the kind `tracker.project`. What Tracker's rules find is worked out when it is looked at, never stored.
- A record holds what was true then: a meal what was in it, a set its target. Changing a food or an exercise later doesn't change the past.
- Energy is in kcal and every nutrient in grams, also those that are shown in milligrams.
- A key that ends a text field belongs to that field, also when it is a hotkey of the app.

- A main app runs while something of it is open, and for 5 minutes after that or after its last command (`crates/umodo-core/src/meanwhile.rs`). What has to go on without it, it leaves to the core with `App::meanwhile`: when it has something to do (it gets the event `due` then, and is started for it), which of its contexts hold from when to when, limits on tracks that the core adds up, and which things and tracks it has worked this out from. Something new about these starts it again, and so does a changed setting. What only the app itself can do keeps it there as long as it says that it is `busy`.
- `App::beat` is where an app does what doesn't need a window while it runs. `awake` in its manifest keeps it there as long as Umodo runs; a context that is `awake` does so while a hotkey, a menu or a trigger uses it.
- A command that says `everywhere` is a hotkey in every program, not only in its app.
- Menus have hotkeys on four levels: an item's, a category's and an automenu's hold while the mouse is over them, the menu's own (`keys`) anywhere while it is open. The nearest wins. What `stays` leaves the menu open.
- What belongs into which category of an automenu is written in the menu's file (`categories`, with `entries`), never in the names of the things. The section "Automenu Settings" of the Menus app writes it. A menu can have several towers of one automenu (`layout.beside`, `shows`).
- A key that could begin a hotkey (`CapsLock+…`, `RMouse+…`) is held back until it is clear whether it does, and given back if it doesn't. It isn't held back if other modifiers are down that none of its hotkeys have.
- A bridge whose manifest says `starts: with-umodo` runs as long as Umodo does; the others run while their program is open.
- Input that AutoHotkey marks as its own is let through, so both can run side by side, each with its own hotkeys.
- In Umodo's own windows, hotkeys for every program run if CapsLock leads them. All other keys go to the window at once and to nobody else, because there vkc0, Esc and the right button lead what the windows do themselves (diving, jumping, their own hotkeys). For that, winit must not ask for the raw keys of the keyboard on Windows (`sys::no_raw_keys`): the system passes over the hook of a program that does.
- Reminders are the service `remind`: a toast while Umodo is in front, else a message of the system. Sounds are the service `sound` (`done`, `start`, `message`, `wrong`).
- Where somebody is in Umodo's windows, the shell tells the core (`Desk::here`), so hotkeys, menus and triggers can depend on it.
- An app is asked for one picture of a window at a time. What is done while it still draws is held back and comes with the next one, all at once, so nothing is worked off later (`Apps::draw`). While an edge is dragged the window waits up to 250 ms for its apps, otherwise 24: the content never stands beside an edge that has moved already.
- Nothing that an app calls while it draws may ask a window of Umodo for something, not even for its title (`InternalGetWindowText`, never `GetWindowTextW`): the window waits for the app's picture and answers only after that. What an editor draws of an automenu is up to half a second old (`Autos::lately`).
- No list may keep the computer busy only because something has changed on a disk: a long one is made again at most a thirtieth of the time (`umodex::live`). A disk whose changes were missed is read again at once, and if that happens again, after 4, 8, 16 … seconds.
- The recycle bin of disks that aren't NTFS isn't in the index: all their folders are read at each start.
- The contract between the core and its apps has a version (`umodo_sdk::run::CONTRACT`): the messages (JSON, each with its length before it), what a view is made of (`node.rs`), and the services. It is only added to. A core starts every app up to its own number; one that needs more isn't started and says which Umodo it needs. Main apps that still draw by themselves go by `umodo_host::LINK` until they have moved over, a number made from the files that define those messages.

- Linux gives a program neither keys nor windows of its own accord. Keys go through `umodo-keys`; windows, the pointer and the keyboard's layout come from KWin's scripts or from GNOME's extension; menus are layer-shell windows, which GNOME doesn't have, so there the extension shows them. On other desktops menus work, and what needs the desktop's word doesn't.
- On a phone there are no buttons of the window and no tips at the bottom, what is rarely wanted is behind the logo, and a panel at the side takes the place of the area until a tap beside it.
- What an app says of itself is shared, not copied (`Core::of`): copying it for every row was seven seconds on a phone.

- Umodo writes two entries into the system, both off or on by a setting: one in the menu of programs, one that starts it at login. What it wrote stands in `local/os-entries.jsonl`, and only that is removed again. With `--shy` it writes none.
- Several programs can share a main folder (the apps of a phone do): each has its own machine folder (`Home::open_shared`) and its own device name, so no two of them write the same file.

## Known gaps

- Linux: everything was tried on KDE and GNOME, but only in virtual machines: with one screen, a mouse, and no graphics card. Mindoo doesn't record there yet.
- macOS and iOS: everything compiles, nothing was ever started there. What macOS needs of its own for hotkeys, windows and menus isn't written (there `sys::Nothing` stands in). GitHub runs the tests on macOS at every push (`.github/workflows/checks.yml`). There, nearly all pass; those of the index of files that wait for changes (`seekore --test live`, `umodex --test files`) and three that open the Explorer on a folder (`umodo-apps`: `demo`, `jump`, `parts`) don't yet.
- Removing Umodo, and getting apps from a store are written in the plan and not here.
- Main apps. Calendar: notes are plain text, invitations are missing, accounts are placeholders. Mofoods: steps are plain text, looking up barcodes on the web is a placeholder.
- All six bridges were tried inside the real programs on Windows (Excel, Blender, Obsidian 1.16, Photoshop 2024, Premiere Pro 2024, After Effects 2025). A script that keeps its program busy for more than 15 seconds, such as one that makes a new project in Premiere Pro, is reported as not answered though it goes on.
