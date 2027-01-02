//! How far each app is with what it was given to do. The core looks at it again and again: an app that stays at the same thing
//! for long has got stuck there, or has taken on too much.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// Of an app that runs, or of its own program, if it has one.
pub struct Pulse {
    /// No other one ever has this number.
    pub id: u64,
    pub app: String,
    /// The process that it is, if that isn't this one.
    pub program: Option<u32>,
    given: AtomicU64,
    done: AtomicU64,
    over: AtomicBool,
    /// So long it has been at work, and since when it is again.
    work: Mutex<(Duration, Option<Instant>)>,
}

static ALL: Mutex<Vec<Weak<Pulse>>> = Mutex::new(vec![]);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Those of all apps that this program runs.
pub fn all() -> Vec<Arc<Pulse>> {
    let mut l = hold(&ALL);
    l.retain(|p| p.strong_count() > 0);
    l.iter().filter_map(Weak::upgrade).collect()
}

impl Pulse {
    pub fn new(app: &str, program: Option<u32>) -> Arc<Pulse> {
        let p = Arc::new(Pulse { id: NEXT.fetch_add(1, SeqCst), app: app.into(), program, given: 0.into(), done: 0.into(), over: false.into(), work: Default::default() });
        hold(&ALL).push(Arc::downgrade(&p));
        p
    }

    /// So many things it was given until now.
    pub fn given(&self, n: u64) {
        self.given.fetch_max(n, SeqCst);
    }

    /// So many of them are done.
    pub fn done(&self, n: u64) {
        self.done.fetch_max(n, SeqCst);
    }

    /// One thing more, and one more that is done once this is over.
    pub fn at_work<T>(&self, f: impl FnOnce() -> T) -> T {
        /// Also after a crash.
        struct End<'a>(&'a Pulse);
        impl Drop for End<'_> {
            fn drop(&mut self) {
                let mut w = hold(&self.0.work);
                if let Some(t) = w.1.take() {
                    w.0 += t.elapsed();
                }
                self.0.done.fetch_add(1, SeqCst);
            }
        }
        hold(&self.work).1 = Some(Instant::now());
        self.given.fetch_add(1, SeqCst);
        let _end = End(self);
        f()
    }

    /// It was told to stop.
    pub fn end(&self) {
        self.over.store(true, SeqCst);
    }

    pub fn is_over(&self) -> bool {
        self.over.load(SeqCst)
    }

    /// What it is at: the same number as long as it is the same thing. None: it has nothing to do.
    pub fn at(&self) -> Option<u64> {
        let done = self.done.load(SeqCst);
        (self.given.load(SeqCst) > done).then_some(done)
    }

    /// How long it has been at work so far.
    pub fn worked(&self) -> Duration {
        let w = hold(&self.work);
        w.0 + w.1.map_or(Duration::ZERO, |t| t.elapsed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_is_at() {
        let p = Pulse::new("one", None);
        assert!(all().iter().any(|x| x.id == p.id));
        assert_eq!(p.at(), None);
        p.at_work(|| {
            assert_eq!(p.at(), Some(0));
            std::thread::sleep(Duration::from_millis(3));
            assert!(p.worked() >= Duration::from_millis(3));
        });
        assert_eq!(p.at(), None);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.at_work(|| panic!("on purpose"))));
        assert_eq!(p.at(), None);
        // A program says what it has seen, which can be several things at once.
        let (q, w) = (Pulse::new("two", Some(7)), p.worked());
        q.given(3);
        assert_eq!(q.at(), Some(0));
        q.done(2);
        assert_eq!(q.at(), Some(2));
        q.done(3);
        assert_eq!((q.at(), p.worked()), (None, w));
        let id = q.id;
        drop(q);
        assert!(!all().iter().any(|x| x.id == id));
    }
}
