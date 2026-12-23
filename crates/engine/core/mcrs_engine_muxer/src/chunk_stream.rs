use bytes::Bytes;

use mcrs_engine_tile_delta::ViewerId;

const MAX_LOGGED_CHANGES: usize = 256;
const MAX_KEPT_CHANGES: usize = 32;

#[derive(Clone, Debug)]
pub struct ChunkStream<C> {
    waiting: Vec<ViewerId>,
    holders: Vec<ViewerId>,
    version: Option<StreamVersion<C>>,
    logged_bytes: usize,
    asked: Asked,
    expired: bool,
}

impl<C> Default for ChunkStream<C> {
    fn default() -> Self {
        Self {
            waiting: Vec::new(),
            holders: Vec::new(),
            version: None,
            logged_bytes: 0,
            asked: Asked::No,
            expired: false,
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
    pub bytes: Bytes,
    pub changes: Vec<C>,
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamNeed {
    Nothing,
    Version,
    Drop,
}

impl<C> ChunkStream<C> {
    pub fn holders_except(&self, except: Option<ViewerId>) -> impl Iterator<Item = ViewerId> {
        self.holders
            .iter()
            .copied()
            .filter(move |&holder| Some(holder) != except)
    }

    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.version.is_some()
    }

    #[must_use]
    pub fn is_kept(&self) -> bool {
        self.version.is_some() && self.waiting.is_empty()
    }

    #[must_use]
    pub fn is_waited(&self) -> bool {
        !self.waiting.is_empty()
    }

    #[must_use]
    pub fn version_len(&self) -> usize {
        self.version.as_ref().map_or(0, |version| {
            version.bytes.len().saturating_add(self.logged_bytes)
        })
    }

    pub fn evict(&mut self) {
        if self.is_kept() {
            self.version = None;
        }
    }

    pub fn expire(&mut self) {
        self.expired = true;
        let _ = self.settle();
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
        self.waiting.push(viewer);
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
        self.waiting.retain(|waiting| *waiting != viewer);
        self.holders.retain(|holder| *holder != viewer);
        self.settle()
    }

    pub fn hold(&mut self, viewer: ViewerId) {
        self.waiting.retain(|waiting| *waiting != viewer);
        self.holders.push(viewer);
        let _ = self.settle();
    }

    fn settle(&mut self) -> StreamNeed {
        if !self.waiting.is_empty() {
            return StreamNeed::Nothing;
        }
        if self.holders.is_empty() {
            self.version = None;
            return StreamNeed::Drop;
        }
        if self.expired
            || self
                .version
                .as_ref()
                .is_some_and(|version| version.changes.len() > MAX_KEPT_CHANGES)
        {
            self.version = None;
        }
        StreamNeed::Nothing
    }

    pub fn publish(&mut self, bytes: Bytes) {
        self.asked = Asked::No;
        if self.waiting.is_empty() {
            return;
        }
        self.expired = false;
        self.logged_bytes = 0;
        self.version = Some(StreamVersion {
            bytes,
            changes: Vec::new(),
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
            self.logged_bytes = self.logged_bytes.saturating_add(bytes);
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
    use super::*;

    #[test]
    fn a_version_with_too_many_changes_is_asked_for_again() {
        let mut stream: ChunkStream<usize> = ChunkStream::default();
        let _ = stream.wait(ViewerId(1));
        stream.publish(Bytes::from_static(b"v"));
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
            stream.publish(Bytes::from_static(b"v"));
            assert!(stream.hand_over(ViewerId(1), |_| {}));
            for change in 0..changes {
                assert_eq!(stream.log(&change, 0), StreamNeed::Nothing, "{changes}");
            }

            let need = stream.wait(ViewerId(2));
            let mut served = None;
            stream.hand_over(ViewerId(2), |version| served = Some(version.clone()));

            let expected = kept.then(|| StreamVersion {
                bytes: Bytes::from_static(b"v"),
                changes: (0..changes).collect(),
            });
            assert_eq!(served, expected, "{changes}");
            assert_eq!(need == StreamNeed::Version, !kept, "{changes}");
        }
    }
}
