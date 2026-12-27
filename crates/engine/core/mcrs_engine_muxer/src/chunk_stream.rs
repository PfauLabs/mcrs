use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};
use mcrs_minecraft_protocol::PackedPacket;

const MAX_LOGGED_CHANGES: usize = 256;
const MAX_KEPT_CHANGES: usize = 32;

#[derive(Clone, Debug)]
pub struct ChunkStream<C> {
    waiting: SortedVec<ViewerId, Itself>,
    holders: SortedVec<ViewerId, Itself>,
    version: Option<StreamVersion<C>>,
    asked: Asked,
}

impl<C> Default for ChunkStream<C> {
    fn default() -> Self {
        Self {
            waiting: SortedVec::new(),
            holders: SortedVec::new(),
            version: None,
            asked: Asked::No,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    No,
    Yes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamVersion<C> {
    pub packet: PackedPacket,
    pub changes: Vec<C>,
    logged_bytes: usize,
}

impl<C> StreamVersion<C> {
    #[must_use]
    pub fn sent_len(&self) -> usize {
        let packet = self.packet.unpacked_len();
        packet.saturating_add(self.logged_bytes)
    }

    fn held_len(&self) -> usize {
        let packet = self.packet.bytes().len();
        packet.saturating_add(self.logged_bytes)
    }
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamNeed {
    Nothing,
    Version,
    Drop,
}

impl<C> ChunkStream<C> {
    pub fn holders(&self) -> impl Iterator<Item = ViewerId> {
        self.holders.iter().copied()
    }

    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.version.is_some()
    }

    #[must_use]
    pub fn is_waited(&self) -> bool {
        !self.waiting.is_empty()
    }

    #[must_use]
    pub fn version_len(&self) -> usize {
        self.version.as_ref().map_or(0, StreamVersion::held_len)
    }

    pub fn evict(&mut self) {
        if self.waiting.is_empty() {
            self.version = None;
        }
    }

    pub fn hand_over(&mut self, viewer: ViewerId, send: impl FnOnce(&StreamVersion<C>)) -> bool {
        let Some(version) = &self.version else {
            return false;
        };
        send(version);
        self.hold(viewer);
        true
    }

    pub fn wait(&mut self, viewer: ViewerId) -> StreamNeed {
        self.waiting.insert(viewer, OnEqual::Keep);
        self.ask()
    }

    fn ask(&mut self) -> StreamNeed {
        if self.version.is_some() || self.asked == Asked::Yes {
            return StreamNeed::Nothing;
        }
        self.asked = Asked::Yes;
        StreamNeed::Version
    }

    pub fn leave(&mut self, viewer: ViewerId) -> StreamNeed {
        self.waiting.remove(&viewer);
        self.holders.remove(&viewer);
        self.settle()
    }

    pub fn leave_all(&mut self, viewers: &SortedVec<ViewerId, Itself>) -> StreamNeed {
        if let [viewer] = **viewers {
            return self.leave(viewer);
        }
        let stays = |viewer: &ViewerId| viewers.binary_search(viewer).is_err();
        self.waiting.retain(stays);
        self.holders.retain(stays);
        self.settle()
    }

    pub fn hold(&mut self, viewer: ViewerId) {
        self.waiting.remove(&viewer);
        self.holders.insert(viewer, OnEqual::Keep);
        let _ = self.settle();
    }

    fn settle(&mut self) -> StreamNeed {
        self.waiting.release_spare();
        self.holders.release_spare();
        if !self.waiting.is_empty() {
            return StreamNeed::Nothing;
        }
        if self.holders.is_empty() {
            self.version = None;
            return StreamNeed::Drop;
        }
        if self
            .version
            .as_ref()
            .is_some_and(|version| version.changes.len() > MAX_KEPT_CHANGES)
        {
            self.version = None;
        }
        StreamNeed::Nothing
    }

    pub fn publish(&mut self, packet: PackedPacket) {
        self.asked = Asked::No;
        if self.waiting.is_empty() {
            return;
        }
        self.version = Some(StreamVersion {
            packet,
            changes: Vec::new(),
            logged_bytes: 0,
        });
    }
}

impl<C: Clone> ChunkStream<C> {
    pub fn log(&mut self, change: &C, bytes: usize) -> StreamNeed {
        let waited = !self.waiting.is_empty();
        let Some(version) = &mut self.version else {
            return StreamNeed::Nothing;
        };
        let limit = if waited {
            MAX_LOGGED_CHANGES
        } else {
            MAX_KEPT_CHANGES
        };
        if version.changes.len() < limit {
            version.changes.push(change.clone());
            version.logged_bytes = version.logged_bytes.saturating_add(bytes);
            return StreamNeed::Nothing;
        }
        self.version = None;
        if waited {
            self.ask()
        } else {
            StreamNeed::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_protocol::{CompressionThreshold, PacketEncoder};

    use super::*;

    fn packed(packet: &[u8]) -> PackedPacket {
        PackedPacket::pack(
            packet,
            CompressionThreshold(0),
            &mut PacketEncoder::default(),
        )
        .expect("the packet packs")
    }

    #[test]
    fn a_version_with_too_many_changes_is_asked_for_again() {
        let mut stream: ChunkStream<usize> = ChunkStream::default();
        let _ = stream.wait(ViewerId(1));
        stream.publish(packed(b"v"));
        for change in 0..MAX_LOGGED_CHANGES {
            assert_eq!(stream.log(&change, 0), StreamNeed::Nothing);
        }

        assert_eq!(stream.log(&MAX_LOGGED_CHANGES, 0), StreamNeed::Version);
        assert!(!stream.is_ready());
    }

    #[test]
    fn a_kept_version_serves_a_late_viewer_until_it_logs_too_many_changes() {
        let cases = [(MAX_KEPT_CHANGES, true), (MAX_KEPT_CHANGES + 1, false)];
        for (changes, kept) in cases {
            let mut stream: ChunkStream<usize> = ChunkStream::default();
            let _ = stream.wait(ViewerId(1));
            stream.publish(packed(b"v"));
            assert!(stream.hand_over(ViewerId(1), |_| {}));
            for change in 0..changes {
                assert_eq!(stream.log(&change, 0), StreamNeed::Nothing, "{changes}");
            }

            let need = stream.wait(ViewerId(2));
            let mut served = None;
            stream.hand_over(ViewerId(2), |version| served = Some(version.clone()));

            let expected = kept.then(|| StreamVersion {
                packet: packed(b"v"),
                changes: (0..changes).collect(),
                logged_bytes: 0,
            });
            assert_eq!(served, expected, "{changes}");
            assert_eq!(need == StreamNeed::Version, !kept, "{changes}");
        }
    }
}
