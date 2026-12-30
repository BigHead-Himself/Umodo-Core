//! Waking a watcher, where the system has nothing of its own for it.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Wakes whoever waits, to stop or to read everything again.
pub(super) struct Stop(Mutex<bool>, Condvar);

impl Stop {
    pub fn new() -> Result<Stop, String> {
        Ok(Stop(Mutex::new(false), Condvar::new()))
    }

    /// For good: whoever waits comes back at once from now on.
    pub fn now(&self) {
        self.wake();
    }

    pub fn wake(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.1.notify_all();
    }

    pub fn wait(&self, most: Duration) {
        let l = self.0.lock().unwrap_or_else(|e| e.into_inner());
        *self.1.wait_timeout_while(l, most, |w| !*w).unwrap_or_else(|e| e.into_inner()).0 = false;
    }
}
