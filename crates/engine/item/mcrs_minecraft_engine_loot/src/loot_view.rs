use bevy_ecs::entity::Entity;
use bevy_ecs::query::{Has, QueryData, With};
use bevy_ecs::relationship::RelationshipTarget;
use bevy_ecs::system::{Query, Res, SystemParam};
use glam::DVec3;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_dimension::{Dimension, HasWeather};
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_entity::{Passengers, Player, Riding};
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_mob::{AttackTarget, Mob};
use mcrs_minecraft_engine_player_state::CarriedFileState;
use mcrs_minecraft_engine_section::{ColumnIndex, ColumnSections, SectionIndex, SectionStage};
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{PlayerSprinting, Tags};
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_environment_attribute::AttributeValue;
use mcrs_minecraft_environment_damage::FireTicks;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_inventory_player::{ArmourSlot, MAIN, OFF_HAND};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_stack::{Count, Kind, Patch};
use mcrs_minecraft_location_predicate::LocationView;
use mcrs_minecraft_loot_condition::{
    ClockView, EnvironmentView, NbtNumber, ScoreHolder, ScoreView, StorageView, WeatherView,
};
use mcrs_minecraft_mob_effect::{ActiveEffects, EffectDuration};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::{Age, FallDistance, OnGround, Transform, Velocity};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_predicate::{ActiveEffect, EntityView};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

#[derive(QueryData)]
pub(crate) struct Facts {
    entity_type: Option<&'static EntityType>,
    transform: Option<&'static Transform>,
    velocity: Option<&'static Velocity>,
    on_ground: Option<&'static OnGround>,
    fall_distance: Option<&'static FallDistance>,
    pose: Option<&'static Pose>,
    sprinting: Option<&'static PlayerSprinting>,
    fire: Option<&'static FireTicks>,
    fire_immune: Option<&'static FireImmune>,
    effects: Option<&'static ActiveEffects>,
    riding: Option<&'static Riding>,
    passengers: Option<&'static Passengers>,
    kinematics: Option<Kinematics>,
    age: Option<&'static Age>,
    mob: Has<Mob>,
    tags: Option<&'static Tags>,
    attack_target: Option<&'static AttackTarget>,
    carried: Option<&'static CarriedFileState>,
    player: Has<Player>,
    living: Has<Health>,
}

#[derive(SystemParam)]
pub(crate) struct LootFacts<'w, 's> {
    pub(crate) entities: Query<'w, 's, Facts>,
    pub(crate) dimension:
        Query<'w, 's, (&'static ColumnIndex, &'static SectionIndex), With<Dimension>>,
    pub(crate) columns: Query<'w, 's, &'static ColumnSections>,
    pub(crate) stages: Query<'w, 's, &'static SectionStage>,
    pub(crate) weather: Res<'w, Weather>,
    pub(crate) weather_dimensions: Query<'w, 's, (), (With<Dimension>, With<HasWeather>)>,
    pub(crate) clocks: Res<'w, WorldClocks>,
    pub(crate) players: Query<'w, 's, (&'static Slots, &'static Selected)>,
    pub(crate) stacks: Query<'w, 's, (&'static Kind, &'static Count, &'static Patch)>,
    pub(crate) index: Res<'w, EntityIndex>,
}

pub struct LootView<'a, 'w, 's> {
    pub(crate) facts: &'a LootFacts<'w, 's>,
    pub(crate) placed: Option<(Entity, DVec3)>,
}

impl LootView<'_, '_, '_> {
    fn subject(&self, stack: Option<Entity>) -> ItemSubject<'_> {
        stack
            .and_then(|stack| self.facts.stacks.get(stack).ok())
            .map_or(ItemSubject::Empty, |(&kind, &count, patch)| {
                ItemSubject::Stack { kind, count, patch }
            })
    }
}

impl LocationView for LootView<'_, '_, '_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockStateId> {
        let (_, sections) = self.facts.dimension.single().ok()?;
        sections.block_state(pos)
    }

    fn is_loaded(&self, pos: BlockPos) -> bool {
        let Ok((columns, _)) = self.facts.dimension.single() else {
            return false;
        };
        columns
            .get(&ColumnPos::new(
                pos.x >> SectionPos::BITS,
                pos.z >> SectionPos::BITS,
            ))
            .and_then(|slot| self.facts.columns.get(slot.entity).ok())
            .is_some_and(|column| column.is_loaded(&self.facts.stages))
    }
}

