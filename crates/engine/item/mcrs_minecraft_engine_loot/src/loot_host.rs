use crate::held_stacks::{HeldStacks, Inventories, equipment, slot};
use crate::loot_roll::{LootRoll, LootRollError, LootStream};
use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{Has, QueryData, With};
use bevy_ecs::relationship::RelationshipTarget;
use bevy_ecs::system::{Local, Query, Res, SystemParam};
use core::mem;
use glam::DVec3;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_dimension::{Dimension, HasWeather};
use mcrs_minecraft_engine_entity::{FallDistance, Passengers, Player, Riding, Transform, Velocity};
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_mob::{AttackTarget, EntityIndex, Mob};
use mcrs_minecraft_engine_player_state::{CarriedFileState, PlayerSprinting};
use mcrs_minecraft_engine_section::{ColumnIndex, ColumnSections, SectionIndex, SectionStage};
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_location_predicate::LocationView;
use mcrs_minecraft_loot_condition::{
    ClockView, EnvironmentView, LootContext, LootInputs, NbtNumber, ScoreHolder, ScoreView,
    StorageView, WeatherView,
};
use mcrs_minecraft_loot_table::{BakedLoot, KeyedSeed, LootScratch};
use mcrs_minecraft_mob_effect::{ActiveEffects, EffectDuration};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::{Age, OnGround};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_predicate::{ActiveEffect, EntityView};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

#[derive(QueryData)]
pub(crate) struct Facts {
    pub(crate) entity_type: Option<&'static EntityType>,
    pub(crate) transform: Option<&'static Transform>,
    pub(crate) velocity: Option<&'static Velocity>,
    pub(crate) on_ground: Option<&'static OnGround>,
    pub(crate) fall_distance: Option<&'static FallDistance>,
    pub(crate) pose: Option<&'static Pose>,
    pub(crate) sprinting: Option<&'static PlayerSprinting>,
    pub(crate) effects: Option<&'static ActiveEffects>,
    pub(crate) riding: Option<&'static Riding>,
    pub(crate) passengers: Option<&'static Passengers>,
    pub(crate) kinematics: Option<Kinematics>,
    pub(crate) age: Option<&'static Age>,
    pub(crate) mob: Option<&'static Mob>,
    pub(crate) attack_target: Option<&'static AttackTarget>,
    pub(crate) carried: Option<&'static CarriedFileState>,
    pub(crate) player: Has<Player>,
    pub(crate) living: Has<Health>,
}

#[derive(SystemParam)]
pub struct LootHost<'w, 's> {
    pub(crate) facts: Query<'w, 's, Facts>,
    pub(crate) dimension:
        Query<'w, 's, (&'static ColumnIndex, &'static SectionIndex), With<Dimension>>,
    pub(crate) columns: Query<'w, 's, &'static ColumnSections>,
    pub(crate) stages: Query<'w, 's, &'static SectionStage>,
    pub(crate) weather: Option<Res<'w, Weather>>,
    pub(crate) weather_dimensions: Query<'w, 's, (), (With<Dimension>, With<HasWeather>)>,
    pub(crate) clocks: Option<Res<'w, WorldClocks>>,
    inventories: Inventories<'w, 's>,
    index: Option<Res<'w, EntityIndex>>,
    pub(crate) held: Local<'s, Vec<HeldStacks>>,
    reached: Local<'s, Vec<Entity>>,
    loot: Option<Res<'w, Baked<BakedLoot>>>,
    seed: Option<Res<'w, WorldSeed>>,
    time: Option<Res<'w, GameTime>>,
    scratch: Local<'s, LootScratch>,
    pub(crate) placed: Local<'s, Option<(Entity, DVec3)>>,
}

