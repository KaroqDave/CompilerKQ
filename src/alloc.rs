//! Serve small blocks from chunks that the kernel maps all at once. A
//! compilation lives for a few milliseconds, and taking a page fault for
//! every 4 KiB would be a large part of that.
//!
//! Each thread owns its chunk and its lists of free blocks. A block can be
//! freed on another thread and then stays there. The chunks last as long
//! as the process.
//!
//! Large blocks get a mapping of their own with room to grow in place and
//! huge pages if the kernel has them. Filling 7 MB of source text and 10 MB
//! of machine code takes thousands of page faults otherwise.
use crate::linux;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr::null_mut;

const ALIGN: usize = 16;
// Steps of 16 bytes up to this size, then four steps per power of two.
const FINE: usize = 1 << 10;
const MAX: usize = 64 << 10;
const CLASSES: usize = FINE / ALIGN + 4 * (MAX / FINE).ilog2() as usize;
// Mapping fills a chunk with zeros, so a large one would waste more time
// on a small input than the calls it saves on a big one.
const CHUNK: usize = 128 << 10;
// A thread that has used this many is working on a big input.
const CHUNKS: usize = 8;

// With 1 MiB, big files and builds with a cache were slower.
const LARGE: usize = 1 << 18;
const HUGE: usize = 1 << 30;

// The bytes mapped for a large block: a power of four times 4 MiB.
fn region(size: usize) -> Option<usize> {
    if !(LARGE..=HUGE).contains(&size) {
        return None;
    }
    let power = (size - 1).ilog2().max(21) + 1;
    Some(1 << (power + power % 2))
}

// Other blocks of more than MAX bytes come from the system allocator.
unsafe fn alloc_big(layout: Layout) -> *mut u8 {
    match region(layout.size()) {
        Some(bytes) if layout.align() <= linux::HUGE_PAGE => linux::map_huge(bytes),
        _ => unsafe { System.alloc(layout) },
    }
}

unsafe fn dealloc_big(block: *mut u8, layout: Layout) {
    match region(layout.size()) {
        Some(bytes) if layout.align() <= linux::HUGE_PAGE => linux::unmap(block, bytes),
        _ => unsafe { System.dealloc(block, layout) },
    }
}

#[derive(Clone, Copy)]
struct Class {
    index: usize,
    size: usize,
}

const fn class(size: usize) -> Class {
    let last = size - 1;
    if size <= FINE {
        return Class {
            index: last / ALIGN,
            size: (last / ALIGN + 1) * ALIGN,
        };
    }
    let power = last.ilog2() as usize;
    let shift = power - 2;
    let step = last >> shift;
    Class {
        index: FINE / ALIGN + (power - FINE.ilog2() as usize) * 4 + step - 4,
        size: (step + 1) << shift,
    }
}

struct Local {
    free: [Cell<*mut u8>; CLASSES],
    next: Cell<*mut u8>,
    left: Cell<usize>,
    chunks: Cell<usize>,
}

thread_local! {
    static LOCAL: Local = const {
        Local {
            free: [const { Cell::new(null_mut()) }; CLASSES],
            next: Cell::new(null_mut()),
            left: Cell::new(0),
            chunks: Cell::new(0),
        }
    };
}

pub struct Chunks;

fn small(layout: Layout) -> bool {
    layout.align() <= ALIGN && layout.size() <= MAX
}

impl Local {
    fn take(&self, class: Class) -> *mut u8 {
        let list = &self.free[class.index];
        let block = list.get();
        if !block.is_null() {
            // SAFETY: A free block starts with the address of the next one.
            list.set(unsafe { block.cast::<*mut u8>().read() });
            return block;
        }
        if self.left.get() < class.size && !self.grow() {
            return null_mut();
        }
        let block = self.next.get();
        // SAFETY: The chunk has at least this many bytes left.
        self.next.set(unsafe { block.add(class.size) });
        self.left.set(self.left.get() - class.size);
        block
    }

    #[cold]
    fn grow(&self) -> bool {
        let (chunk, size) = if self.chunks.get() < CHUNKS {
            (linux::map_pages(CHUNK), CHUNK)
        } else {
            (linux::map_huge(linux::HUGE_PAGE), linux::HUGE_PAGE)
        };
        if chunk.is_null() {
            return false;
        }
        self.chunks.set(self.chunks.get() + 1);
        self.next.set(chunk);
        self.left.set(size);
        true
    }

    fn put(&self, block: *mut u8, class: Class) {
        let list = &self.free[class.index];
        // SAFETY: The caller gave up a block of this class, which has room
        // for an address and is aligned for one.
        unsafe { block.cast::<*mut u8>().write(list.get()) };
        list.set(block);
    }

    // The newest block can grow where it is.
    fn extend(&self, block: *mut u8, old: Class, new: Class) -> bool {
        let Some(more) = new.size.checked_sub(old.size) else {
            return false;
        };
        if block.wrapping_add(old.size) != self.next.get() || more > self.left.get() {
            return false;
        }
        self.next.set(self.next.get().wrapping_add(more));
        self.left.set(self.left.get() - more);
        true
    }
}