impl EntityView for LootView<'_, '_, '_> {
    type Entity = Entity;

    fn entity_type(&self, entity: Entity) -> Option<Id<EntityType>> {
        let facts = self.facts.entities.get(entity).ok()?;
        match facts.entity_type {
            Some(entity_type) => Some(entity_type.id()),
            None => facts.player.then(|| EntityType::Player.id()),
        }
    }

    fn position(&self, entity: Entity) -> Option<DVec3> {
        match self.placed {
            Some((placed, position)) if placed == entity => Some(position),
            _ => Some(self.facts.entities.get(entity).ok()?.transform?.translation),
        }
    }

    fn is_on_ground(&self, entity: Entity) -> Option<bool> {
        Some(self.facts.entities.get(entity).ok()?.on_ground?.0)
    }

    fn fall_distance(&self, entity: Entity) -> Option<f64> {
        Some(self.facts.entities.get(entity).ok()?.fall_distance?.0)
    }

    fn reported_movement(&self, entity: Entity) -> Option<DVec3> {
        let facts = self.facts.entities.get(entity).ok()?;
        if facts.player {
            return None;
        }
        Some(facts.velocity?.0)
    }

    fn is_burning(&self, entity: Entity) -> Option<bool> {
        let facts = self.facts.entities.get(entity).ok()?;
        Some(
            facts.fire.is_some_and(|fire| fire.is_burning())
                && !FireImmune::of_entity(facts.fire_immune, facts.entity_type),
        )
    }

    fn pose(&self, entity: Entity) -> Option<Pose> {
        self.facts.entities.get(entity).ok()?.pose.copied()
    }

    fn is_sprinting(&self, entity: Entity) -> Option<bool> {
        Some(self.facts.entities.get(entity).ok()?.sprinting?.0)
    }

    fn is_living(&self, entity: Entity) -> Option<bool> {
        Some(self.facts.entities.get(entity).ok()?.living)
    }

    fn active_effect(&self, entity: Entity, effect: Id<MobEffect>) -> Option<ActiveEffect> {
        let effects = self.facts.entities.get(entity).ok()?.effects?;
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
        let (slots, selected) = self.facts.players.get(entity).ok()?;
        let index = match slot {
            EquipmentSlot::MainHand => Some(u16::from(selected.0)),
            EquipmentSlot::OffHand => Some(OFF_HAND),
            EquipmentSlot::Feet => Some(ArmourSlot::Feet.index()),
            EquipmentSlot::Legs => Some(ArmourSlot::Legs.index()),
            EquipmentSlot::Chest => Some(ArmourSlot::Chest.index()),
            EquipmentSlot::Head => Some(ArmourSlot::Head.index()),
            EquipmentSlot::Body | EquipmentSlot::Saddle => None,
        };
        Some(self.subject(index.and_then(|index| slots.get(usize::from(index)))))
    }

    fn slot(&self, entity: Entity, number: u16) -> Option<ItemSubject<'_>> {
        let equipment = EquipmentSlot::ALL
            .into_iter()
            .find(|slot| slot.number() == number);
        match equipment {
            Some(EquipmentSlot::Body | EquipmentSlot::Saddle) => None,
            Some(slot) => self.equipment(entity, slot),
            None => {
                let (slots, _) = self.facts.players.get(entity).ok()?;
                MAIN.contains(&number)
                    .then(|| self.subject(slots.get(usize::from(number))))
            }
        }
    }

    fn support_position(&self, entity: Entity) -> Option<BlockPos> {
        self.facts
            .entities
            .get(entity)
            .ok()?
            .kinematics?
            .state()
            .support
    }

    fn tick_count(&self, entity: Entity) -> Option<u32> {
        Some(self.facts.entities.get(entity).ok()?.age?.get())
    }

    fn attack_target(&self, entity: Entity) -> Option<Entity> {
        let target = self.facts.entities.get(entity).ok()?.attack_target?.get();
        self.facts.index.get(target)
    }

    fn team(&self, entity: Entity) -> Option<&str> {
        self.facts
            .entities
            .get(entity)
            .ok()?
            .carried?
            .team
            .as_deref()
    }

    fn has_scoreboard_tag(&self, entity: Entity, tag: &str) -> Option<bool> {
        let facts = self.facts.entities.get(entity).ok()?;
        let tags = match (facts.tags, facts.carried) {
            (Some(tags), _) => tags.0.as_slice(),
            (None, Some(carried)) if facts.player => carried.tags.as_slice(),
            (None, _) if facts.player || facts.mob => &[],
            (None, _) => return None,
        };
        Some(tags.iter().any(|held| held == tag))
    }

    fn vehicle(&self, entity: Entity) -> Option<Entity> {
        Some(self.facts.entities.get(entity).ok()?.riding?.0)
    }

    fn passengers(&self, entity: Entity) -> Option<impl Iterator<Item = Entity>> {
        Some(self.facts.entities.get(entity).ok()?.passengers?.iter())
    }
}

impl ScoreView<Entity> for LootView<'_, '_, '_> {
    fn score(&self, _: ScoreHolder<'_, Entity>, _: &str) -> Option<i32> {
        None
    }
}

impl StorageView for LootView<'_, '_, '_> {
    fn storage_number(&self, _: ResourceLocation<'_>, _: &NbtPath) -> Option<NbtNumber> {
        None
    }
}

impl EnvironmentView for LootView<'_, '_, '_> {
    fn environment_value(
        &self,
        _: EnvironmentAttribute,
        _: Option<DVec3>,
    ) -> Option<AttributeValue> {
        None
    }
}

impl WeatherView for LootView<'_, '_, '_> {
    fn weather(&self) -> Option<WeatherLevel> {
        (!self.facts.weather_dimensions.is_empty()).then_some(self.facts.weather.level)
    }
}

impl ClockView for LootView<'_, '_, '_> {
    fn total_ticks(&self, clock: Id<WorldClock>) -> Option<i64> {
        Some(self.facts.clocks.get(clock)?.total_ticks)
    }
}
