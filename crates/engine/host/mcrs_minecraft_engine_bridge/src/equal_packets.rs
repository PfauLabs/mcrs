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
        let hash = BuildHasherDefault::<FxHasher>::default().hash_one(&*packet);
        let first = self.0.entry(hash).or_insert_with(|| packet.clone());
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
