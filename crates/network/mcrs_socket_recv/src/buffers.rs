use std::io;
use std::ptr;
use std::slice;

use io_uring::Submitter;
use io_uring::types::BufRingEntry;

const COUNT: u16 = 4096;
const SIZE: usize = 512;
const PAGES: usize = COUNT as usize * size_of::<BufRingEntry>() / size_of::<Page>();

#[repr(C, align(4096))]
struct Page([u8; 4096]);

pub(crate) struct Buffers {
    entries: *mut BufRingEntry,
    bytes: *mut u8,
    tail: u16,
}

impl Buffers {
    pub(crate) const GROUP: u16 = 0;

    pub(crate) fn new() -> Self {
        let entries: Box<[Page]> = (0..PAGES).map(|_| Page([0; 4096])).collect();
        let bytes = vec![0u8; usize::from(COUNT) * SIZE].into_boxed_slice();
        let mut buffers = Self {
            entries: Box::into_raw(entries).cast(),
            bytes: Box::into_raw(bytes).cast(),
            tail: 0,
        };
        for id in 0..COUNT {
            buffers.give(id);
        }
        buffers.publish();
        buffers
    }

    pub(crate) fn register(&self, submitter: &Submitter<'_>) -> io::Result<()> {
        // SAFETY: `Ring` frees the buffers only after the kernel has canceled each request.
        unsafe {
            submitter.register_buf_ring_with_flags(self.entries as u64, COUNT, Self::GROUP, 0)
        }
    }

    pub(crate) fn give(&mut self, id: u16) {
        let slot = usize::from(self.tail % COUNT);
        let start = usize::from(id % COUNT) * SIZE;
        // SAFETY: `slot` and `start` are in the two allocations. The kernel does not read an entry
        // at or after the published tail, so this reference is the only one.
        unsafe {
            let entry = &mut *self.entries.add(slot);
            entry.set_addr(self.bytes.add(start) as u64);
            entry.set_len(SIZE as u32);
            entry.set_bid(id);
        }
        self.tail = self.tail.wrapping_add(1);
    }

    pub(crate) fn publish(&self) {
        // SAFETY: `entries` is the base of the ring, and each entry below the tail is complete.
        unsafe { BufRingEntry::publish_tail(self.entries, self.tail) };
    }

    pub(crate) fn bytes(&self, id: u16, len: usize) -> &[u8] {
        let start = usize::from(id % COUNT) * SIZE;
        // SAFETY: the range is in the allocation. The kernel gave this buffer back with its
        // completion and does not write it again before `give`, which needs `&mut self`.
        unsafe { slice::from_raw_parts(self.bytes.add(start), len.min(SIZE)) }
    }

    pub(crate) fn free(self) {
        let entries = ptr::slice_from_raw_parts_mut(self.entries.cast::<Page>(), PAGES);
        let bytes = ptr::slice_from_raw_parts_mut(self.bytes, usize::from(COUNT) * SIZE);
        // SAFETY: `new` made both pointers from boxes of these lengths, and `self` is the only
        // owner.
        unsafe {
            drop(Box::from_raw(entries));
            drop(Box::from_raw(bytes));
        }
    }
}
