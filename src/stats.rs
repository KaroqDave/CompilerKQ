//! Collect on the thread doing the work. Only merge at the end of a worker's
//! lifetime: a shared counter per allocation or token would distort -j builds.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum Metric {
    Read,
    Preprocess,
    Refill,
    Lookup,
    HeaderRead,
    Tokenize,
    Directive,
    Expand,
    Filter,
    Parse,
    Codegen,
    BodyCheck,
    HeaderCacheRead,
    HeaderCheck,
    ReplayCheck,
    ReplayRecord,
    Cache,
    CacheRead,
    CacheDecode,
    CachePack,
    CacheWrite,
    ObjectCheck,
    ObjectRead,
    ObjectHash,
    ObjectLookup,
    ObjectHeaders,
    ObjectWrite,
    Emit,
    Link,
    HeaderWrite,
    Write,
    InputBytes,
    Headers,
    HeaderHits,
    Replayed,
    Aliases,
    HeaderReused,
    PersistentHits,
    HeaderBytes,
    Tokens,
    Lookups,
    Expansions,
    Functions,
    Reused,
    Skipped,
    Capsules,
    HeaderMissing,
    HeaderInvalid,
    SnapshotInvalid,
    BodyMissing,
    BodyStateful,
    BodyContext,
    BodyChanged,
    BodyInvalid,
    CodeMissing,
    CodeChanged,
    CodeInvalid,
    ObjectMatch,
    ObjectRestored,
    ObjectMiss,
    ObjectClock,
    ObjectMismatch,
    Allocations,
    Reallocations,
}
use Metric::*;

const N: usize = Reallocations as usize + 1;
thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static LOCAL: [Cell<u64>; N] = const { [const { Cell::new(0) }; N] };
}
static TOTAL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

pub fn collect<T>(enabled: bool, work: impl FnOnce() -> T) -> T {
    if !enabled {
        return work();
    }
    ENABLED.set(true);
    let result = work();
    ENABLED.set(false);
    LOCAL.with(|local| {
        for (sum, value) in TOTAL.iter().zip(local) {
            sum.fetch_add(value.take(), Ordering::Relaxed);
        }
    });
    result
}

pub struct Timer(Metric, Option<Instant>);

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(start) = self.1 {
            self.0.add(start.elapsed().as_nanos() as usize);
        }
    }
}

impl Metric {
    #[inline]
    pub fn add(self, amount: usize) {
        if ENABLED.get() {
            LOCAL.with(|local| {
                let counter = &local[self as usize];
                counter.set(counter.get().wrapping_add(amount as u64));
            });
        }
    }

    #[inline]
    pub fn start(self) -> Timer {
        Timer(self, ENABLED.get().then(Instant::now))
    }

    #[inline]
    pub fn time<T>(self, work: impl FnOnce() -> T) -> T {
        let _timer = self.start();
        work()
    }

    // Subtract nested work on this worker only. In particular a body
    // comparison can refill the preprocessor's token buffer many times.
    #[inline]
    pub fn time_without<T>(self, children: &[Metric], work: impl FnOnce() -> T) -> T {
        if !ENABLED.get() {
            return work();
        }
        let nested = || {
            LOCAL.with(|local| {
                children
                    .iter()
                    .map(|&m| local[m as usize].get())
                    .sum::<u64>()
            })
        };
        let before = nested();
        let start = Instant::now();
        let result = work();
        let elapsed = start.elapsed().as_nanos() as u64;
        self.add(elapsed.saturating_sub(nested() - before) as usize);
        result
    }

    fn total(self) -> u64 {
        TOTAL[self as usize].load(Ordering::Relaxed)
    }
}

// Directives can expand macros and resolve and read headers. Charge that
// work only to its own timers. A child header is scanned after this returns.
#[inline]
pub fn time_directive<T>(work: impl FnOnce() -> T) -> T {
    Directive.time_without(&[Lookup, HeaderRead, Expand], work)
}

