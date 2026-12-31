//! macOS tells which paths below a folder have changed (FSEvents). On an iPhone nobody tells, but an app has only few
//! files there, so they are compared again and again.
//!
//! None of this has run on a Mac or an iPhone yet, it only compiles for them. What isn't Apple's own is used and tested on
//! the other systems: looking at what was reported, waiting for folders that were moved, comparing again and again.

pub(super) use super::stop::Stop;
use super::{Kept, poll};

pub(super) fn keep(k: &Kept) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if k.options.poll.is_none() {
        return told::keep(k);
    }
    poll(k)
}

#[cfg(target_os = "macos")]
mod told {
    use super::super::stop::Stop;
    use super::super::{How, Kept, Round, State};
    use rustc_hash::FxHashSet;
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr::{null, null_mut};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::time::Duration;

    #[repr(C)]
    struct Context {
        version: isize,
        info: *mut c_void,
        retain: *const c_void,
        release: *const c_void,
        describe: *const c_void,
    }

    type Told = extern "C" fn(*const c_void, *mut c_void, usize, *const *const c_char, *const u32, *const u64);

    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn FSEventStreamCreate(
            memory: *const c_void,
            told: Told,
            context: *const Context,
            paths: *const c_void,
            since: u64,
            wait: f64,
            flags: u32,
        ) -> *mut c_void;
        fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *mut c_void);
        fn FSEventStreamStart(stream: *mut c_void) -> u8;
        fn FSEventStreamStop(stream: *mut c_void);
        fn FSEventStreamInvalidate(stream: *mut c_void);
        fn FSEventStreamRelease(stream: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeArrayCallBacks: u8;
        fn CFStringCreateWithBytes(memory: *const c_void, text: *const u8, len: isize, kind: u32, external: u8) -> *const c_void;
        fn CFArrayCreate(memory: *const c_void, values: *const *const c_void, n: isize, calls: *const u8) -> *const c_void;
        fn CFRelease(what: *const c_void);
    }

    // Part of every program.
    unsafe extern "C" {
        fn dispatch_queue_create(name: *const c_char, how: *const c_void) -> *mut c_void;
        fn dispatch_sync_f(queue: *mut c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
        fn dispatch_release(what: *mut c_void);
    }

    const SINCE_NOW: u64 = u64::MAX;
    const UTF8: u32 = 0x0800_0100;
    /// Tell at once, tell if the root itself moves, tell of files and not only of folders.
    const HOW: u32 = 0x2 | 0x4 | 0x10;
    /// Everything below has to be read again; some were dropped, twice; the numbers have begun anew; the root has moved.
    const LOST: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x20;
    const RENAMED: u32 = 0x800;

    #[derive(Default)]
    struct Ear {
        heard: Mutex<Vec<(Vec<u8>, u32)>>,
        lost: AtomicBool,
        /// Where the paths begin that are told, without a `/` at the end.
        root: Vec<u8>,
        some: Option<Stop>,
    }

    extern "C" fn told(_: *const c_void, ear: *mut c_void, n: usize, paths: *const *const c_char, flags: *const u32, _: *const u64) {
        // It lives until the stream has ended.
        let ear = unsafe { &*(ear as *const Ear) };
        let mut l = ear.heard.lock().unwrap_or_else(|e| e.into_inner());
        for i in 0..n {
            let (p, f) = unsafe { (CStr::from_ptr(*paths.add(i)).to_bytes(), *flags.add(i)) };
            if f & LOST != 0 {
                ear.lost.store(true, Relaxed);
            }
            // The user's files are on a second disk that is shown as a part of the first.
            let p = p.strip_prefix(b"/System/Volumes/Data").filter(|p| p.starts_with(b"/") && ear.root.is_empty()).unwrap_or(p);
            if let Some(p) = p.strip_prefix(&ear.root[..]).and_then(|p| p.strip_prefix(b"/")).filter(|p| !p.is_empty()) {
                l.push((p.strip_suffix(b"/").unwrap_or(p).to_vec(), f));
            }
        }
        drop(l);
        if let Some(s) = &ear.some {
            s.wake();
        }
    }

    struct Stream {
        stream: *mut c_void,
        queue: *mut c_void,
    }

    impl Stream {
        fn new(root: &str, ear: &Ear) -> Option<Stream> {
            unsafe {
                let path = CFStringCreateWithBytes(null(), root.as_ptr(), root.len() as isize, UTF8, 0);
                if path.is_null() {
                    return None;
                }
                let paths = CFArrayCreate(null(), &path, 1, &raw const kCFTypeArrayCallBacks);
                let context = Context { version: 0, info: ear as *const Ear as *mut c_void, retain: null(), release: null(), describe: null() };
                let stream = FSEventStreamCreate(null(), told, &context, paths, SINCE_NOW, 0.05, HOW);
                CFRelease(paths);
                CFRelease(path);
                if stream.is_null() {
                    return None;
                }
                let queue = dispatch_queue_create(c"seekore".as_ptr(), null());
                FSEventStreamSetDispatchQueue(stream, queue);
                let s = Stream { stream, queue };
                (FSEventStreamStart(stream) != 0).then_some(s)
            }
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            extern "C" fn nothing(_: *mut c_void) {}
            unsafe {
                FSEventStreamStop(self.stream);
                FSEventStreamInvalidate(self.stream);
                // Whoever is telling something just now has finished after this.
                dispatch_sync_f(self.queue, null_mut(), nothing);
                FSEventStreamRelease(self.stream);
                dispatch_release(self.queue);
            }
        }
    }

    pub fn keep(k: &Kept) -> Result<(), String> {
        // The system says the real path, whatever the folder was called: /private/var for /var.
        let real = std::fs::canonicalize(&k.root).map_or(k.root.clone(), |p| p.to_string_lossy().into_owned());
        let root = real.trim_end_matches('/').as_bytes().to_vec();
        let ear = Ear { some: Some(Stop::new()?), root, ..Default::default() };
        // From before the first folder is read.
        let Some(_stream) = Stream::new(&k.root, &ear) else { return super::poll(k) };
        let w = k.read_all(&|_| {})?;
        k.put(w.disk);
        let mut r = Round::new(k, How { numbers: true, any_case: true, ..Default::default() })?;
        r.miss(&w.missed, |_| None);
        let mut ready = false;
        loop {
            // Both wake the same one, so that there is only one to wait for.
            let most = if !ready { 0 } else { r.pause(Duration::from_millis(500)).as_millis() as u64 };
            ear.some.as_ref().unwrap().wait(Duration::from_millis(most));
            if ear.lost.load(Relaxed) {
                k.lose_track();
            }
            if k.stopping() || k.again.load(Relaxed) || r.gone() {
                return Ok(());
            }
            let l = std::mem::take(&mut *ear.heard.lock().unwrap_or_else(|e| e.into_inner()));
            let quiet = l.is_empty();
            let mut lists: FxHashSet<u32> = Default::default();
            for (path, flags) in &l {
                let mut path = &path[..];
                // If its folder isn't known, the first one above it that is new brings all of it in.
                while let Some((who, name)) = r.place(path).or_else(|| {
                    path = &path[..path.iter().rposition(|c| *c == b'/')?];
                    None
                }) {
                    if flags & RENAMED != 0 {
                        // Names can differ in capitals only, which a look at one name wouldn't show.
                        lists.insert(who);
                    }
                    r.look(who, &name);
                    break;
                }
            }
            lists.into_iter().for_each(|who| r.list(who));
            r.finish();
            if !ready {
                ready = true;
                k.set_state(State::Ready);
            }
            if quiet && !r.waits() {
                k.has_nothing_to_do();
            }
            k.tidy(quiet, |to| r.renumber(to));
        }
    }
}
