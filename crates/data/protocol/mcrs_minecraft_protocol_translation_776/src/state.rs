use alloc::vec::Vec;

use mcrs_minecraft_core::Look;
use mcrs_minecraft_protocol_serverbound::Position;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) decorated_pot_patterns: Vec<Option<u16>>,
    pub(crate) inbound: InboundState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pose {
    pub(crate) position: Position,
    pub(crate) look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InboundState {
    pub(crate) reported: Pose,
    pub(crate) accepted_teleport: Option<i32>,
    pub(crate) answer_due: bool,
    pub(crate) ticks_since_use: u8,
}

impl Default for InboundState {
    fn default() -> Self {
        Self {
            reported: Pose::default(),
            accepted_teleport: None,
            answer_due: false,
            ticks_since_use: u8::MAX,
        }
    }
}

impl State {
    pub fn leave_game(&mut self) {
        self.inbound = InboundState::default();
    }
}
