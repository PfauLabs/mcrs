use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MotionTick(u64);

impl MotionTick {
    #[must_use]
    pub const fn get(&self) -> u64 {
        self.0
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "the motion clock advances on every fixed tick, also when no entity steps"
    )
)]
pub(crate) fn advance_motion_tick(mut tick: ResMut<MotionTick>) {
    let next = MotionTick(tick.0.wrapping_add(1));
    tick.set_if_neq(next);
}
