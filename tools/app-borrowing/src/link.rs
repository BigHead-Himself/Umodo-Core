//! Links between the shell and an app: channels for an app on a thread, the
//! program's standard input and output for an app in its own process (each
//! message a length and its postcard bytes), as in umodo-sdk.

use crate::proto::{FromApp, ToApp};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed;

pub struct ShellLink {
    send: Box<dyn FnMut(ToApp) -> Result<u64, Closed> + Send>,
    rx: Receiver<FromApp>,
    pub child: Option<Child>,
    /// Bytes read from the app's program (process links only).
    pub bytes_in: Arc<AtomicU64>,
    pub bytes_out: u64,
}

impl ShellLink {
    pub fn send(&mut self, m: ToApp) -> Result<(), Closed> {
        let n = (self.send)(m)?;
        self.bytes_out += n;
        Ok(())
    }
    pub fn try_recv(&mut self) -> Result<Option<FromApp>, Closed> {
        match self.rx.try_recv() {
            Ok(m) => Ok(Some(m)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Closed),
        }
    }
    pub fn recv_timeout(&mut self, t: Duration) -> Result<Option<FromApp>, Closed> {
        match self.rx.recv_timeout(t) {
            Ok(m) => Ok(Some(m)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(Closed),
        }
    }
    pub fn bytes_in(&self) -> u64 {
        self.bytes_in.load(Ordering::Relaxed)
    }
}

pub struct AppLink {
    rx: Receiver<ToApp>,
    send: Box<dyn FnMut(FromApp) -> Result<(), Closed> + Send>,
}

impl AppLink {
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
    pub fn send(&mut self, m: FromApp) -> Result<(), Closed> {
        (self.send)(m)
    }
}

/// An app on a thread of the shell's program. A panic ends the app only.
pub fn spawn_thread(name: &str, body: impl FnOnce(AppLink) + Send + 'static) -> io::Result<ShellLink> {
    let (to_app, app_rx) = mpsc::channel();
    let (to_shell, shell_rx) = mpsc::channel();
    let app = AppLink { rx: app_rx, send: Box::new(move |m| to_shell.send(m).map_err(|_| Closed)) };
    std::thread::Builder::new().name(format!("app-{name}")).spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(app)));
    })?;
    Ok(ShellLink { send: Box::new(move |m| to_app.send(m).map(|_| 0).map_err(|_| Closed)), rx: shell_rx, child: None, bytes_in: Arc::default(), bytes_out: 0 })
}

/// An app as a separate program.
pub fn spawn_process(mut cmd: Command) -> io::Result<ShellLink> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin.take().ok_or_else(|| io::Error::other("no stdin"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| io::Error::other("no stdout"))?;
    let (tx, rx) = mpsc::channel();
    let bytes = Arc::new(AtomicU64::new(0));
    let counted = bytes.clone();
    std::thread::Builder::new().name("app-reader".into()).spawn(move || {
        while let Ok((msg, n)) = read_frame::<_, FromApp>(&mut stdout) {
            counted.fetch_add(n, Ordering::Relaxed);
            if tx.send(msg).is_err() {
                break;
            }
        }
    })?;
    Ok(ShellLink { send: Box::new(move |m| write_frame(&mut stdin, &m).map_err(|_| Closed)), rx, child: Some(child), bytes_in: bytes, bytes_out: 0 })
}

/// The link of a program started by `spawn_process`.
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
    AppLink { rx, send: Box::new(move |m| write_frame(&mut out.lock(), &m).map(|_| ()).map_err(|_| Closed)) }
}

pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<u64> {
    let bytes = postcard::to_stdvec(msg).map_err(io::Error::other)?;
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;
    w.flush()?;
    Ok(bytes.len() as u64 + 4)
}

pub fn read_frame<R: Read, T: DeserializeOwned>(r: &mut R) -> io::Result<(T, u64)> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let mut bytes = vec![0u8; u32::from_le_bytes(len) as usize];
    r.read_exact(&mut bytes)?;
    let msg = postcard::from_bytes(&bytes).map_err(io::Error::other)?;
    Ok((msg, bytes.len() as u64 + 4))
}
