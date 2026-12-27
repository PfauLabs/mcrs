use std::mem;

use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};

const MAX_LOGGED_CHANGES: usize = 256;
const MAX_KEPT_CHANGES: usize = 32;

#[derive(Clone, Debug)]
pub struct ChunkStream<P, C> {
    waiting: SortedVec<ViewerId, Itself>,
    holders: SortedVec<ViewerId, Itself>,
    version: Version<P, C>,
    asked: Asked,
}

impl<P, C> Default for ChunkStream<P, C> {
    fn default() -> Self {
        Self {
            waiting: SortedVec::new(),
            holders: SortedVec::new(),
            version: Version::None,
            asked: Asked::No,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    No,
    Yes,
}

#[derive(Clone, Debug)]
enum Version<P, C> {
    None,
    Open(StreamVersion<(), C>),
    Filled(StreamVersion<P, C>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamVersion<P, C> {
    pub packet: P,
    pub changes: Vec<C>,
    held_len: usize,
    logged_bytes: usize,
}

impl<P, C> StreamVersion<P, C> {
    #[must_use]
    pub fn logged_bytes(&self) -> usize {
        self.logged_bytes
    }

    fn len(&self) -> usize {
        self.held_len.saturating_add(self.logged_bytes)
    }
}

impl<P, C: Clone> StreamVersion<P, C> {
    fn log(&mut self, change: &C, bytes: usize, limit: usize) -> bool {
        let has_room = self.changes.len() < limit;
        if has_room {
            self.changes.push(change.clone());
            self.logged_bytes = self.logged_bytes.saturating_add(bytes);
        }
        has_room
    }
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamNeed {
    Nothing,
    Version,
    Drop,
}

impl<P, C> ChunkStream<P, C> {
    pub fn holders(&self) -> impl Iterator<Item = ViewerId> {
        self.holders.iter().copied()
    }

    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self.version, Version::Filled(_))
    }

    #[must_use]
    pub fn is_waited(&self) -> bool {
        !self.waiting.is_empty()
    }

    #[must_use]
    pub fn version_len(&self) -> usize {
        match &self.version {
            Version::None => 0,
            Version::Open(version) => version.len(),
            Version::Filled(version) => version.len(),
        }
    }

    pub fn evict(&mut self) {
        if self.waiting.is_empty() {
            self.version = Version::None;
        }
    }

    pub fn hand_over(&mut self, viewer: ViewerId, send: impl FnOnce(&StreamVersion<P, C>)) -> bool {
        let Version::Filled(version) = &self.version else {
            return false;
        };
        send(version);
        self.hold(viewer);
        true
    }

    pub fn wait(&mut self, viewer: ViewerId) -> StreamNeed {
        let is_first = self.waiting.is_empty();
        self.waiting.insert(viewer, OnEqual::Keep);
        if is_first {
            self.ask()
        } else {
            StreamNeed::Nothing
        }
    }

    fn ask(&mut self) -> StreamNeed {
        if !matches!(self.version, Version::None) || self.asked == Asked::Yes {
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
            self.version = Version::None;
            return StreamNeed::Drop;
        }
        let changes = match &self.version {
            Version::None => 0,
            Version::Open(version) => version.changes.len(),
            Version::Filled(version) => version.changes.len(),
        };
        if changes > MAX_KEPT_CHANGES {
            self.version = Version::None;
        }
        StreamNeed::Nothing
    }

    #[must_use]
    pub fn begin(&mut self, unpacked_len: usize) -> bool {
        self.asked = Asked::No;
        let is_waited = self.is_waited();
        if is_waited {
            self.version = Version::Open(StreamVersion {
                packet: (),
                changes: Vec::new(),
                held_len: unpacked_len,
                logged_bytes: 0,
            });
        }
        is_waited
    }

    pub fn fill(&mut self, packet: P, held_len: usize) {
        if let Version::Open(StreamVersion {
            changes,
            logged_bytes,
            ..
        }) = &mut self.version
        {
            self.version = Version::Filled(StreamVersion {
                packet,
                changes: mem::take(changes),
                held_len,
                logged_bytes: *logged_bytes,
            });
        }
    }

    pub fn fail(&mut self) -> StreamNeed {
        let Version::Open(StreamVersion { changes, .. }) = &self.version else {
            return StreamNeed::Nothing;
        };
        let is_outdated = !changes.is_empty();
        self.version = Version::None;
        if is_outdated && self.is_waited() {
            self.ask()
        } else {
            StreamNeed::Nothing
        }
    }
}

impl<P, C: Clone> ChunkStream<P, C> {
    pub fn log(&mut self, change: &C, bytes: usize) -> StreamNeed {
        let waited = !self.waiting.is_empty();
        let limit = if waited {
            MAX_LOGGED_CHANGES
        } else {
            MAX_KEPT_CHANGES
        };
        let is_kept = match &mut self.version {
            Version::None => false,
            Version::Open(version) => version.log(change, bytes, limit),
            Version::Filled(version) => version.log(change, bytes, limit),
        };
        if is_kept {
            return StreamNeed::Nothing;
        }
        self.version = Version::None;
        if waited {
            self.ask()
        } else {
            StreamNeed::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_with_too_many_changes_is_asked_for_again() {
        let mut stream: ChunkStream<&str, usize> = ChunkStream::default();
        let _ = stream.wait(ViewerId(1));
        assert!(stream.begin(1));
        stream.fill("v", 1);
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
            let mut stream: ChunkStream<&str, usize> = ChunkStream::default();
            let _ = stream.wait(ViewerId(1));
            assert!(stream.begin(1));
            stream.fill("v", 1);
            assert!(stream.hand_over(ViewerId(1), |_| {}));
            for change in 0..changes {
                assert_eq!(stream.log(&change, 0), StreamNeed::Nothing, "{changes}");
            }

            let need = stream.wait(ViewerId(2));
            let mut served = None;
            stream.hand_over(ViewerId(2), |version| served = Some(version.clone()));

            let expected = kept.then(|| StreamVersion {
                packet: "v",
                changes: (0..changes).collect(),
                held_len: 1,
                logged_bytes: 0,
            });
            assert_eq!(served, expected, "{changes}");
            assert_eq!(need == StreamNeed::Version, !kept, "{changes}");
        }
    }
}
