use core::num::NonZeroU32;

use mcrs_minecraft_motion_state::Age;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmSwing {
    pub start: u32,
    pub duration: NonZeroU32,
}

impl ArmSwing {
    #[must_use]
    pub(crate) fn frame_progress(self, age: Age, partial_tick: f32) -> f32 {
        let elapsed = age.frame_ticks_since(self.start, partial_tick);
        let progress = elapsed / self.duration.get() as f32;
        if (0.0..1.0).contains(&progress) {
            progress
        } else {
            0.0
        }
    }
}
