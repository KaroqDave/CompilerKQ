//! Serve small blocks from chunks that the kernel maps all at once. A
//! compilation lives for a few milliseconds, and taking a page fault for
//! every 4 KiB would be a large part of that.
//!
//! Each thread owns its chunk and its lists of free blocks. A block can be
//! freed on another thread and then stays there. The chunks last as long
//! as the process.
use crate::linux;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr::null_mut;

const ALIGN: usize = 16;
// Steps of 16 bytes up to this size, then four steps per power of two.
const FINE: usize = 1 << 10;
const MAX: usize = 64 << 10;
const CLASSES: usize = FINE / ALIGN + 4 * (MAX / FINE).ilog2() as usize;
const FIRST_CHUNK: usize = 128 << 10;
const MAX_CHUNK: usize = 1 << 20;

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
    chunk: Cell<usize>,
}

thread_local! {
    static LOCAL: Local = const {
        Local {
            free: [const { Cell::new(null_mut()) }; CLASSES],
            next: Cell::new(null_mut()),
            left: Cell::new(0),
            chunk: Cell::new(FIRST_CHUNK),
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
        let size = self.chunk.get();
        let chunk = linux::map_pages(size);
        if chunk.is_null() {
            return false;
        }
        self.next.set(chunk);
        self.left.set(size);
        self.chunk.set((size * 2).min(MAX_CHUNK));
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
            unsafe { System.alloc(layout) }
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !small(layout) {
            return unsafe { System.alloc_zeroed(layout) };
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
            (false, false) => return unsafe { System.realloc(block, layout, size) },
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
            unsafe { System.dealloc(block, layout) }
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
