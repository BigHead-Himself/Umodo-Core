//! `ulp` (Umodo Linux probe): research probes for Umodo on Linux as one
//! self-installed build plus companions (2026-12-13). Each subcommand tests
//! one assumption of the research note; README.md says how to run them and
//! what to write down. Compiles for Linux only.

#[cfg(target_os = "linux")]
mod gnome;
#[cfg(any(target_os = "linux", test))]
mod hold;
#[cfg(target_os = "linux")]
mod input;
#[cfg(target_os = "linux")]
mod kwin;
#[cfg(target_os = "linux")]
mod lock;
#[cfg(target_os = "linux")]
mod overlay;
#[cfg(target_os = "linux")]
mod play;
#[cfg(target_os = "linux")]
mod shot;
#[cfg(target_os = "linux")]
mod window;

/// Milliseconds since 1970, so that the output of several probes can be compared.
pub fn epoch_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Command-line options: `--name value` pairs and `--flag`s after the subcommand.
pub struct Args {
    pub words: Vec<String>,
    pub opts: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(list: impl Iterator<Item = String>) -> Args {
        let mut words = Vec::new();
        let mut opts: Vec<(String, Option<String>)> = Vec::new();
        let list: Vec<String> = list.collect();
        let mut i = 0;
        while i < list.len() {
            let a = &list[i];
            if let Some(name) = a.strip_prefix("--") {
                let value = list.get(i + 1).filter(|v| !v.starts_with("--")).cloned();
                if value.is_some() {
                    i += 1;
                }
                opts.push((name.to_string(), value));
            } else {
                words.push(a.clone());
            }
            i += 1;
        }
        Args { words, opts }
    }

    pub fn flag(&self, name: &str) -> bool {
        self.opts.iter().any(|(n, _)| n == name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.opts.iter().find(|(n, _)| n == name).and_then(|(_, v)| v.as_deref())
    }

    pub fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.get(name).and_then(|v| v.parse().ok()).unwrap_or(default)
    }
}

const HELP: &str = "ulp: Umodo Linux probes (research, 2026-12-13). See README.md.

Keyboard helper (run with sudo, or with access to /dev/input and /dev/uinput):
  ulp devices                          list input devices and what they are
  ulp hotkey [--seconds 60]            grab keyboards; CapsLock & Space fires, everything else passes
                                       through a virtual keyboard; Esc three times quits
  ulp hotstring [--layout us] [--variant ''] [--seconds 60] [--grab]
                                       btw -> by the way, umd -> Umodo, ckm -> a check mark
  ulp type <text> [--layout us] [--variant ''] [--delay-ms 3000]
                                       type through uinput with the layout's keys

  ulp nav [--seconds 60] [--grab-mouse] [--repeat-ms 500]
                                       Tab or CapsLock held + wheel = zoom out / in; both keys keep their own job
  ulp dive [--seconds 60] [--always] [--no-mask]
                                       the key left of 1, or Esc, held + left or right button dragged = jump / dive,
                                       with Alt into a new stak or idek folder; Esc held + wheel = slide

Unattended tests (sudo for play):
  ulp play <steps> [--wait-file f] [--stdin]
                                       a pretend user: virtual keyboard, mouse, absolute pointer (see play.rs)
  ulp window [--title t] [--seconds 20] [--motion] [--fullscreen] [--app-id id]
                                       a window that writes down focus, keys, wheel, clicks, pointer

Pictures of the screen (run as the logged-in user):
  ulp shot [--way kwin|portal] [--out f.png] [--repeat 1] [--app id]
                                       kwin needs a .desktop file that names org.kde.KWin.ScreenShot2
  ulp cast [--app id] [--token-file f] a stream of the screen through the portal, remembered with a token

Content that stays in place on the screen while its window is dragged (KDE):
  ulp lock [--how resize|move|cut] [--seconds 8]
  ulp lock-watch [--row 400] [--seconds 4] [--list]
                                       pictures of one row meanwhile: how far was the content off

KDE Plasma (run as the logged-in user):
  ulp kwin [--center] [--watch 20] [--repeat 1]
                                       KWin script made on the fly: cursor, active window, windows
  ulp kwin-invoke [--repeat 50]        needs kwin/umodo-probe installed: invoke its shortcut over D-Bus
  ulp listen [--seconds 60]            own app.umodo.Probe and print what the KWin script pushes

GNOME (run as the logged-in user, needs gnome/umodo-probe@umodo.app enabled):
  ulp gnome [--repeat 100] [--center]  pointer, focused window, windows, latency
  ulp gnome-menu [--seconds 15]        picture at the pointer drawn by the shell, keys while it is shown
  ulp gnome-type <text> [--delay-ms 3000]
                                       type through the shell's virtual keyboard (any character)
  ulp gnome-watch [--seconds 30]       focused-window and clipboard changes as they happen
  ulp gnome-shot [--out f.png] [--repeat 1]
                                       the whole screen, taken by the shell without a dialog
  ulp gnome-paste <text>               any text into the focused window through the clipboard

Wayland layer shell (KDE, Hyprland, Sway, niri, COSMIC; not GNOME):
  ulp overlay [--x 100 --y 100] [--w 320 --h 200] [--keyboard none|ondemand|exclusive]
              [--click-through] [--fullscreen] [--seconds 5]
";

fn main() {
    let mut all = std::env::args().skip(1);
    let Some(cmd) = all.next() else {
        print!("{HELP}");
        return;
    };
    let args = Args::parse(all);
    if let Err(e) = run(&cmd, &args) {
        eprintln!("ulp {cmd}: {e}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
fn run(cmd: &str, args: &Args) -> Result<(), String> {
    match cmd {
        "devices" => input::devices(),
        "hotkey" => input::hotkey(args),
        "hotstring" => input::hotstring(args),
        "type" => input::type_text(args),
        "kwin" => kwin::script(args),
        "kwin-invoke" => kwin::invoke(args),
        "listen" => kwin::listen(args),
        "gnome" => gnome::query(args),
        "gnome-menu" => gnome::menu(args),
        "gnome-type" => gnome::type_text(args),
        "gnome-watch" => gnome::watch(args),
        "gnome-shot" => gnome::shot(args),
        "gnome-paste" => gnome::paste(args),
        "overlay" => overlay::run(args),
        "nav" => input::nav(args),
        "dive" => input::dive(args),
        "play" => play::run(args),
        "shot" => shot::shot(args),
        "cast" => shot::cast(args),
        "lock" => lock::run(args),
        "lock-watch" => shot::lock_watch(args),
        "window" => window::run(args),
        _ => {
            print!("{HELP}");
            Err(format!("unknown command {cmd}"))
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn run(_cmd: &str, _args: &Args) -> Result<(), String> {
    Err("these probes are for Linux".into())
}

/// Median, 90th percentile and maximum of a list of milliseconds.
pub fn stats(v: &mut [f64]) -> String {
    if v.is_empty() {
        return "no samples".into();
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    format!("median {:.2} ms, p90 {:.2} ms, max {:.2} ms ({} samples)", v[v.len() / 2], v[(v.len() - 1) * 9 / 10], v[v.len() - 1], v.len())
}
