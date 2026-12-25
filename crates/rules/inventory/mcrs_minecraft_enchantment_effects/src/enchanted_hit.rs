use glam::DVec3;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_location_predicate::LocationView;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{
    ClockView, EnvironmentView, LootContext, NbtNumber, ScoreHolder, ScoreView, StorageView,
    WeatherView,
};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::{DamageSource, EntityView};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnchantedHit {
    pub victim: EntityType,
    pub victim_position: DVec3,
    pub damage_type: Id<DamageType>,
    pub attacker: Option<EntityType>,
    pub direct_attacker: Option<EntityType>,
    pub is_direct: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Victim,
    Attacker,
    Direct,
}

#[derive(Debug)]
pub(crate) struct HitWorld(pub(crate) EnchantedHit);

impl EnchantedHit {
    pub(crate) fn context(&self) -> Option<LootContext<'static, Role>> {
        let mut context = LootContext::try_new(ContextKeySet::EnchantedDamage)?;
        let attacking = self.attacker.map(|_| Role::Attacker);
        let direct = if self.is_direct {
            attacking
        } else {
            (self.direct_attacker.is_some() || attacking.is_none()).then_some(Role::Direct)
        };
        context.this_entity = Some(Role::Victim);
        context.origin = Some(self.victim_position);
        context.attacking_entity = attacking;
        context.direct_attacking_entity = direct;
        context.damage_source = Some(DamageSource {
            damage_type: self.damage_type,
            direct_entity: direct,
            causing_entity: attacking,
        });
        Some(context)
    }
}

impl EntityView for HitWorld {
    type Entity = Role;

    fn entity_type(&self, entity: Role) -> Option<Id<EntityType>> {
        let kind = match entity {
            Role::Victim => Some(self.0.victim),
            Role::Attacker => self.0.attacker,
            Role::Direct => self.0.direct_attacker,
        };
        kind.map(|kind| kind.id())
    }
}

impl LocationView for HitWorld {
    fn block_state(&self, _: BlockPos) -> Option<BlockStateId> {
        None
    }
}

impl ScoreView<Role> for HitWorld {
    fn score(&self, _: ScoreHolder<'_, Role>, _: &str) -> Option<i32> {
        None
    }
}

impl StorageView for HitWorld {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

impl EnvironmentView for HitWorld {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

impl WeatherView for HitWorld {
    fn weather(&self) -> Option<WeatherLevel> {
        None
    }
}

impl ClockView for HitWorld {
    fn total_ticks(&self, _: Id<WorldClock>) -> Option<i64> {
        None
    }
}
