use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::mem;

use mcrs_engine_link::{Link, Placement};
use rustc_hash::FxHashMap;

use crate::disk_store::DiskStore;
use crate::store_messages::{StoreAnswer, StoreInput};
use crate::store_stage::{StageOutput, StoreStage};

pub struct SharedStore<D: DiskStore, R> {
    link: Link<StoreStage<D>>,
    askers: FxHashMap<D::Key, Askers<R>>,
    ready: VecDeque<StoreAnswer<R, D::Key, D::Chunk>>,
    flushes_owed: usize,
    last_flush_ok: bool,
}

struct Askers<R> {
    oldest: R,
    later: VecDeque<R>,
}

impl<D: DiskStore, R: Copy> SharedStore<D, R> {
    pub fn new(disk: D, placement: Placement) -> Self {
        Self {
            link: Link::new(StoreStage::new(disk), placement),
            askers: FxHashMap::default(),
            ready: VecDeque::new(),
            flushes_owed: 0,
            last_flush_ok: true,
        }
    }

    pub fn send(&mut self, from: R, input: StoreInput<D::Key, D::Chunk>) {
        if let StoreInput::Get { key } = &input {
            match self.askers.entry(*key) {
                Entry::Occupied(mut open) => open.get_mut().later.push_back(from),
                Entry::Vacant(none) => {
                    none.insert(Askers {
                        oldest: from,
                        later: VecDeque::new(),
                    });
                }
            }
        }
        self.link.send(input);
    }

