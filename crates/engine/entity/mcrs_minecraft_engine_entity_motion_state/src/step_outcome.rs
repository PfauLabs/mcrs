use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::TickOutcome;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct StepOutcome {
    pub start: DVec3,
    pub kernel: TickOutcome,
    pub path: MovePath,
}
