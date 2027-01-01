//! What a program takes: memory, and the time of the processors. And giving back what it only keeps.

use std::time::Duration;

/// Bytes of memory that a program has for itself alone. None: it isn't there any more, or this system doesn't say it.
pub fn memory(pid: u32) -> Option<u64> {
    here::memory(pid).filter(|b| *b > 0)
}

/// How long all threads of this program together have worked so far.
pub fn worked() -> Duration {
    here::worked()
}

/// What was freed is mostly kept for the next time. This gives it back to the system, which takes some milliseconds.
pub fn give_back() {
    here::give_back();
}

#[cfg(windows)]
mod here {
    use super::Duration;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    pub fn memory(pid: u32) -> Option<u64> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            c.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let ok = K32GetProcessMemoryInfo(h, (&raw mut c).cast(), c.cb) != 0;
            CloseHandle(h);
            ok.then_some(c.PrivateUsage as u64)
        }
    }

    pub fn worked() -> Duration {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut a, mut b, mut system, mut user) = (zero, zero, zero, zero);
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut system, &mut user) };
        let ns = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) * 100;
        Duration::from_nanos(ns(system) + ns(user))
    }

    pub fn give_back() {
        // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version, and no flags. Without a heap, it is for all of them.
        let how = [1u32, 0];
        unsafe { HeapSetInformation(null_mut(), HeapOptimizeResources, how.as_ptr().cast(), size_of_val(&how)) };
    }
}

#[cfg(target_os = "linux")]
mod here {
    use super::Duration;

    pub fn memory(pid: u32) -> Option<u64> {
        let s = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.trim().trim_end_matches("kB").trim().parse::<u64>().ok()).unwrap_or(0) * 1024;
        Some(get("RssAnon:") + get("VmSwap:"))
    }

    pub fn worked() -> Duration {
        super::used()
    }

    pub fn give_back() {
        #[cfg(target_env = "gnu")]
        unsafe {
            libc::malloc_trim(0);
        }
    }
}

#[cfg(target_os = "macos")]
mod here {
    use super::Duration;
    use std::ffi::c_void;

    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }

    pub fn memory(pid: u32) -> Option<u64> {
        unsafe {
            let mut i: libc::rusage_info_v2 = std::mem::zeroed();
            (libc::proc_pid_rusage(pid as i32, libc::RUSAGE_INFO_V2, (&raw mut i).cast()) == 0).then_some(i.ri_phys_footprint)
        }
    }

    pub fn worked() -> Duration {
        super::used()
    }

    pub fn give_back() {
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn used() -> Duration {
    unsafe {
        let mut u: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut u);
        let of = |t: libc::timeval| Duration::from_secs(t.tv_sec as u64) + Duration::from_micros(t.tv_usec as u64);
        of(u.ru_utime) + of(u.ru_stime)
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod here {
    use super::Duration;

    pub fn memory(_: u32) -> Option<u64> {
        None
    }
    pub fn worked() -> Duration {
        Duration::ZERO
    }
    pub fn give_back() {}
}
