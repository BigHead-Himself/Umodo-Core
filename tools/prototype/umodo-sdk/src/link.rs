//! Links: how the messages travel. A thread link passes them through
//! channels; a process link writes them to the standard input of the program
//! and reads its standard output, each message as a length and its bytes.

use crate::protocol::{FromApp, ToApp};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The other end is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed;

/// Called when something arrived for the shell, so that it draws again.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The end of a link that the shell holds.
pub struct ShellLink {
    send: Box<dyn FnMut(ToApp) -> Result<(), Closed> + Send>,
    rx: Receiver<FromApp>,
    /// Why the app ended, once it is known.
    pub ended: Arc<Mutex<Option<String>>>,
    /// Bytes received from a process.
    pub bytes: Arc<AtomicU64>,
}

impl ShellLink {
    pub fn send(&mut self, msg: ToApp) -> Result<(), Closed> {
        (self.send)(msg)
    }

    pub fn try_recv(&mut self) -> Result<Option<FromApp>, Closed> {
        match self.rx.try_recv() {
            Ok(m) => Ok(Some(m)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Closed),
        }
    }

    /// Waits at most `timeout` for a message; `Ok(None)` means it ran out.
    pub fn recv_timeout(&mut self, timeout: Duration) -> Result<Option<FromApp>, Closed> {
        match self.rx.recv_timeout(timeout) {
            Ok(m) => Ok(Some(m)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(Closed),
        }
    }
}

/// The end of a link that the app holds.
pub struct AppLink {
    rx: Receiver<ToApp>,
    send: Box<dyn FnMut(FromApp) -> Result<(), Closed> + Send>,
}

impl AppLink {
    /// Waits for a message; with a timeout, `Ok(None)` means it ran out.
    pub fn recv(&mut self, timeout: Option<Duration>) -> Result<Option<ToApp>, Closed> {
        match timeout {
            None => self.rx.recv().map(Some).map_err(|_| Closed),
            Some(t) => match self.rx.recv_timeout(t) {
                Ok(m) => Ok(Some(m)),
                Err(RecvTimeoutError::Timeout) => Ok(None),
                Err(RecvTimeoutError::Disconnected) => Err(Closed),
            },
        }
    }

    pub fn send(&mut self, msg: FromApp) -> Result<(), Closed> {
        (self.send)(msg)
    }
}

/// Runs an app on its own thread. A panic ends the app, not the shell.
pub fn spawn_thread(name: &str, wake: Wake, body: impl FnOnce(AppLink) + Send + 'static) -> io::Result<ShellLink> {
    let (to_app, app_rx) = mpsc::channel();
    let (to_shell, shell_rx) = mpsc::channel();
    let ended = Arc::new(Mutex::new(None));
    let wake_app = wake.clone();
    let app = AppLink {
        rx: app_rx,
        send: Box::new(move |m| {
            let sent = to_shell.send(m).map_err(|_| Closed);
            wake_app();
            sent
        }),
    };
    let ended_app = ended.clone();
    std::thread::Builder::new().name(format!("app-{name}")).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(app)));
        let why = match result {
            Ok(()) => "it ended".to_string(),
            Err(p) => {
                let text = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned());
                format!("it failed: {}", text.unwrap_or_else(|| "no message".into()))
            }
        };
        *ended_app.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
        wake();
    })?;
    Ok(ShellLink { send: Box::new(move |m| to_app.send(m).map_err(|_| Closed)), rx: shell_rx, ended, bytes: Arc::default() })
}

/// Starts an app as a separate program and links to it through its
/// standard input and output.
pub fn spawn_process(mut cmd: Command, wake: Wake) -> io::Result<(ShellLink, Child)> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin.take().ok_or_else(|| io::Error::other("the program has no input"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| io::Error::other("the program has no output"))?;
    let (tx, rx) = mpsc::channel();
    let bytes = Arc::new(AtomicU64::new(0));
    let counted = bytes.clone();
    std::thread::Builder::new().name("app-reader".into()).spawn(move || {
        while let Ok((msg, n)) = read_frame::<_, FromApp>(&mut stdout) {
            counted.fetch_add(n, Ordering::Relaxed);
            if tx.send(msg).is_err() {
                break;
            }
            wake();
        }
        drop(tx);
        wake();
    })?;
    let link = ShellLink { send: Box::new(move |m| write_frame(&mut stdin, &m).map_err(|_| Closed)), rx, ended: Arc::default(), bytes };
    Ok((link, child))
}

/// The link of a program that was started by `spawn_process`. Nothing else
/// may write to the standard output of the program.
pub fn stdio() -> AppLink {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        while let Ok((msg, _)) = read_frame::<_, ToApp>(&mut stdin) {
            if tx.send(msg).is_err() {
                break;
            }
        }
    });
    let out = io::stdout();
    AppLink { rx, send: Box::new(move |m| write_frame(&mut out.lock(), &m).map_err(|_| Closed)) }
}

fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    let bytes = postcard::to_stdvec(msg).map_err(io::Error::other)?;
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;
    w.flush()
}

fn read_frame<R: Read, T: DeserializeOwned>(r: &mut R) -> io::Result<(T, u64)> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let mut bytes = vec![0u8; u32::from_le_bytes(len) as usize];
    r.read_exact(&mut bytes)?;
    let msg = postcard::from_bytes(&bytes).map_err(io::Error::other)?;
    Ok((msg, bytes.len() as u64 + 4))
}
