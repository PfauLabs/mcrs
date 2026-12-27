use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::system::Query;
use glam::DVec3;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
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

pub(crate) type Subject = (
    Option<&'static EntityType>,
    Option<&'static Body>,
    Option<&'static Transform>,
    Has<Player>,
);

pub(crate) struct MobLootWorld<'a, 'w, 's> {
    pub(crate) subjects: &'a Query<'w, 's, Subject>,
    pub(crate) died: Entity,
    pub(crate) death_position: DVec3,
}

impl EntityView for MobLootWorld<'_, '_, '_> {
    type Entity = Entity;

    fn entity_type(&self, entity: Entity) -> Option<Id<EntityType>> {
        let (entity_type, _, _, player) = self.subjects.get(entity).ok()?;
        if player {
            return Some(EntityType::Player.id());
        }
        entity_type.map(|entity_type| entity_type.id())
    }

    fn position(&self, entity: Entity) -> Option<DVec3> {
        if entity == self.died {
            return Some(self.death_position);
        }
        let (_, body, transform, _) = self.subjects.get(entity).ok()?;
        body.map(|body| body.state().position)
            .or_else(|| transform.map(|transform| transform.translation))
    }
}

impl LocationView for MobLootWorld<'_, '_, '_> {
    fn block_state(&self, _: BlockPos) -> Option<BlockStateId> {
        None
    }
}

impl ScoreView<Entity> for MobLootWorld<'_, '_, '_> {
    fn score(&self, _: ScoreHolder<'_, Entity>, _: &str) -> Option<i32> {
        None
    }
}

impl StorageView for MobLootWorld<'_, '_, '_> {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

impl EnvironmentView for MobLootWorld<'_, '_, '_> {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

impl WeatherView for MobLootWorld<'_, '_, '_> {
    fn weather(&self) -> Option<WeatherLevel> {
        None
    }
}

impl ClockView for MobLootWorld<'_, '_, '_> {
    fn total_ticks(&self, _: Id<WorldClock>) -> Option<i64> {
        None
    }
}
