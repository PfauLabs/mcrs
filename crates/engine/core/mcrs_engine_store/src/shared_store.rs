use std::collections::VecDeque;

use mcrs_engine_link::{Link, StageHost};

use crate::backing::Backing;
use crate::disk_store::DiskStore;
use crate::store_messages::{StoreInput, StoreOutput};
use crate::store_stage::{StageOutput, StoreStage};

pub struct SharedStore<D: DiskStore> {
    link: Link<StoreStage<D>>,
    ready: VecDeque<StoreOutput<D::Key, D::Chunk>>,
    flushes_owed: usize,
    last_flush_ok: bool,
    watched: WatchedFlush,
}

enum WatchedFlush {
    Owed { earlier: usize },
    Ended { ok: bool },
}

impl<D: DiskStore> SharedStore<D> {
    pub fn new<'a>(backing: Backing<D>, host: impl Into<StageHost<'a>>) -> Self {
        Self {
            link: Link::new(StoreStage::new(backing), host),
            ready: VecDeque::new(),
            flushes_owed: 0,
            last_flush_ok: true,
            watched: WatchedFlush::Ended { ok: true },
        }
    }

    pub fn send(&mut self, input: StoreInput<D::Key, D::Chunk>) {
        self.link.send(input);
    }

    pub fn answers(&mut self) -> impl Iterator<Item = StoreOutput<D::Key, D::Chunk>> + '_ {
        self.collect();
        self.ready.drain(..)
    }

    fn collect(&mut self) {
        for output in self.link.outputs() {
            match output {
                StageOutput::Flushed { ok } => {
                    self.flushes_owed = self.flushes_owed.saturating_sub(1);
                    self.last_flush_ok = ok;
                    self.watched.count(ok);
                }
                StageOutput::Answer(output) => self.ready.push_back(output),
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

    pub fn request_watched_flush(&mut self) {
        self.watched = WatchedFlush::Owed {
            earlier: self.flushes_owed,
        };
        self.request_flush();
    }

    pub async fn watched_flush_ended(&mut self) -> bool {
        self.collect();
        if let WatchedFlush::Ended { ok } = self.watched {
            return ok;
        }
        self.link.answered().await;
        self.collect();
        matches!(self.watched, WatchedFlush::Ended { ok: true })
    }
}

impl WatchedFlush {
    fn count(&mut self, ok: bool) {
        *self = match *self {
            Self::Owed { earlier: 0 } => Self::Ended { ok },
            Self::Owed { earlier } => Self::Owed {
                earlier: earlier - 1,
            },
            Self::Ended { ok } => Self::Ended { ok },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_store::{BatchRecord, DecodeEnd, DiskRead, EncodeEnd, Encoding, Reading};
    use crate::versioned_chunk::{ChunkVersion, VersionedChunk};
    use mcrs_engine_link::Placement;
    use std::convert::Infallible;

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
            bevy_tasks::block_on(store.answered());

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
                SharedStore::new(Backing::ReadWrite(Broken), placement);
            store.send(StoreInput::Put {
                key: 1,
                chunk: VersionedChunk {
                    version: ChunkVersion(1),
                    chunk: "x",
                },
            });
            store.send(StoreInput::Get { key: 2 });
            store.request_flush();
            assert!(!bevy_tasks::block_on(store.flushed()), "{placement:?}");
            let answers: Vec<_> = store.answers().collect();
            assert_eq!(answers, [StoreOutput::Missing { key: 2 }], "{placement:?}");
        }
    }

    #[test]
    fn a_flush_of_a_store_with_no_disk_succeeds() {
        let mut store: SharedStore<Broken> = SharedStore::new(Backing::None, Placement::Inline);
        store.request_flush();
        assert!(bevy_tasks::block_on(store.flushed()));
    }
}
