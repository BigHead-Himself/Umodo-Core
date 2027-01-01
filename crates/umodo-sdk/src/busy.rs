//! What an app is busy with can lose its sense meanwhile: the window that it is for was closed, or the app is to stop. The app hears
//! of that only after it has finished. So whatever can take long looks here between its steps, and ends.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

thread_local! {
    static NOW: RefCell<Arc<AtomicBool>> = Default::default();
}

/// Nobody waits any more for what this thread does now.
pub fn is_over() -> bool {
    NOW.with_borrow(|m| m.load(Relaxed))
}

/// The mark that says so, for searches and other threads that work on the same thing.
pub fn mark() -> Arc<AtomicBool> {
    NOW.with_borrow(Arc::clone)
}

/// Does something that is over once this mark is set.
pub fn until<T>(mark: Arc<AtomicBool>, f: impl FnOnce() -> T) -> T {
    /// Also after a crash, the mark is the one from before.
    struct Back(Arc<AtomicBool>);
    impl Drop for Back {
        fn drop(&mut self) {
            NOW.replace(std::mem::take(&mut self.0));
        }
    }
    let _back = Back(NOW.replace(mark));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_what_it_is_for() {
        let (a, b) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(true)));
        assert!(!is_over());
        until(a.clone(), || {
            assert!(!is_over());
            until(b, || assert!(is_over() && mark().load(Relaxed)));
            assert!(!is_over());
            a.store(true, Relaxed);
            assert!(is_over());
        });
        assert!(!is_over());
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| until(a, || panic!("on purpose"))));
        assert!(!is_over());
    }
}
