use std::sync::{PoisonError, RwLock};

use rustc_hash::FxHashMap;

pub(crate) const HEAD_BYTES: usize = 15;
const MOST_KEPT: usize = 32 * 1024;

#[derive(PartialEq, Eq, Hash)]
struct Key {
    len: usize,
    checksum: [u8; 4],
}

impl Key {
    fn of(stream: &[u8]) -> Option<Self> {
        Some(Self {
            len: stream.len(),
            checksum: *stream.last_chunk()?,
        })
    }
}

struct Kept {
    stream: Box<[u8]>,
    head: Box<[u8]>,
}

#[derive(Default)]
pub(crate) struct Heads(RwLock<FxHashMap<Key, Kept>>);

impl Heads {
    pub fn read(&self, stream: &[u8], head: &mut Vec<u8>) -> bool {
        let Some(key) = Key::of(stream) else {
            return false;
        };
        let kept = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let Some(kept) = kept.get(&key).filter(|kept| *kept.stream == *stream) else {
            return false;
        };
        head.extend_from_slice(&kept.head);
        true
    }

    pub fn keep(&self, stream: &[u8], head: &[u8]) {
        let Some(key) = Key::of(stream) else {
            return;
        };
        let mut kept = self.0.write().unwrap_or_else(PoisonError::into_inner);
        if kept.len() >= MOST_KEPT {
            kept.clear();
        }
        kept.insert(
            key,
            Kept {
                stream: stream.into(),
                head: head.into(),
            },
        );
    }
}
