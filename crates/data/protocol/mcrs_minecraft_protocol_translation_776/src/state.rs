use alloc::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) decorated_pot_patterns: Vec<Option<u16>>,
    pub(crate) inbound: InboundState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InboundState {
    pub(crate) pending_teleport: Option<i32>,
    pub(crate) ticks_since_use: u8,
}

impl Default for InboundState {
    fn default() -> Self {
        Self {
            pending_teleport: None,
            ticks_since_use: u8::MAX,
        }
    }
}

impl State {
    pub fn leave_game(&mut self) {
        self.inbound = InboundState::default();
    }
}
