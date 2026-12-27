use alloc::vec::Vec;

use crate::route::RouteTable;
use crate::states::HopStates;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::Subjects;
use mcrs_minecraft_protocol_translation_core::{
    DownScope, Edits, Passage, Phase, RegistryFacts, SessionState,
};

#[derive(Debug, Default)]
pub struct TranslationBuffers {
    pub(crate) hop_output: [Vec<u8>; 2],
    pub(crate) edits: Edits,
    pub(crate) rebuilt: Vec<u8>,
    #[cfg(feature = "oldest-777")]
    pub(crate) biomes: Vec<u8>,
    pub(crate) inbound_bodies: BytesMut,
}

impl TranslationBuffers {
    pub(crate) fn release_spare(&mut self, kept: impl Fn(usize) -> usize) {
        let release = |buffer: &mut Vec<u8>| {
            buffer.clear();
            buffer.shrink_to(kept(buffer.capacity()));
        };
        self.hop_output.iter_mut().for_each(release);
        release(&mut self.rebuilt);
        #[cfg(feature = "oldest-777")]
        release(&mut self.biomes);
        self.edits.release_spare(kept);
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    pub shared: SessionState,
    pub states: HopStates,
    pub table: Baked<RouteTable>,
}

impl Session {
    #[must_use]
    pub(crate) fn new(shared: SessionState, table: Baked<RouteTable>) -> Self {
        Self {
            shared,
            states: HopStates::default(),
            table,
        }
    }

    pub(crate) fn play_scope(&self, id: i32, subjects: Subjects) -> Option<DownScope> {
        self.table.play_scope(id, self.known_subjects(subjects))
    }

    pub(crate) fn known_subjects(&self, subjects: Subjects) -> Subjects {
        if subjects == Subjects::Introduced && !self.table.shares_introductions {
            Subjects::Any
        } else {
            subjects
        }
    }

    pub(crate) fn shares_versions(&self) -> bool {
        self.shared.phase == Phase::Game && self.shared.registries.writer.is_published()
    }

    pub(crate) fn is_unconfigured(&self) -> bool {
        self.shared.registries == RegistryFacts::default() && self.states == HopStates::default()
    }

    pub(crate) fn pass(&mut self, passage: Passage) {
        if passage == Passage::LeavesGame {
            self.states.leave_game();
        }
        self.shared.pass(passage);
    }
}
