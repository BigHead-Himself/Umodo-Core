//! `umodo-keys <socket>`: see the library. `umodo-keys --install` puts it where the desktop starts it from without asking for
//! the password each time, and `--remove` takes it away again. All of that needs the administrator.

#[cfg(target_os = "linux")]
mod linux;

fn main() {
    let word = std::env::args().nth(1).unwrap_or_default();
    #[cfg(target_os = "linux")]
    let done = match word.as_str() {
        "" => Err("umodo-keys <socket> | --install | --remove".into()),
        "--install" => linux::install(),
        "--remove" => linux::remove(),
        s => linux::run(s),
    };
    #[cfg(not(target_os = "linux"))]
    let done: Result<(), String> = Err(format!("only for Linux ({word})"));
    if let Err(e) = done {
        eprintln!("umodo-keys: {e}");
        std::process::exit(1);
    }
}
