use alloc::vec::Vec;

use mcrs_minecraft_core::Baked;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::Subjects;
use mcrs_minecraft_protocol_translation_core::{
    DownScope, Edits, HopContext, Passage, Phase, RegistryFacts, SessionState,
};

#[derive(Debug, Default)]
pub struct TranslationBuffers {
    pub(crate) hop_output: [Vec<u8>; 2],
    pub(crate) edits: Edits,
    pub(crate) rebuilt: Vec<u8>,
    pub(crate) inbound_bodies: BytesMut,
}

impl TranslationBuffers {
    #[must_use]
    pub fn capacity(&self) -> usize {
        let Self {
            hop_output: [first, second],
            edits,
            rebuilt,
            inbound_bodies,
        } = self;
        [
            first.capacity(),
            second.capacity(),
            edits.capacity(),
            rebuilt.capacity(),
            inbound_bodies.capacity(),
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayScopes {
    pub(crate) any: DownScope,
    pub(crate) players: DownScope,
    pub(crate) introduced: DownScope,
}

#[derive(Clone, Debug)]
pub struct RouteTable {
    pub hops: Vec<HopContext>,
    pub(crate) play_scopes: Vec<PlayScopes>,
    pub(crate) shares_introductions: bool,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub shared: SessionState,
    pub states: HopStates,
    pub table: Baked<RouteTable>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HopStates {
    #[cfg(feature = "oldest-777")]
    pub(crate) v777: mcrs_minecraft_protocol_translation_777::State,
    #[cfg(feature = "oldest-776")]
    pub(crate) v776: mcrs_minecraft_protocol_translation_776::State,
    #[cfg(feature = "oldest-774")]
    pub(crate) v774: mcrs_minecraft_protocol_translation_774::State,
    #[cfg(feature = "oldest-773")]
    pub(crate) v773: mcrs_minecraft_protocol_translation_773::State,
    #[cfg(feature = "oldest-772")]
    pub(crate) v772: mcrs_minecraft_protocol_translation_772::State,
    #[cfg(feature = "oldest-770")]
    pub(crate) v770: mcrs_minecraft_protocol_translation_770::State,
    #[cfg(feature = "oldest-769")]
    pub(crate) v769: mcrs_minecraft_protocol_translation_769::State,
}

impl HopStates {
    fn leave_game(&mut self) {
        #[cfg(feature = "oldest-777")]
        self.v777.leave_game();
        #[cfg(feature = "oldest-776")]
        self.v776.leave_game();
        #[cfg(feature = "oldest-774")]
        self.v774.leave_game();
        #[cfg(feature = "oldest-773")]
        self.v773.leave_game();
        #[cfg(feature = "oldest-772")]
        self.v772.leave_game();
        #[cfg(feature = "oldest-770")]
        self.v770.forget_entities();
        #[cfg(feature = "oldest-769")]
        self.v769.leave_game();
    }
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
        let row = usize::try_from(id).ok()?;
        let PlayScopes {
            any,
            players,
            introduced,
        } = *self.table.play_scopes.get(row)?;
        Some(match self.known_subjects(subjects) {
            Subjects::Any => any,
            Subjects::Players => players,
            Subjects::Introduced => introduced,
        })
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
