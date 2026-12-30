use bevy_ecs::component::Component;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_falling_block::{Fall, Landing, Start, TargetCell};
use mcrs_minecraft_motion_state::{Age, Transform};
use mcrs_voxel::BlockStateId;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(EntityType = EntityType::FallingBlock, Transform)]
pub struct Falling {
    pub fall: Fall,
    pub start_age: i32,
}

impl Falling {
    #[must_use]
    pub const fn age(&self, age: Age) -> i32 {
        self.start_age.saturating_add_unsigned(age.get())
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PendingFall {
    pub start: Start,
    pub expected: BlockStateId,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landed {
    pub landing: Landing,
    pub cell: TargetCell,
}
