use mcrs_minecraft_motion_state::Age;

const SONIC_BOOM_TICKS: u32 = 60;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WardenEvents {
    pub vibration: Option<u32>,
    pub sonic_boom: Option<u32>,
}

impl WardenEvents {
    #[must_use]
    pub(crate) fn is_sonic_boom(self, age: Age) -> bool {
        self.sonic_boom
            .and_then(|start| age.get().checked_sub(start))
            .is_some_and(|elapsed| elapsed < SONIC_BOOM_TICKS)
    }

    #[must_use]
    pub(crate) fn frame_ticks_since_vibration(self, age: Age, partial_tick: f32) -> Option<f32> {
        self.vibration
            .map(|start| age.frame_ticks_since(start, partial_tick).max(0.0))
    }
}
