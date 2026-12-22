use alloc::vec::Vec;

use mcrs_minecraft_protocol_translation_core::{HopContext, Passage, SessionState};

#[derive(Clone, Debug)]
pub struct Session {
    pub shared: SessionState,
    pub states: HopStates,
    pub hops: Vec<HopContext>,
    pub chain: [Vec<u8>; 2],
}

#[derive(Clone, Debug, Default)]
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
        self.v769.forget_entities();
    }
}

impl Session {
    #[must_use]
    pub(crate) fn new(shared: SessionState, hops: Vec<HopContext>) -> Self {
        Self {
            shared,
            states: HopStates::default(),
            hops,
            chain: [Vec::new(), Vec::new()],
        }
    }

    pub(crate) fn pass(&mut self, passage: Passage) {
        if passage == Passage::LeavesGame {
            self.states.leave_game();
        }
        self.shared.pass(passage);
    }
}
