#![allow(clippy::inline_always, reason = "perf")]

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::Ordering::Relaxed;
use core::sync::atomic::{AtomicU64, AtomicUsize};

use orx_parallel_wasm_allocator::WasmParallelAllocator;

pub struct TrackingAlloc<const N: usize> {
    inner: WasmParallelAllocator<N>,

    current: AtomicUsize,
    peak:    AtomicUsize,

    allocated: AtomicU64,
    freed:     AtomicU64,

    alloc_count:   AtomicU64,
    dealloc_count: AtomicU64,
    realloc_count: AtomicU64,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
    serde::Deserialize,
    serde::Serialize,
    tsify::Tsify,
)]
#[serde(rename_all = "camelCase")]
pub struct AllocStats {
    pub allocated: u64,
    pub freed:     u64,

    pub current: usize,
    pub peak:    usize,

    pub alloc_count:   u64,
    pub dealloc_count: u64,
    pub realloc_count: u64,
}

impl<const N: usize> TrackingAlloc<N> {
    pub const fn new() -> Self {
        Self {
            inner: WasmParallelAllocator::new(),

            current: AtomicUsize::new(0),
            peak:    AtomicUsize::new(0),

            allocated: AtomicU64::new(0),
            freed:     AtomicU64::new(0),

            alloc_count:   AtomicU64::new(0),
            dealloc_count: AtomicU64::new(0),
            realloc_count: AtomicU64::new(0),
        }
    }

    #[inline]
    fn track_alloc(&self, size: usize) {
        self.allocated.fetch_add(size as u64, Relaxed);
        self.alloc_count.fetch_add(1, Relaxed);

        let current = self.current.fetch_add(size, Relaxed) + size;
        self.update_peak(current);
    }

    #[inline]
    fn track_free(&self, size: usize) {
        self.freed.fetch_add(size as u64, Relaxed);
        self.dealloc_count.fetch_add(1, Relaxed);
        self.current.fetch_sub(size, Relaxed);
    }

    #[inline]
    fn update_peak(&self, current: usize) {
        let mut peak = self.peak.load(Relaxed);

        while current > peak {
            match self.peak.compare_exchange_weak(peak, current, Relaxed, Relaxed) {
                Ok(_) => break,
                Err(actual) => peak = actual,
            }
        }
    }

    #[inline]
    pub fn stats(&self) -> AllocStats {
        AllocStats {
            current: self.current.load(Relaxed),
            peak:    self.peak.load(Relaxed),

            allocated: self.allocated.load(Relaxed),
            freed:     self.freed.load(Relaxed),

            alloc_count:   self.alloc_count.load(Relaxed),
            dealloc_count: self.dealloc_count.load(Relaxed),
            realloc_count: self.realloc_count.load(Relaxed),
        }
    }
}

// SAFETY:
// - `inner` is a thread-safe `GlobalAlloc` implementation.
// - All allocation operations are forwarded with their original pointer/layout.
// - Tracking uses atomics, so concurrent calls are data-race-free.
// - Tracking does not modify pointers, layouts, or allocation lifetimes.
unsafe impl<const N: usize> GlobalAlloc for TrackingAlloc<N> {
    #[inline(always)]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Delegates allocation to orx, which handles synchronization.
        let ptr = unsafe { self.inner.alloc(layout) };

        if !ptr.is_null() {
            self.track_alloc(layout.size());
        }

        ptr
    }

    #[inline(always)]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.track_free(layout.size());

        // SAFETY: Caller guarantees ptr and layout describe a live allocation.
        unsafe { self.inner.dealloc(ptr, layout) };
    }

    #[inline(always)]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: Caller guarantees ptr and layout describe a live allocation.
        let new_ptr = unsafe { self.inner.realloc(ptr, layout, new_size) };

        if !new_ptr.is_null() {
            self.realloc_count.fetch_add(1, Relaxed);

            let old_size = layout.size();

            if new_size > old_size {
                let delta = new_size - old_size;
                self.allocated.fetch_add(delta as u64, Relaxed);

                let current = self.current.fetch_add(delta, Relaxed) + delta;
                self.update_peak(current);
            } else if old_size > new_size {
                let delta = old_size - new_size;
                self.freed.fetch_add(delta as u64, Relaxed);
                self.current.fetch_sub(delta, Relaxed);
            }
        }

        new_ptr
    }
}
