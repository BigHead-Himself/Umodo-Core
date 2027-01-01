//! The core watches over itself while it runs.

use crate::core::Core;
use crate::os::load;
use std::sync::Arc;
use std::time::Duration;

/// Memory that programs have freed stays with them, for the next time. So much more than before is worth asking for it.
const MUCH: u64 = 32 << 20;
/// In a second in which its threads work less than this, nobody waits for anything.
const LITTLE: Duration = Duration::from_millis(150);

/// Finds the moments at which memory is given back: once after something big, when nobody is at work.
struct Spare {
    least: u64,
    worked: Duration,
    quiet: u32,
}

impl Spare {
    /// Is looked at once a second. True: now.
    fn look(&mut self, memory: u64, worked: Duration) -> bool {
        self.quiet = if worked.saturating_sub(self.worked) < LITTLE { self.quiet + 1 } else { 0 };
        self.worked = worked;
        self.least = self.least.min(memory);
        self.quiet >= 2 && memory > self.least + MUCH
    }
}

impl Core {
    /// Begins to watch, until the core is gone.
    pub fn guard(self: &Arc<Self>) {
        let (weak, me) = (Arc::downgrade(self), std::process::id());
        let mut spare = Spare { least: u64::MAX, worked: load::worked(), quiet: 0 };
        let run = move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                if weak.strong_count() == 0 {
                    return;
                }
                let Some(memory) = load::memory(me) else { continue };
                if spare.look(memory, load::worked()) {
                    load::give_back();
                    spare.least = load::memory(me).unwrap_or(memory);
                }
            }
        };
        let _ = std::thread::Builder::new().name("umodo-guard".into()).stack_size(256 << 10).spawn(run);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_goes_back_once_after_something_big() {
        let (mb, ms) = (1u64 << 20, Duration::from_millis);
        let mut s = Spare { least: u64::MAX, worked: ms(0), quiet: 0 };
        // The index is read and a window opens.
        let l = [(100, 900), (600, 2900), (700, 2950), (700, 2960), (700, 2970)];
        assert_eq!(l.map(|(m, w)| s.look(m * mb, ms(w))), [false, false, false, true, true]);
        s.least = 640 * mb;
        // Nothing more comes of it, until much is taken again.
        assert_eq!([(650, 2980), (660, 2990), (680, 9000), (690, 9010), (690, 9020)].map(|(m, w)| s.look(m * mb, ms(w))), [false, false, false, false, true]);
    }
}
