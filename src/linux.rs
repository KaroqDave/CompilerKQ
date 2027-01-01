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
    fn fstatfs(file: c_int, info: *mut [i64; 16]) -> c_int;
    fn getrlimit(resource: c_int, limit: *mut Limit) -> c_int;
    fn setrlimit(resource: c_int, limit: *const Limit) -> c_int;
    fn mmap(
        start: *mut u8,
        size: usize,
        access: c_int,
        flags: c_int,
        file: c_int,
        offset: i64,
    ) -> *mut u8;
    fn munmap(start: *mut u8, size: usize) -> c_int;
    fn madvise(start: *mut u8, size: usize, advice: c_int) -> c_int;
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

// Filesystems that update the change time in the kernel on every write.
pub fn local_filesystem(file: &File) -> bool {
    const TYPES: [i64; 9] = [
        0xef53,     // ext2, ext3 and ext4
        0x9123683e, // btrfs
        0x58465342, // xfs
        0x01021994, // tmpfs
        0x858458f6, // ramfs
        0x794c7630, // overlayfs
        0x2fc12fc1, // zfs
        0xf2f52010, // f2fs
        0xca451a4e, // bcachefs
    ];
    // struct statfs starts with f_type and takes 120 bytes on x86-64.
    let mut info = [0; 16];
    // SAFETY: The buffer is large enough and lives across the call, and
    // the open descriptor is borrowed for it.
    let result = unsafe { fstatfs(file.as_raw_fd(), &mut info) };
    result == 0 && TYPES.contains(&info[0])
}

/// Map zeroed memory and all of its pages, or return null.
pub fn map_pages(size: usize) -> *mut u8 {
    const MAP_POPULATE: c_int = 0x8000;
    map(size, MAP_POPULATE)
}

fn map(size: usize, flags: c_int) -> *mut u8 {
    const PROT_READ_WRITE: c_int = 1 | 2;
    const MAP_PRIVATE_ANONYMOUS: c_int = 0x02 | 0x20;
    // SAFETY: A new anonymous mapping cannot overlap anything in use.
    let start = unsafe {
        mmap(
            std::ptr::null_mut(),
            size,
            PROT_READ_WRITE,
            MAP_PRIVATE_ANONYMOUS | flags,
            -1,
            0,
        )
    };
    if start.addr() == usize::MAX {
        std::ptr::null_mut()
    } else {
        start
    }
}

pub const HUGE_PAGE: usize = 2 << 20;

/// Map zeroed memory that the kernel may back with huge pages, or return
/// null. `size` is a multiple of `HUGE_PAGE`. Untouched pages cost nothing.
pub fn map_huge(size: usize) -> *mut u8 {
    const MAP_NORESERVE: c_int = 0x4000;
    const MADV_HUGEPAGE: c_int = 14;
    let mut start = map(size, MAP_NORESERVE);
    let skip = start.align_offset(HUGE_PAGE);
    if skip != 0 {
        // Newer kernels align such mappings. Cut one out of a larger
        // mapping for the others.
        unmap(start, size);
        let whole = map(size + HUGE_PAGE, MAP_NORESERVE);
        if whole.is_null() {
            return whole;
        }
        let skip = whole.align_offset(HUGE_PAGE);
        start = whole.wrapping_add(skip);
        if skip != 0 {
            unmap(whole, skip);
        }
        unmap(start.wrapping_add(size), HUGE_PAGE - skip);
    }
    if !start.is_null() {
        // SAFETY: The range was just mapped. Ordinary pages do as well if
        // the kernel declines.
        unsafe { madvise(start, size, MADV_HUGEPAGE) };
    }
    start
}

pub fn unmap(start: *mut u8, size: usize) {
    // SAFETY: Callers pass a range that they mapped and no longer use.
    unsafe { munmap(start, size) };
}

pub const O_TMPFILE: c_int = 0o20200000;
pub const O_NOFOLLOW: c_int = 0o400000;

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
