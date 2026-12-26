use std::collections::hash_map::Entry;
use std::hash::{BuildHasher, BuildHasherDefault};

use bytes::Bytes;
use rustc_hash::{FxHashMap, FxHasher};

const MAX_COMPARED_BYTES: usize = 8 * 1024;

#[derive(Default)]
pub(crate) struct EqualPackets(FxHashMap<u64, Bytes>);

impl EqualPackets {
    pub(crate) fn first_equal(&mut self, packet: Bytes) -> Bytes {
        if packet.len() > MAX_COMPARED_BYTES {
            return packet;
        }
        let first = self
            .0
            .entry(content_hash(&packet))
            .or_insert_with(|| packet.clone());
        if *first == packet {
            first.clone()
        } else {
            packet
        }
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

fn content_hash(bytes: &[u8]) -> u64 {
    BuildHasherDefault::<FxHasher>::default().hash_one(bytes)
}

const MAX_KEPT_BYTES: usize = 4 * 1024 * 1024;
const IDLE_FLUSHES: u32 = 1200;

#[derive(Default)]
pub(crate) struct KeptRuns {
    runs: FxHashMap<u64, KeptRun>,
    flush: u32,
}

struct KeptRun {
    records: Bytes,
    used: u32,
}

impl KeptRuns {
    pub(crate) fn first_equal(&mut self, records: &[u8]) -> Bytes {
        let used = self.flush;
        match self.runs.entry(content_hash(records)) {
            Entry::Occupied(entry) => {
                let run = entry.into_mut();
                if *run.records != *records {
                    return Bytes::copy_from_slice(records);
                }
                run.used = used;
                run.records.clone()
            }
            Entry::Vacant(entry) => {
                let records = Bytes::copy_from_slice(records);
                entry.insert(KeptRun {
                    records: records.clone(),
                    used,
                });
                records
            }
        }
    }

    pub(crate) fn end_flush(&mut self) {
        let flush = self.flush;
        let mut bytes = 0usize;
        self.runs.retain(|_, run| {
            let is_recent = flush.wrapping_sub(run.used) <= IDLE_FLUSHES;
            if is_recent {
                bytes = bytes.saturating_add(run.records.len());
            }
            is_recent
        });
        if bytes > MAX_KEPT_BYTES {
            self.runs.retain(|_, run| run.used == flush);
        }
        self.flush = flush.wrapping_add(1);
    }
}