// SAFETY: Every block has the size and alignment of its class, and the
// layout alone decides whether a block belongs to this allocator or to
// System. LOCAL needs no destructor, so it works for a thread's whole life.
unsafe impl GlobalAlloc for Chunks {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if small(layout) {
            LOCAL.with(|local| local.take(class(layout.size())))
        } else {
            unsafe { alloc_big(layout) }
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !small(layout) {
            // New mappings are zero already.
            return match region(layout.size()) {
                Some(_) => unsafe { alloc_big(layout) },
                None => unsafe { System.alloc_zeroed(layout) },
            };
        }
        let block = unsafe { self.alloc(layout) };
        if !block.is_null() {
            unsafe { block.write_bytes(0, layout.size()) };
        }
        block
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: The caller promises that this is a valid layout.
        let new = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        match (small(layout), small(new)) {
            (false, false) => match (region(layout.size()), region(size)) {
                (None, None) => return unsafe { System.realloc(block, layout, size) },
                (from, to) if from == to && layout.align() <= linux::HUGE_PAGE => return block,
                _ => {}
            },
            (true, true) => {
                let (from, to) = (class(layout.size()), class(size));
                if from.index == to.index || LOCAL.with(|local| local.extend(block, from, to)) {
                    return block;
                }
            }
            _ => {}
        }
        unsafe {
            let copy = self.alloc(new);
            if !copy.is_null() {
                copy.copy_from_nonoverlapping(block, layout.size().min(size));
                self.dealloc(block, layout);
            }
            copy
        }
    }

    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if small(layout) {
            LOCAL.with(|local| local.put(block, class(layout.size())));
        } else {
            unsafe { dealloc_big(block, layout) }
        }
    }
}

#[test]
fn classes_fit_every_size() {
    let mut last = class(1);
    assert_eq!(last.index, 0);
    for size in 1..=MAX {
        let class = class(size);
        assert!(class.size >= size && class.size % ALIGN == 0);
        assert!(class.size - size < 16.max(size / 4), "{size}");
        if class.index != last.index {
            assert_eq!(class.index, last.index + 1);
            assert_eq!(size, last.size + 1);
        }
        last = class;
    }
    assert_eq!(last.index, CLASSES - 1);
    assert_eq!(last.size, MAX);
}

#[test]
fn large_blocks_grow_in_place() {
    for (size, bytes) in [
        (LARGE - 1, None),
        (LARGE, Some(4 << 20)),
        (4 << 20, Some(4 << 20)),
        ((4 << 20) + 1, Some(16 << 20)),
        ((16 << 20) + 1, Some(64 << 20)),
        (HUGE, Some(HUGE)),
        (HUGE + 1, None),
    ] {
        assert_eq!(region(size), bytes, "{size}");
    }
    let mut block = Vec::<u8>::with_capacity(5 << 20);
    let start = block.as_ptr();
    assert!(start.addr() % linux::HUGE_PAGE == 0);
    block.resize(5 << 20, 1);
    block.reserve_exact(9 << 20);
    assert_eq!(block.as_ptr(), start);
    block.resize(20 << 20, 1);
    assert!(block.iter().all(|&b| b == 1));
    block.truncate(LARGE / 2);
    block.shrink_to_fit();
    assert!(block.len() == LARGE / 2 && block.iter().all(|&b| b == 1));
    assert!(vec![0u8; 3 << 20].iter().all(|&b| b == 0));
}

#[test]
fn blocks_keep_their_contents_across_sizes_and_threads() {
    let check = |seed: usize| {
        let mut blocks = Vec::<Vec<u8>>::new();
        for i in 0..4000 {
            let fill = (i * 7 + seed) as u8;
            let size = (i * 7919 + seed) % if i % 50 == 0 { 3 * MAX } else { 700 };
            blocks.push(vec![fill; size + 1]);
            if i % 3 == 0 {
                let at = (i * 31) % blocks.len();
                let mut block = blocks.swap_remove(at);
                let fill = block[0];
                block.resize(block.len() * 3, fill);
                assert!(block.iter().all(|&b| b == fill));
                block.truncate(block.len() / 7 + 1);
                block.shrink_to_fit();
                blocks.push(block);
            }
            if i % 5 == 0 {
                blocks.swap_remove((i * 13) % blocks.len());
            }
        }
        assert!(blocks.iter().all(|b| b.iter().all(|&x| x == b[0])));
        assert!(vec![0u8; 40_000].iter().all(|&b| b == 0));
        blocks
    };
    // Free each thread's blocks on this one.
    let workers = [1, 2, 3].map(|seed| std::thread::spawn(move || check(seed)));
    let blocks = workers.map(|worker| worker.join().unwrap());
    check(4);
    drop(blocks);
    check(5);
}
