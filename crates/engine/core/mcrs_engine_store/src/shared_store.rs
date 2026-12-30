use std::collections::VecDeque;
use std::future;

use mcrs_engine_link::{Link, StageHost};

use crate::backing::Backing;
use crate::disk_store::DiskStore;
use crate::store_messages::{StoreInput, StoreOutput};
use crate::store_stage::{StageOutput, StoreStage};

pub struct SharedStore<D: DiskStore> {
    link: Link<StoreStage<D>>,
    ready: VecDeque<StoreOutput<D::Key, D::Chunk>>,
    held: Option<Vec<StoreInput<D::Key, D::Chunk>>>,
    requested: FlushTicket,
    ended: FlushTicket,
    written: FlushTicket,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FlushTicket(u64);

impl FlushTicket {
    fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

impl<D: DiskStore> SharedStore<D> {
    pub fn new<'a>(backing: Backing<D>, host: impl Into<StageHost<'a>>) -> Self {
        Self {
            link: Link::new(StoreStage::new(backing), host),
            ready: VecDeque::new(),
            held: None,
            requested: FlushTicket::default(),
            ended: FlushTicket::default(),
            written: FlushTicket::default(),
        }
    }

    pub fn held<'a>(backing: Backing<D>, host: impl Into<StageHost<'a>>) -> Self {
        Self {
            held: Some(Vec::new()),
            ..Self::new(backing, host)
        }
    }

    pub fn release(&mut self) {
        for input in self.held.take().into_iter().flatten() {
            self.link.send(input);
        }
    }

    pub fn send(&mut self, input: StoreInput<D::Key, D::Chunk>) {
        if matches!(input, StoreInput::Flush) {
            self.requested = self.requested.next();
        }
        match &mut self.held {
            Some(held) => held.push(input),
            None => self.link.send(input),
        }
    }

    pub fn answers(&mut self) -> impl Iterator<Item = StoreOutput<D::Key, D::Chunk>> + '_ {
        self.collect();
        self.ready.drain(..)
    }

    fn collect(&mut self) {
        for output in self.link.outputs() {
            match output {
                StageOutput::Flushed { ok } => {
                    self.ended = self.ended.next();
                    if ok {
                        self.written = self.ended;
                    }
                }
                StageOutput::Answer(output) => self.ready.push_back(output),
            }
        }
    }

    pub async fn answered(&mut self) {
        self.link.answered().await;
    }

    pub fn request_flush(&mut self) -> FlushTicket {
        self.send(StoreInput::Flush);
        self.requested
    }

    pub async fn flushed(&mut self, flush: FlushTicket) -> bool {
        self.collect();
        if self.ended < flush {
            if self.held.is_some() {
                future::pending::<()>().await;
            }
            self.link.answered().await;
            self.collect();
        }
        self.written >= flush
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_store::{BatchRecord, DecodeEnd, DiskRead, EncodeEnd, Encoding, Reading};
    use crate::versioned_chunk::{ChunkVersion, VersionedChunk};
    use bevy_tasks::block_on;
    use bevy_tasks::futures::check_ready;
    use mcrs_engine_link::Placement;
    use std::convert::Infallible;
    use std::pin::pin;

    struct Broken {
        failures: usize,
    }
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
            match self.failures.checked_sub(1) {
                Some(left) => {
                    self.failures = left;
                    Err(std::io::Error::other("full"))
                }
                None => Ok(()),
            }
        }
    }

    #[test]
    fn each_get_sees_the_puts_sent_before_it() {
        for placement in [Placement::Inline, Placement::Thread] {
            let mut store: SharedStore<Broken> = SharedStore::new(Backing::None, placement);
            let written = VersionedChunk {
                version: ChunkVersion(1),
                chunk: "written",
            };
            store.send(StoreInput::Get { key: 1 });
            store.send(StoreInput::Put {
                key: 1,
                chunk: written.clone(),
            });
            store.send(StoreInput::Get { key: 2 });
            store.send(StoreInput::Get { key: 1 });
            block_on(store.answered());

            let answers: Vec<StoreOutput<u32, &'static str>> = store.answers().collect();
            assert_eq!(
                answers,
                [
                    StoreOutput::Missing { key: 1 },
                    StoreOutput::Missing { key: 2 },
                    StoreOutput::Found {
                        key: 1,
                        chunk: written,
                    },
                ],
                "{placement:?}"
            );
        }
    }

    #[test]
    fn a_flush_reports_failure_and_keeps_the_answers() {
        for placement in [Placement::Inline, Placement::Thread] {
            let mut store: SharedStore<Broken> =
                SharedStore::new(Backing::ReadWrite(Broken { failures: 1 }), placement);
            store.send(StoreInput::Put {
                key: 1,
                chunk: VersionedChunk {
                    version: ChunkVersion(1),
                    chunk: "x",
                },
            });
            store.send(StoreInput::Get { key: 2 });
            let flush = store.request_flush();
            assert!(!block_on(store.flushed(flush)), "{placement:?}");
            let answers: Vec<_> = store.answers().collect();
            assert_eq!(answers, [StoreOutput::Missing { key: 2 }], "{placement:?}");
        }
    }

    #[test]
    fn a_flush_of_a_store_with_no_disk_succeeds() {
        let mut store: SharedStore<Broken> = SharedStore::new(Backing::None, Placement::Inline);
        let flush = store.request_flush();
        assert!(block_on(store.flushed(flush)));
    }

    #[test]
    fn each_flush_has_its_own_end_and_a_later_good_one_covers_a_failed_one() {
        for placement in [Placement::Inline, Placement::Thread] {
            let mut store: SharedStore<Broken> =
                SharedStore::held(Backing::ReadWrite(Broken { failures: 1 }), placement);
            store.send(StoreInput::Put {
                key: 1,
                chunk: VersionedChunk {
                    version: ChunkVersion(1),
                    chunk: "x",
                },
            });
            let failed = store.request_flush();
            assert_eq!(
                check_ready(&mut pin!(store.flushed(failed))),
                None,
                "{placement:?}: a flush ended before its input reached the disk"
            );
            store.release();
            assert!(!block_on(store.flushed(failed)), "{placement:?}");

            let good = store.request_flush();
            let last = store.request_flush();
            assert!(failed < good && good < last, "{placement:?}");
            let ends = [last, good, failed].map(|flush| block_on(store.flushed(flush)));
            assert_eq!(ends, [true; 3], "{placement:?}");
        }
    }
}
