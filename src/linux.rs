//! x86-64 Linux interfaces not exposed by the standard library.
use std::ffi::{CString, c_char, c_int};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[repr(C)]
struct Limit {
    soft: usize,
    hard: usize,
}

unsafe extern "C" {
    fn getrlimit(resource: c_int, limit: *mut Limit) -> c_int;
    fn setrlimit(resource: c_int, limit: *const Limit) -> c_int;
    fn linkat(
        old: c_int,
        from: *const c_char,
        new: c_int,
        to: *const c_char,
        flags: c_int,
    ) -> c_int;
}

// The driver is a short-lived process. Leave the hard limit unchanged,
// and fall back to a worker stack if the soft limit cannot be raised.
pub fn compiler_stack(size: usize) -> bool {
    const RLIMIT_STACK: c_int = 3;
    let mut limit = Limit { soft: 0, hard: 0 };
    // SAFETY: Limit has the x86-64 Linux rlimit layout and lives across
    // both calls. No worker has been started at this point.
    unsafe {
        if getrlimit(RLIMIT_STACK, &mut limit) != 0 || limit.hard < size {
            return false;
        }
        if limit.soft >= size {
            return true;
        }
        limit.soft = size;
        setrlimit(RLIMIT_STACK, &limit) == 0
    }
}

pub const O_TMPFILE: c_int = 0o20200000;

pub fn name_file(file: &File, path: &Path) -> io::Result<()> {
    const AT_FDCWD: c_int = -100;
    const AT_EMPTY_PATH: c_int = 0x1000;
    let name = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: Both strings are NUL-terminated and the open descriptor
    // is borrowed for the call. linkat never replaces an existing name.
    let result = unsafe {
        linkat(
            file.as_raw_fd(),
            c"".as_ptr(),
            AT_FDCWD,
            name.as_ptr(),
            AT_EMPTY_PATH,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