impl LootHost<'_, '_> {
    pub fn prepare(&mut self, context: &LootContext<'_, Entity>) {
        self.held.clear();
        self.reached.clear();
        for entity in [
            context.this_entity,
            context.attacking_entity,
            context.direct_attacking_entity,
            context.last_damage_player,
            context.target_entity,
            context.interacting_entity,
        ]
        .into_iter()
        .flatten()
        {
            reach(&mut self.reached, entity);
        }
        let mut next = 0;
        while let Some(&entity) = self.reached.get(next) {
            next += 1;
            self.inventories.read(entity, &mut self.held);
            let Ok(facts) = self.facts.get(entity) else {
                continue;
            };
            if let Some(target) = facts
                .attack_target
                .and_then(|target| self.index.as_deref()?.get(target.get()?))
            {
                reach(&mut self.reached, target);
            }
            if let Some(riding) = facts.riding {
                reach(&mut self.reached, riding.0);
            }
            for passenger in facts.passengers.iter().flat_map(|riders| riders.iter()) {
                reach(&mut self.reached, passenger);
            }
        }
    }

    pub fn roll(
        &mut self,
        roll: &LootRoll<'_>,
        stacks: &mut Vec<Option<ItemStack>>,
    ) -> Result<(), LootRollError> {
        self.prepare(&roll.context);
        *self.placed = roll.placed;
        let mut scratch = mem::take(&mut *self.scratch);
        let outcome = self.roll_prepared(roll, &mut scratch, stacks);
        *self.scratch = scratch;
        *self.placed = None;
        outcome
    }

    fn roll_prepared(
        &self,
        roll: &LootRoll<'_>,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) -> Result<(), LootRollError> {
        let loot = self.loot.as_deref().ok_or(LootRollError::NotBaked)?;
        let inputs = LootInputs {
            named: &loot.named,
            context: &roll.context,
            world: self,
        };
        match roll.stream {
            LootStream::Keyed(source) => {
                let mut random = loot.tables.keyed_stream(KeyedSeed {
                    world: self.seed.as_deref().map_or(0, |seed| seed.0),
                    table: roll.table,
                    tick: self
                        .time
                        .as_deref()
                        .map_or(0, |time| time.0.cast_unsigned()),
                    source,
                })?;
                loot.tables
                    .roll(roll.table, inputs, &mut random, scratch, stacks)?;
            }
            LootStream::Seeded(seed) => {
                let mut random = LegacyRandom::new(seed.cast_unsigned());
                loot.tables
                    .roll(roll.table, inputs, &mut random, scratch, stacks)?;
            }
        }
        Ok(())
    }
}

fn reach(reached: &mut Vec<Entity>, entity: Entity) {
    if !reached.contains(&entity) {
        reached.push(entity);
    }
}

impl LocationView for LootHost<'_, '_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockStateId> {
        let (_, sections) = self.dimension.single().ok()?;
        sections.block_state(pos)
    }

    fn is_loaded(&self, pos: BlockPos) -> bool {
        let Ok((columns, _)) = self.dimension.single() else {
            return false;
        };
        columns
            .get(&ColumnPos::new(
                pos.x >> SectionPos::BITS,
                pos.z >> SectionPos::BITS,
            ))
            .and_then(|slot| self.columns.get(slot.entity).ok())
            .is_some_and(|column| column.is_loaded(&self.stages))
    }
}

impl EntityView for LootHost<'_, '_> {
    type Entity = Entity;

    fn entity_type(&self, entity: Entity) -> Option<Id<EntityType>> {
        let facts = self.facts.get(entity).ok()?;
        match facts.entity_type {
            Some(entity_type) => Some(entity_type.id()),
            None => facts.player.then(|| EntityType::Player.id()),
        }
    }

    fn position(&self, entity: Entity) -> Option<DVec3> {
        match *self.placed {
            Some((placed, position)) if placed == entity => Some(position),
            _ => Some(self.facts.get(entity).ok()?.transform?.translation),
        }
    }

    fn is_on_ground(&self, entity: Entity) -> Option<bool> {
        Some(self.facts.get(entity).ok()?.on_ground?.0)
    }

