use alloc::vec::Vec;

use mcrs_minecraft_protocol_translation_core::{HopContext, SessionState};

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
}

impl HopStates {
    pub(crate) fn leave_game(&mut self) {
        #[cfg(feature = "oldest-774")]
        self.v774.leave_game();
        #[cfg(feature = "oldest-773")]
        self.v773.leave_game();
    }
}

impl Session {
    #[must_use]
    pub fn new(shared: SessionState, hops: Vec<HopContext>) -> Self {
        Self {
            shared,
            states: HopStates::default(),
            hops,
            chain: [Vec::new(), Vec::new()],
        }
    }
}
