//! Named shared memory for handing video frames to the shell without pushing
//! them through the pipe: a page-file-backed file mapping on Windows, a POSIX
//! shared-memory object (/dev/shm) on Linux and other Unix systems.

#[cfg(windows)]
pub use win::Shm;
#[cfg(unix)]
pub use unix::Shm;

#[cfg(windows)]
mod win {
    use std::io;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile};

    pub struct Shm {
        handle: HANDLE,
        ptr: *mut u8,
        len: usize,
    }

    unsafe impl Send for Shm {}

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    impl Shm {
        pub fn create(name: &str, len: usize) -> io::Result<Shm> {
            let n = wide(name);
            let handle = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, (len as u64 >> 32) as u32, len as u32, n.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Self::map(handle, len)
        }

        pub fn open(name: &str, len: usize) -> io::Result<Shm> {
            let n = wide(name);
            let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, n.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Self::map(handle, len)
        }

        fn map(handle: HANDLE, len: usize) -> io::Result<Shm> {
            let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) };
            if view.Value.is_null() {
                let e = io::Error::last_os_error();
                unsafe { CloseHandle(handle) };
                return Err(e);
            }
            Ok(Shm { handle, ptr: view.Value as *mut u8, len })
        }

        pub fn bytes(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }

        pub fn bytes_mut(&mut self) -> &mut [u8] {
            unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
        }
    }

    impl Drop for Shm {
        fn drop(&mut self) {
            unsafe {
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.ptr as *mut _ });
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::ffi::CString;
    use std::io;

    pub struct Shm {
        ptr: *mut u8,
        len: usize,
        /// Set on the side that created the object, which removes it at the end.
        unlink: Option<CString>,
    }

    unsafe impl Send for Shm {}

    /// "Local\\ab-video-1-2x3" (a Windows name) becomes "/ab-video-1-2x3".
    fn posix_name(name: &str) -> io::Result<CString> {
        let last = name.rsplit(['\\', '/']).next().unwrap_or(name);
        CString::new(format!("/{last}")).map_err(io::Error::other)
    }

    impl Shm {
        pub fn create(name: &str, len: usize) -> io::Result<Shm> {
            let n = posix_name(name)?;
            let fd = unsafe { libc::shm_open(n.as_ptr(), libc::O_CREAT | libc::O_EXCL | libc::O_RDWR, 0o600) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            if unsafe { libc::ftruncate(fd, len as libc::off_t) } != 0 {
                let e = io::Error::last_os_error();
                unsafe {
                    libc::close(fd);
                    libc::shm_unlink(n.as_ptr());
                }
                return Err(e);
            }
            Self::map(fd, len, Some(n))
        }

        pub fn open(name: &str, len: usize) -> io::Result<Shm> {
            let n = posix_name(name)?;
            let fd = unsafe { libc::shm_open(n.as_ptr(), libc::O_RDWR, 0) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            Self::map(fd, len, None)
        }

        fn map(fd: libc::c_int, len: usize, unlink: Option<CString>) -> io::Result<Shm> {
            let ptr = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0) };
            let e = io::Error::last_os_error();
            unsafe { libc::close(fd) };
            if ptr == libc::MAP_FAILED {
                if let Some(n) = &unlink {
                    unsafe { libc::shm_unlink(n.as_ptr()) };
                }
                return Err(e);
            }
            Ok(Shm { ptr: ptr as *mut u8, len, unlink })
        }

        pub fn bytes(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }

        pub fn bytes_mut(&mut self) -> &mut [u8] {
            unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
        }
    }

    impl Drop for Shm {
        fn drop(&mut self) {
            unsafe {
                libc::munmap(self.ptr as *mut libc::c_void, self.len);
                if let Some(n) = &self.unlink {
                    libc::shm_unlink(n.as_ptr());
                }
            }
        }
    }
}