    pub fn answers(&mut self) -> impl Iterator<Item = StoreAnswer<R, D::Key, D::Chunk>> + '_ {
        self.collect();
        self.ready.drain(..)
    }

    fn collect(&mut self) {
        for output in self.link.outputs() {
            match output {
                StageOutput::Flushed { ok } => {
                    self.flushes_owed = self.flushes_owed.saturating_sub(1);
                    self.last_flush_ok = ok;
                }
                StageOutput::Answer(output) => {
                    let Entry::Occupied(mut open) = self.askers.entry(*output.key()) else {
                        continue;
                    };
                    let to = match open.get_mut().later.pop_front() {
                        Some(next) => mem::replace(&mut open.get_mut().oldest, next),
                        None => open.remove().oldest,
                    };
                    self.ready.push_back(StoreAnswer { to, output });
                }
            }
        }
    }

    pub async fn answered(&mut self) {
        self.link.answered().await;
    }

    pub fn request_flush(&mut self) {
        self.flushes_owed += 1;
        self.link.send(StoreInput::Flush);
    }

    pub async fn flushed(&mut self) -> bool {
        self.link.answered().await;
        self.collect();
        self.flushes_owed == 0 && self.last_flush_ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryDisk;
    use crate::disk_store::{BatchRecord, DecodeEnd, DiskRead, EncodeEnd, Encoding, Reading};
    use crate::store_messages::StoreOutput;
    use crate::versioned_chunk::{ChunkVersion, VersionedChunk};
    use std::convert::Infallible;

    #[test]
    fn each_answer_goes_to_the_part_that_asked() {
        for placement in [Placement::Inline, Placement::Thread] {
            let mut store: SharedStore<MemoryDisk<u32, &'static str>, char> =
                SharedStore::new(MemoryDisk::new(), placement);
            let written = VersionedChunk {
                version: ChunkVersion(1),
                chunk: "written by b",
            };
            store.send('a', StoreInput::Get { key: 1 });
            store.send(
                'b',
                StoreInput::Put {
                    key: 1,
                    chunk: written.clone(),
                },
            );
            store.send('b', StoreInput::Get { key: 2 });
            store.send('a', StoreInput::Get { key: 1 });
            bevy_tasks::block_on(store.answered());

            let answers: Vec<StoreAnswer<char, u32, &'static str>> = store.answers().collect();
            assert_eq!(
                answers,
                [
                    StoreAnswer {
                        to: 'a',
                        output: StoreOutput::Missing { key: 1 },
                    },
                    StoreAnswer {
                        to: 'b',
                        output: StoreOutput::Missing { key: 2 },
                    },
                    StoreAnswer {
                        to: 'a',
                        output: StoreOutput::Found {
                            key: 1,
                            chunk: written,
                        },
                    },
                ],
                "{placement:?}"
            );
        }
    }

    #[test]
    fn a_flush_reports_failure_and_leaves_the_askers_in_order() {
        struct Broken;
        impl DiskStore for Broken {
            type Key = u32;
            type Chunk = &'static str;
            type Encoded = &'static str;
            type Decoded = Infallible;
            type Error = std::io::Error;
            type Region = ();
            fn region_of(_: u32) {}
            fn read(
                &mut self,
                _: u32,
                _: impl FnOnce() -> DecodeEnd<Self>,
            ) -> Reading<&'static str, Self::Error> {
                Reading::Done(Ok(DiskRead::Missing))
            }
            fn finish_read(
                &mut self,
                _: u32,
                decoded: Infallible,
            ) -> Result<DiskRead<&'static str>, Self::Error> {
                match decoded {}
            }
            fn encode(
                &mut self,
                _: u32,
                chunk: &&'static str,
                _: impl FnOnce() -> EncodeEnd<Self>,
            ) -> Encoding<&'static str, Self::Error> {
                Encoding::Done(Ok(chunk))
            }
            fn write_batch<'a>(
                &mut self,
                _: impl IntoIterator<Item = BatchRecord<'a, u32, &'static str>, IntoIter: Clone>,
            ) -> Result<(), Self::Error> {
                Err(std::io::Error::other("full"))
            }
        }
        for placement in [Placement::Inline, Placement::Thread] {
            let mut store: SharedStore<Broken, char> = SharedStore::new(Broken, placement);
            store.send(
                'a',
                StoreInput::Put {
                    key: 1,
                    chunk: VersionedChunk {
                        version: ChunkVersion(1),
                        chunk: "x",
                    },
                },
            );
            store.send('a', StoreInput::Get { key: 2 });
            store.request_flush();
            assert!(!bevy_tasks::block_on(store.flushed()), "{placement:?}");
            let answers: Vec<_> = store.answers().collect();
            assert_eq!(
                answers,
                [StoreAnswer {
                    to: 'a',
                    output: StoreOutput::Missing { key: 2 },
                }],
                "{placement:?}"
            );
        }
    }

    #[test]
    fn answers_out_of_order_reach_the_part_that_asked() {
        struct LastKeyFirst {
            open: Vec<(u32, DecodeEnd<Self>)>,
            keys: usize,
        }
        impl DiskStore for LastKeyFirst {
            type Key = u32;
            type Chunk = u32;
            type Encoded = u32;
            type Decoded = u32;
            type Error = Infallible;
            type Region = ();
            fn region_of(_: u32) {}
            fn read(
                &mut self,
                key: u32,
                begin: impl FnOnce() -> DecodeEnd<Self>,
            ) -> Reading<u32, Infallible> {
                self.open.push((key, begin()));
                if self.open.len() == self.keys {
                    for (key, end) in self.open.drain(..).rev() {
                        end.finish(key);
                    }
                }
                Reading::Started
            }
            fn finish_read(&mut self, _: u32, chunk: u32) -> Result<DiskRead<u32>, Infallible> {
                Ok(DiskRead::Found(VersionedChunk {
                    version: ChunkVersion(1),
                    chunk,
                }))
            }
            fn encode(
                &mut self,
                _: u32,
                chunk: &u32,
                _: impl FnOnce() -> EncodeEnd<Self>,
            ) -> Encoding<u32, Infallible> {
                Encoding::Done(Ok(*chunk))
            }
            fn write_batch<'a>(
                &mut self,
                _: impl IntoIterator<Item = BatchRecord<'a, u32, u32>, IntoIter: Clone>,
            ) -> Result<(), Infallible> {
                Ok(())
            }
        }
        for placement in [Placement::Inline, Placement::Thread] {
            let disk = LastKeyFirst {
                open: Vec::new(),
                keys: 3,
            };
            let mut store: SharedStore<LastKeyFirst, char> = SharedStore::new(disk, placement);
            for (from, key) in [('a', 1), ('b', 1), ('c', 2), ('d', 3)] {
                store.send(from, StoreInput::Get { key });
            }
            bevy_tasks::block_on(store.answered());
            let answers: Vec<_> = store.answers().collect();
            let answer = |to, key| StoreAnswer {
                to,
                output: StoreOutput::Found {
                    key,
                    chunk: VersionedChunk {
                        version: ChunkVersion(1),
                        chunk: key,
                    },
                },
            };
            assert_eq!(
                answers,
                [
                    answer('d', 3),
                    answer('c', 2),
                    answer('a', 1),
                    answer('b', 1)
                ],
                "{placement:?}"
            );
            assert!(store.askers.is_empty(), "{placement:?}");
        }
    }

    #[test]
    fn a_flush_of_a_memory_store_succeeds() {
        let mut store: SharedStore<MemoryDisk<u32, &'static str>, char> =
            SharedStore::new(MemoryDisk::new(), Placement::Inline);
        store.request_flush();
        assert!(bevy_tasks::block_on(store.flushed()));
    }
}