pub fn report(start: Instant) {
    let wall = start.elapsed().as_secs_f64() * 1e3;
    eprintln!("kqcc: stats (wall {wall:.3} ms)");
    eprintln!("  summed stage times (ms):");
    for (metric, label) in [
        (Read, "input read"),
        (Preprocess, "preprocessing"),
        (Lookup, "  header lookup"),
        (HeaderRead, "  header read"),
        (HeaderCacheRead, "    header cache read"),
        (HeaderCheck, "    header validation"),
        (ReplayCheck, "  header replay validation"),
        (ReplayRecord, "  header replay recording"),
        (Tokenize, "  line scanning and tokenisation"),
        (Directive, "  directives"),
        (Expand, "  macro expansion"),
        (Filter, "  system declarations"),
        (Parse, "parsing (includes on-demand lexing)"),
        (BodyCheck, "  function input validation"),
        (Codegen, "machine code"),
        (Cache, "function cache"),
        (CacheRead, "  function cache read"),
        (CacheDecode, "  function cache decode"),
        (CachePack, "  function cache encode"),
        (CacheWrite, "  function cache write"),
        (ObjectCheck, "whole-object validation"),
        (ObjectRead, "  object cache read"),
        (ObjectHash, "  object cache checksums"),
        (ObjectLookup, "  recorded header lookup"),
        (ObjectHeaders, "  recorded header read"),
        (ObjectWrite, "object cache write"),
        (Emit, "object/ELF generation"),
        (Link, "linking"),
        (HeaderWrite, "header cache write"),
        (Write, "output write"),
    ] {
        let nanos = match metric {
            Cache => {
                Cache.total()
                    + CacheRead.total()
                    + CacheDecode.total()
                    + CachePack.total()
                    + CacheWrite.total()
            }
            Preprocess => metric.total() + Refill.total(),
            Parse => metric.total().saturating_sub(Refill.total()),
            _ => metric.total(),
        };
        eprintln!("    {label}: {:.3}", nanos as f64 / 1e6);
    }
    for (metric, label) in [
        (InputBytes, "input bytes"),
        (Headers, "headers read"),
        (HeaderHits, "header cache hits"),
        (HeaderReused, "validation reads reused"),
        (PersistentHits, "persistent header hits"),
        (Replayed, "headers replayed"),
        (Aliases, "typedefs replayed"),
        (HeaderBytes, "header bytes"),
        (Tokens, "tokens scanned"),
        (Lookups, "macro lookups"),
        (Expansions, "macro expansions"),
        (Functions, "functions emitted"),
        (Reused, "functions reused"),
        (Skipped, "function bodies skipped"),
        (Capsules, "capsules reused"),
        (HeaderMissing, "header misses (unavailable)"),
        (HeaderInvalid, "header misses (invalid or stale)"),
        (SnapshotInvalid, "rejected function snapshots"),
        (BodyMissing, "body misses (no entry)"),
        (BodyStateful, "body misses (stateful)"),
        (BodyContext, "body misses (declarations)"),
        (BodyChanged, "body misses (input)"),
        (BodyInvalid, "body misses (invalid references)"),
        (CodeMissing, "code misses (no entry)"),
        (CodeChanged, "code misses (key)"),
        (CodeInvalid, "code misses (relocations)"),
        (ObjectMatch, "whole-object matches"),
        (ObjectRestored, "objects restored"),
        (ObjectMiss, "whole-object misses"),
        (ObjectClock, "whole-object time-dependent"),
        (ObjectMismatch, "whole-object mismatches"),
        (Allocations, "allocations"),
        (Reallocations, "reallocations"),
    ] {
        eprintln!("  {label}: {}", metric.total());
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status.lines().find_map(|s| s.strip_prefix("VmHWM:"));
    eprintln!("  peak RSS: {}", peak.map_or("unavailable", str::trim));
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
struct CountingAllocator;

// SAFETY: forward each request unchanged to System, including zeroing and
// alignment. The counters use only const-initialised, destructor-free native
// TLS on x86-64 Linux. They cannot allocate, unwind or re-enter the allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Allocations.add(1);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Allocations.add(1);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Reallocations.add(1);
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
