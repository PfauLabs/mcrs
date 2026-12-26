use std::io;
use std::ptr;
use std::slice;

use io_uring::Submitter;
use io_uring::types::BufRingEntry;
use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous, munmap};

const SIZE: usize = 512;
const COUNT: usize = Group::Common.count() as usize + Group::Flood.count() as usize;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Common,
    Flood,
}

impl Group {
    const fn count(self) -> u16 {
        match self {
            Self::Common => 2048,
            Self::Flood => 256,
        }
    }

    const fn ring_size(self) -> usize {
        self.count() as usize * size_of::<BufRingEntry>()
    }

    pub(crate) const fn id(self) -> u16 {
        match self {
            Self::Common => 0,
            Self::Flood => 1,
        }
    }
}

pub(crate) struct Buffers {
    common: Entries,
    flood: Entries,
    bytes: *mut u8,
}

impl Buffers {
    pub(crate) fn new() -> io::Result<Self> {
        let common = Entries::new(Group::Common)?;
        let flood = match Entries::new(Group::Flood) {
            Ok(flood) => flood,
            Err(error) => {
                common.free();
                return Err(error);
            }
        };
        let bytes = vec![0u8; COUNT * SIZE].into_boxed_slice();
        let mut buffers = Self {
            common,
            flood,
            bytes: Box::into_raw(bytes).cast(),
        };
        for id in 0..COUNT as u16 {
            buffers.give(id);
        }
        buffers.publish();
        Ok(buffers)
    }

    pub(crate) fn register(&self, submitter: &Submitter<'_>) -> io::Result<()> {
        self.common.register(submitter)?;
        self.flood.register(submitter)
    }

    pub(crate) fn give(&mut self, id: u16) {
        let bytes = self.start(id);
        if id < Group::Common.count() {
            self.common.give(id, bytes);
        } else {
            self.flood.give(id, bytes);
        }
    }

    pub(crate) fn publish(&self) {
        self.common.publish();
        self.flood.publish();
    }

    fn start(&self, id: u16) -> *mut u8 {
        let start = usize::from(id) % COUNT * SIZE;
        // SAFETY: `start` is in the allocation of `COUNT` buffers.
        unsafe { self.bytes.add(start) }
    }

    pub(crate) fn bytes(&self, id: u16, len: usize) -> &[u8] {
        // SAFETY: the range is in the allocation. The kernel gave this buffer back with its
        // completion and does not write it again before `give`, which needs `&mut self`.
        unsafe { slice::from_raw_parts(self.start(id), len.min(SIZE)) }
    }

    pub(crate) fn free(self) {
        self.common.free();
        self.flood.free();
        let bytes = ptr::slice_from_raw_parts_mut(self.bytes, COUNT * SIZE);
        // SAFETY: `new` made the pointer from a box of this length, and `self` is the only owner.
        unsafe { drop(Box::from_raw(bytes)) };
    }
}

struct Entries {
    group: Group,
    base: *mut BufRingEntry,
    tail: u16,
}

impl Entries {
    fn new(group: Group) -> io::Result<Self> {
        // SAFETY: without a requested address, the kernel puts the mapping in unused memory.
        let base = unsafe {
            mmap_anonymous(
                ptr::null_mut(),
                group.ring_size(),
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE,
            )
        }?;
        Ok(Self {
            group,
            base: base.cast(),
            tail: 0,
        })
    }

    fn register(&self, submitter: &Submitter<'_>) -> io::Result<()> {
        // SAFETY: `Ring` frees the buffers only after the kernel has canceled each request.
        unsafe {
            submitter.register_buf_ring_with_flags(
                self.base as u64,
                self.group.count(),
                self.group.id(),
                0,
            )
        }
    }

    fn give(&mut self, id: u16, bytes: *mut u8) {
        let slot = usize::from(self.tail % self.group.count());
        // SAFETY: `slot` is in the allocation. The kernel does not read an entry at or after the
        // published tail, so this reference is the only one.
        let entry = unsafe { &mut *self.base.add(slot) };
        entry.set_addr(bytes as u64);
        entry.set_len(SIZE as u32);
        entry.set_bid(id);
        self.tail = self.tail.wrapping_add(1);
    }

    fn publish(&self) {
        // SAFETY: `base` is the base of the ring, and each entry below the tail is complete.
        unsafe { BufRingEntry::publish_tail(self.base, self.tail) };
    }

    fn free(self) {
        // SAFETY: `new` made a mapping of this length, and `self` is the only owner.
        let _ = unsafe { munmap(self.base.cast(), self.group.ring_size()) };
    }
}
