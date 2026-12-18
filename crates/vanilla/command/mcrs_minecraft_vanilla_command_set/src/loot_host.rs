use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_location_predicate::LocationView;
use mcrs_minecraft_loot_condition::{
    ClockView, EnvironmentView, NbtNumber, ScoreHolder, ScoreView, StorageView, WeatherView,
};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::EntityView;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::dimension_view::DimensionView;
use crate::set::VanillaWorld;

#[derive(Clone, Copy)]
pub struct CommandLootHost<'a, 'w, 's> {
    dimension: &'a DimensionView<'w, 's>,
    world: &'a VanillaWorld<'w, 's>,
}

impl<'a, 'w, 's> CommandLootHost<'a, 'w, 's> {
    #[must_use]
    pub fn new(dimension: &'a DimensionView<'w, 's>, world: &'a VanillaWorld<'w, 's>) -> Self {
        Self { dimension, world }
    }
}

impl LocationView for CommandLootHost<'_, '_, '_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockStateId> {
        self.dimension.block_state([pos.x, pos.y, pos.z])
    }

    fn is_loaded(&self, pos: BlockPos) -> bool {
        self.dimension.loaded(pos.x, pos.z)
    }
}

impl EntityView for CommandLootHost<'_, '_, '_> {
    type Entity = Entity;

    fn entity_type(&self, entity: Entity) -> Option<Id<EntityType>> {
        match self.world.body_of(entity) {
            Some(body) => Some(body.entity_type().id()),
            None => self
                .world
                .player_of(entity)
                .map(|_| EntityType::Player.id()),
        }
    }

    fn position(&self, entity: Entity) -> Option<DVec3> {
        match self.world.body_of(entity) {
            Some(body) => Some(body.position()),
            None => Some(self.world.player_of(entity)?.position),
        }
    }

    fn is_on_ground(&self, entity: Entity) -> Option<bool> {
        match self.world.body_of(entity) {
            Some(body) => Some(body.state.body.flags.on_ground),
            None => Some(self.world.player_of(entity)?.on_ground),
        }
    }
}

impl ScoreView<Entity> for CommandLootHost<'_, '_, '_> {
    fn score(&self, _: ScoreHolder<'_, Entity>, _: &str) -> Option<i32> {
        None
    }
}

impl StorageView for CommandLootHost<'_, '_, '_> {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

impl EnvironmentView for CommandLootHost<'_, '_, '_> {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

impl WeatherView for CommandLootHost<'_, '_, '_> {
    fn rain_strength(&self) -> Option<f32> {
        let weather = self.world.weather()?;
        Some(if weather.raining { 1.0 } else { 0.0 })
    }

    fn thunder_strength(&self) -> Option<f32> {
        let weather = self.world.weather()?;
        Some(if weather.thundering { 1.0 } else { 0.0 })
    }
}

impl ClockView for CommandLootHost<'_, '_, '_> {
    fn total_ticks(&self, clock: Id<WorldClock>) -> Option<i64> {
        Some(self.world.clocks()?.get(clock)?.total_ticks)
    }
}