    fn fall_distance(&self, entity: Entity) -> Option<f64> {
        Some(self.facts.get(entity).ok()?.fall_distance?.0)
    }

    fn reported_movement(&self, entity: Entity) -> Option<DVec3> {
        let facts = self.facts.get(entity).ok()?;
        if facts.player {
            return None;
        }
        Some(facts.velocity?.0)
    }

    fn pose(&self, entity: Entity) -> Option<Pose> {
        self.facts.get(entity).ok()?.pose.copied()
    }

    fn is_sprinting(&self, entity: Entity) -> Option<bool> {
        Some(self.facts.get(entity).ok()?.sprinting?.is_sprinting())
    }

    fn is_living(&self, entity: Entity) -> Option<bool> {
        Some(self.facts.get(entity).ok()?.living)
    }

    fn active_effect(&self, entity: Entity, effect: Id<MobEffect>) -> Option<ActiveEffect> {
        let effects = self.facts.get(entity).ok()?.effects?;
        let held = effects.get(MobEffect::from_id(effect)?)?;
        Some(ActiveEffect {
            amplifier: i32::from(held.level.amplifier),
            duration: match held.level.duration {
                EffectDuration::Ticks(ticks) => i32::try_from(ticks).unwrap_or(i32::MAX),
                EffectDuration::Infinite => -1,
            },
            ambient: held.level.flags.ambient,
            visible: held.level.flags.visible,
        })
    }

    fn equipment(&self, entity: Entity, slot: EquipmentSlot) -> Option<ItemSubject<'_>> {
        equipment(&self.held, entity, slot)
    }

    fn slot(&self, entity: Entity, number: u16) -> Option<ItemSubject<'_>> {
        slot(&self.held, entity, number)
    }

    fn support_position(&self, entity: Entity) -> Option<BlockPos> {
        self.facts.get(entity).ok()?.kinematics?.state().support
    }

    fn tick_count(&self, entity: Entity) -> Option<u32> {
        Some(self.facts.get(entity).ok()?.age?.get())
    }

    fn attack_target(&self, entity: Entity) -> Option<Entity> {
        let target = self.facts.get(entity).ok()?.attack_target?.get()?;
        self.index.as_deref()?.get(target)
    }

    fn team(&self, entity: Entity) -> Option<&str> {
        self.facts.get(entity).ok()?.carried?.team.as_deref()
    }

    fn has_scoreboard_tag(&self, entity: Entity, tag: &str) -> Option<bool> {
        let facts = self.facts.get(entity).ok()?;
        let tags = match (facts.mob, facts.carried) {
            (Some(mob), _) => mob.tags.as_slice(),
            (None, Some(carried)) if facts.player => carried.tags.as_slice(),
            (None, None) if facts.player => &[],
            (None, _) => return None,
        };
        Some(tags.iter().any(|held| held == tag))
    }

    fn vehicle(&self, entity: Entity) -> Option<Entity> {
        Some(self.facts.get(entity).ok()?.riding?.0)
    }

    fn passengers(&self, entity: Entity) -> Option<impl Iterator<Item = Entity>> {
        Some(self.facts.get(entity).ok()?.passengers?.iter())
    }
}

impl ScoreView<Entity> for LootHost<'_, '_> {
    fn score(&self, _: ScoreHolder<'_, Entity>, _: &str) -> Option<i32> {
        None
    }
}

impl StorageView for LootHost<'_, '_> {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

impl EnvironmentView for LootHost<'_, '_> {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

impl WeatherView for LootHost<'_, '_> {
    fn weather(&self) -> Option<WeatherLevel> {
        self.weather
            .as_deref()
            .filter(|_| !self.weather_dimensions.is_empty())
            .map(|weather| weather.level)
    }
}

impl ClockView for LootHost<'_, '_> {
    fn total_ticks(&self, clock: Id<WorldClock>) -> Option<i64> {
        Some(self.clocks.as_deref()?.get(clock)?.total_ticks)
    }
}
