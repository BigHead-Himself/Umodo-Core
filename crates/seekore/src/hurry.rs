//! Who comes first. Somebody waits for some searches, in front of a list; others only keep something up to date, or count what
//! is shown at the side.

use std::cell::Cell;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Anybody,
    /// Somebody waits for it.
    Waits,
    /// Nobody does.
    Nobody,
}

thread_local!(static WHO: Cell<Who> = const { Cell::new(Who::Anybody) });

fn with<R>(who: Who, f: impl FnOnce() -> R) -> R {
    struct Back(Who);
    impl Drop for Back {
        fn drop(&mut self) {
            WHO.set(self.0);
        }
    }
    let _back = Back(WHO.replace(who));
    f()
}

/// Somebody waits for what this does. Where something is changed after all who read it now are done, others stand in line behind the
/// change; this doesn't: it waits only for a change that has begun.
pub fn hurry<R>(f: impl FnOnce() -> R) -> R {
    with(Who::Waits, f)
}

/// Nobody waits for what this does. It gets some of the processors, and threads that no others use.
pub fn quietly<R>(f: impl FnOnce() -> R) -> R {
    with(Who::Nobody, f)
}

/// Whether it may not stand in line behind a change that waits for others: see [`hurry`]. A thread that works for others can't either: the
/// change can be waiting for them.
pub fn hurries() -> bool {
    WHO.get() == Who::Waits || rayon::current_thread_index().is_some()
}

/// Does something in which many processors take part. In there, nobody may wait for what somebody does who has begun something like this
/// himself: whoever waits for the others does their work meanwhile, and could come to wait for himself.
pub fn together<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    match if WHO.get() == Who::Nobody { quiet() } else { None } {
        Some(p) => p.install(f),
        None => f(),
    }
}

/// The threads for what nobody waits for. In those that all others share, a search would have to wait until everything that was begun before
/// it is done. (They are as quick as others: a thread that has something locked and doesn't get its turn holds up those that do.)
fn quiet() -> Option<&'static rayon::ThreadPool> {
    static POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    let make = || {
        let n = std::thread::available_parallelism().map_or(2, |n| n.get());
        let p = rayon::ThreadPoolBuilder::new().num_threads((n / 2).max(1)).thread_name(|i| format!("seekore-quiet-{i}"));
        p.build().ok()
    };
    POOL.get_or_init(make).as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_comes_first() {
        let name = || together(|| std::thread::current().name().unwrap_or("").to_string());
        assert!(!hurries() && !name().starts_with("seekore-quiet"));
        quietly(|| {
            assert!(name().starts_with("seekore-quiet"), "what nobody waits for has threads of its own");
            hurry(|| assert!(hurries() && !name().starts_with("seekore-quiet")));
            assert!(!hurries() && together(hurries), "a thread that works for others doesn't stand in line");
            assert!(name().starts_with("seekore-quiet"), "it goes on as before");
        });
        let _ = std::panic::catch_unwind(|| hurry(|| panic!("on purpose")));
        assert!(!hurries());
    }
}
