use alloc::vec::Vec;

use mcrs_minecraft_core::Look;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) decorated_pot_patterns: Vec<Option<u16>>,
    pub(crate) inbound: InboundState,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InboundState {
    pub(crate) held_accept: Option<i32>,
    pub(crate) answers_due: u8,
    pub(crate) look: Look,
    pub(crate) ticks_since_use: u8,
}

impl Default for InboundState {
    fn default() -> Self {
        Self {
            held_accept: None,
            answers_due: 0,
            look: Look::default(),
            ticks_since_use: u8::MAX,
        }
    }
}

impl State {
    pub fn leave_game(&mut self) {
        self.inbound = InboundState::default();
    }
}
