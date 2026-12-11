use crate::dimension_targets::DimensionTargets;
use crate::player_targets::PlayerTargets;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct CommandTargets {
    pub dimensions: DimensionTargets,
    pub players: PlayerTargets,
}
