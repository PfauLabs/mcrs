use alloc::vec::Vec;

use glam::DVec3;
use mcrs_minecraft_protocol::VarInt;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) decorated_pot_patterns: Vec<Option<u16>>,
    pub(crate) inbound: InboundState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum TeleportAnswer {
    #[default]
    NotDue,
    Repeats(VarInt, DVec3),
    Completes(VarInt),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InboundState {
    pub(crate) answer: TeleportAnswer,
    pub(crate) ticks_since_use: u8,
}

impl Default for InboundState {
    fn default() -> Self {
        Self {
            answer: TeleportAnswer::default(),
            ticks_since_use: u8::MAX,
        }
    }
}

impl State {
    pub fn leave_game(&mut self) {
        self.inbound = InboundState::default();
    }
}
