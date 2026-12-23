#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClockState {
    pub(crate) game_time: i64,
    pub(crate) total: i64,
    pub(crate) partial: f32,
    pub(crate) rate: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WorldClock {
    pub(crate) state: Option<ClockState>,
    pub(crate) day_time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InteractAt {
    pub(crate) entity: i32,
    pub(crate) hand: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) world_clock: WorldClock,
    pub(crate) interact_at: Option<InteractAt>,
}

impl State {
    pub fn leave_game(&mut self) {
        self.world_clock = WorldClock::default();
        self.interact_at = None;
    }
}
