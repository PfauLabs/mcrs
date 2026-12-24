use core::fmt;
use core::num::NonZeroU32;
use serde::ser::SerializeMap;
use std::collections::BTreeMap;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::is_default;
use mcrs_minecraft_data_value::{DataValueRef, data_value};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;

use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::shapes::{
    ENTITY_COMPONENTS_ROOT, ENTITY_PREDICATES_ROOT, MOB_EFFECTS_PREDICATE_ROOT, SHAPES,
};
use mcrs_minecraft_item_shape::{
    EntryKey, EntryRef, Leaf, NameLookup, RootId, ShapeError, ValueRef, ValueView,
};
use mcrs_minecraft_item_shape_codec::{
    EntityComponentsFile, EntityPredicatesFile, MobEffectsFile, SavedSeed,
};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::{Named, Refs, Registries, Resolve, Resolved, registry_value};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use serde::de::{DeserializeSeed, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::baked_entity_predicate::{BakedEntityPredicate, DeferredTest, EffectTest, LivingTest};
use crate::distance_predicate::DistancePredicate;
use crate::entity_flags_predicate::EntityFlagsPredicate;
use crate::entity_tags_predicate::EntityTagsPredicate;
use crate::equipment_predicate::EquipmentPredicate;
use crate::movement_predicate::MovementPredicate;
use crate::nbt_predicate::NbtPredicate;
use crate::predicate_issue::PredicateIssue;
use crate::slots_predicate::SlotsPredicate;
use mcrs_minecraft_location_predicate::BakedLocationPredicate;
use mcrs_minecraft_location_predicate::LocationPredicate;
use mcrs_minecraft_predicate_key::custom_stat_keys::CustomStat;
use mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::EntitySubPredicateType;
use mcrs_minecraft_predicate_key::stat_type_keys::StatType;

const MAX_NESTED_ENTITY_PREDICATES: usize = 32;
const UNREADABLE: PredicateIssue = PredicateIssue::UnreadableEntityPredicate(None);
const EFFECT_AMPLIFIER: u8 = 0;
const EFFECT_DURATION: u8 = 1;
const EFFECT_AMBIENT: u8 = 2;
const EFFECT_VISIBLE: u8 = 3;

#[derive(Clone, Debug, Default, PartialEq, Resolve)]
pub struct EntityPredicate<M: Refs = Resolved> {
    entity_type: Option<M::Set<EntityType>>,
    location: Option<LocationPredicate<M>>,
    stepping_on: Option<LocationPredicate<M>>,
    movement_affected_by: Option<LocationPredicate<M>>,
    distance: Option<DistancePredicate>,
    movement: Option<MovementPredicate>,
    effects: Option<MobEffectsFile>,
    nbt: Option<NbtPredicate>,
    flags: Option<EntityFlagsPredicate>,
    equipment: Option<EquipmentPredicate>,
    periodic_tick: Option<NonZeroU32>,
    vehicle: Option<Box<EntityPredicate<M>>>,
    passenger: Option<Box<EntityPredicate<M>>>,
    targeted_entity: Option<Box<EntityPredicate<M>>>,
    team: Option<String>,
    slots: Option<SlotsPredicate>,
    components: Option<EntityComponentsFile>,
    predicates: Option<EntityPredicatesFile>,
    entity_tags: Option<EntityTagsPredicate>,
    type_specific: Vec<TypeSpecificPredicate<M>>,
}

impl Serialize for EntityPredicate<Named> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use EntitySubPredicateType as Kind;
        let mut map = serializer.serialize_map(None)?;
        let map_ref = &mut map;
        write_present(map_ref, Kind::EntityType, self.entity_type.as_ref())?;
        write_present(map_ref, Kind::Location, self.location.as_ref())?;
        write_present(map_ref, Kind::SteppingOn, self.stepping_on.as_ref())?;
        write_present(
            map_ref,
            Kind::MovementAffectedBy,
            self.movement_affected_by.as_ref(),
        )?;
        write_present(map_ref, Kind::Distance, self.distance.as_ref())?;
        write_present(map_ref, Kind::Movement, self.movement.as_ref())?;
        write_present(map_ref, Kind::Effects, self.effects.as_ref())?;
        write_present(map_ref, Kind::Nbt, self.nbt.as_ref())?;
        write_present(map_ref, Kind::Flags, self.flags.as_ref())?;
        write_present(map_ref, Kind::Equipment, self.equipment.as_ref())?;
        write_present(map_ref, Kind::PeriodicTick, self.periodic_tick.as_ref())?;
        write_present(map_ref, Kind::Vehicle, self.vehicle.as_ref())?;
        write_present(map_ref, Kind::Passenger, self.passenger.as_ref())?;
        write_present(map_ref, Kind::TargetedEntity, self.targeted_entity.as_ref())?;
        write_present(map_ref, Kind::Team, self.team.as_ref())?;
        write_present(map_ref, Kind::Slots, self.slots.as_ref())?;
        write_present(map_ref, Kind::Components, self.components.as_ref())?;
        write_present(map_ref, Kind::Predicates, self.predicates.as_ref())?;
        write_present(map_ref, Kind::EntityTags, self.entity_tags.as_ref())?;
        for predicate in &self.type_specific {
            match predicate {
                TypeSpecificPredicate::Lightning(value) => {
                    map.serialize_entry(Kind::TypeSpecificLightning.as_static_str(), value)
                }
                TypeSpecificPredicate::FishingHook(value) => {
                    map.serialize_entry(Kind::TypeSpecificFishingHook.as_static_str(), value)
                }
                TypeSpecificPredicate::Player(value) => {
                    map.serialize_entry(Kind::TypeSpecificPlayer.as_static_str(), value)
                }
                TypeSpecificPredicate::CubeMob(value) => {
                    map.serialize_entry(Kind::TypeSpecificCubeMob.as_static_str(), value)
                }
                TypeSpecificPredicate::Raider(value) => {
                    map.serialize_entry(Kind::TypeSpecificRaider.as_static_str(), value)
                }
                TypeSpecificPredicate::Sheep(value) => {
                    map.serialize_entry(Kind::TypeSpecificSheep.as_static_str(), value)
                }
            }?;
        }
        map.end()
    }
}

fn write_present<M: SerializeMap>(
    map: &mut M,
    kind: EntitySubPredicateType,
    value: Option<&impl Serialize>,
) -> Result<(), M::Error> {
    match value {
        Some(value) => map.serialize_entry(kind.as_static_str(), value),
        None => Ok(()),
    }
}

impl<'de> Deserialize<'de> for EntityPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(EntityPredicateVisitor)
    }
}

struct EntityPredicateVisitor;

impl<'de> Visitor<'de> for EntityPredicateVisitor {
    type Value = EntityPredicate<Named>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map of entity sub-predicate types to sub-predicates")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut predicate = EntityPredicate::<Named>::default();
        while let Some(key) = map.next_key::<String>()? {
            let Some(kind) = EntitySubPredicateType::read(&key) else {
                return Err(A::Error::custom(format_args!(
                    "unknown entity sub-predicate type {key}"
                )));
            };
            let repeated = match kind {
                EntitySubPredicateType::EntityType => put(&mut predicate.entity_type, &mut map)?,
                EntitySubPredicateType::Location => put(&mut predicate.location, &mut map)?,
                EntitySubPredicateType::SteppingOn => put(&mut predicate.stepping_on, &mut map)?,
                EntitySubPredicateType::MovementAffectedBy => {
                    put(&mut predicate.movement_affected_by, &mut map)?
                }
                EntitySubPredicateType::Distance => put(&mut predicate.distance, &mut map)?,
                EntitySubPredicateType::Movement => put(&mut predicate.movement, &mut map)?,
                EntitySubPredicateType::Effects => put(&mut predicate.effects, &mut map)?,
                EntitySubPredicateType::Nbt => put(&mut predicate.nbt, &mut map)?,
                EntitySubPredicateType::Flags => put(&mut predicate.flags, &mut map)?,
                EntitySubPredicateType::Equipment => put(&mut predicate.equipment, &mut map)?,
                EntitySubPredicateType::PeriodicTick => {
                    let ticks: i32 = map.next_value()?;
                    let ticks = u32::try_from(ticks).ok().and_then(NonZeroU32::new);
                    let Some(ticks) = ticks else {
                        return Err(A::Error::custom("periodic_tick must be positive"));
                    };
                    predicate.periodic_tick.replace(ticks).is_some()
                }
                EntitySubPredicateType::Vehicle => put(&mut predicate.vehicle, &mut map)?,
                EntitySubPredicateType::Passenger => put(&mut predicate.passenger, &mut map)?,
                EntitySubPredicateType::TargetedEntity => {
                    put(&mut predicate.targeted_entity, &mut map)?
                }
                EntitySubPredicateType::Team => put(&mut predicate.team, &mut map)?,
                EntitySubPredicateType::Slots => put(&mut predicate.slots, &mut map)?,
                EntitySubPredicateType::Components => put(&mut predicate.components, &mut map)?,
                EntitySubPredicateType::Predicates => put(&mut predicate.predicates, &mut map)?,
                EntitySubPredicateType::EntityTags => put(&mut predicate.entity_tags, &mut map)?,
                EntitySubPredicateType::TypeSpecificLightning => push(
                    &mut predicate.type_specific,
                    TypeSpecificPredicate::Lightning(map.next_value()?),
                ),
                EntitySubPredicateType::TypeSpecificFishingHook => push(
                    &mut predicate.type_specific,
                    TypeSpecificPredicate::FishingHook(map.next_value()?),
                ),
                EntitySubPredicateType::TypeSpecificPlayer => push(
                    &mut predicate.type_specific,
                    TypeSpecificPredicate::Player(map.next_value()?),
                ),
                EntitySubPredicateType::TypeSpecificCubeMob => push(
                    &mut predicate.type_specific,
                    TypeSpecificPredicate::CubeMob(map.next_value()?),
                ),
                EntitySubPredicateType::TypeSpecificRaider => push(
                    &mut predicate.type_specific,
                    TypeSpecificPredicate::Raider(map.next_value()?),
                ),
                EntitySubPredicateType::TypeSpecificSheep => push(
                    &mut predicate.type_specific,
                    TypeSpecificPredicate::Sheep(map.next_value()?),
                ),
            };
            if repeated {
                return Err(A::Error::custom(format_args!("Duplicate key '{key}'")));
            }
        }
        Ok(predicate)
    }
}

fn put<'de, T: Deserialize<'de>, A: MapAccess<'de>>(
    slot: &mut Option<T>,
    map: &mut A,
) -> Result<bool, A::Error> {
    let value = map.next_value()?;
    Ok(slot.replace(value).is_some())
}

fn push(
    kinds: &mut Vec<TypeSpecificPredicate<Named>>,
    predicate: TypeSpecificPredicate<Named>,
) -> bool {
    let repeated = kinds
        .iter()
        .any(|seen| core::mem::discriminant(seen) == core::mem::discriminant(&predicate));
    kinds.push(predicate);
    repeated
}

impl EntityPredicate {
    pub fn bake<L: NameLookup>(
        &self,
        registries: &Registries,
        definitions: &BlockDefinitions,
        names: &L,
    ) -> Result<BakedEntityPredicate, PredicateIssue> {
        if !self.nesting_fits(1) {
            return Err(PredicateIssue::NestingTooDeep);
        }
        self.bake_nested(registries, definitions, names)
    }

    fn nesting_fits(&self, depth: usize) -> bool {
        depth <= MAX_NESTED_ENTITY_PREDICATES
            && self.nested().all(|nested| nested.nesting_fits(depth + 1))
    }

    fn nested(&self) -> impl Iterator<Item = &EntityPredicate> {
        let relatives = [
            self.vehicle.as_deref(),
            self.passenger.as_deref(),
            self.targeted_entity.as_deref(),
        ];
        let type_specific = self
            .type_specific
            .iter()
            .filter_map(TypeSpecificPredicate::nested);
        relatives.into_iter().flatten().chain(type_specific)
    }

    fn bake_nested<L: NameLookup>(
        &self,
        registries: &Registries,
        definitions: &BlockDefinitions,
        names: &L,
    ) -> Result<BakedEntityPredicate, PredicateIssue> {
        let nested = |predicate: Option<&EntityPredicate>| {
            predicate
                .map(|predicate| {
                    predicate
                        .bake_nested(registries, definitions, names)
                        .map(Box::new)
                })
                .transpose()
        };
        let location = |predicate: Option<&LocationPredicate>| {
            predicate
                .map(|predicate| {
                    BakedLocationPredicate::bake(predicate, names, registries, definitions)
                })
                .transpose()
        };
        let mut entity_type = self
            .entity_type
            .as_ref()
            .map(|set| {
                set.members(registries.tags())
                    .map(|ids| ids.iter().map(|id| id.index()).collect::<FixedBitSet>())
                    .ok_or(PredicateIssue::UnloadedEntityTypeTags)
            })
            .transpose()?;
        let components = holds_entries(
            self.components.as_ref().map(EntityComponentsFile::as_ref),
            ENTITY_COMPONENTS_ROOT,
            names,
        )?;
        let predicates = holds_entries(
            self.predicates.as_ref().map(EntityPredicatesFile::as_ref),
            ENTITY_PREDICATES_ROOT,
            names,
        )?;
        let mut deferred = if components || predicates {
            DeferredTest::Unmatched
        } else {
            DeferredTest::Absent
        };
        for predicate in &self.type_specific {
            match predicate.scope() {
                TypeSpecificScope::Every => {}
                TypeSpecificScope::Unmatched => deferred = DeferredTest::Unmatched,
                TypeSpecificScope::EntityTypes(types) => {
                    let required = type_bits(types, registries)?;
                    entity_type = Some(match entity_type {
                        Some(mut allowed) => {
                            allowed.intersect_with(&required);
                            allowed
                        }
                        None => required,
                    });
                }
            }
        }
        let living = match self.equipment {
            Some(_) => LivingTest::Living,
            None => LivingTest::Any,
        };
        let equipment = match &self.equipment {
            Some(equipment) => equipment.bake(registries, names)?,
            None => Box::default(),
        };
        let slots = match &self.slots {
            Some(slots) => slots.bake(registries, names)?,
            None => Box::default(),
        };
        Ok(BakedEntityPredicate {
            entity_type,
            location: location(self.location.as_ref())?,
            stepping_on: location(self.stepping_on.as_ref())?,
            movement_affected_by: location(self.movement_affected_by.as_ref())?,
            distance: self.distance,
            movement: self.movement,
            effects: self
                .effects
                .as_ref()
                .map(|effects| read_effects(effects.as_ref(), names))
                .transpose()?,
            nbt: self.nbt.as_ref().map(|nbt| nbt.0.clone()),
            flags: self.flags,
            living,
            equipment,
            periodic_tick: self.periodic_tick,
            vehicle: nested(self.vehicle.as_deref())?,
            passenger: nested(self.passenger.as_deref())?,
            targeted_entity: nested(self.targeted_entity.as_deref())?,
            team: self.team.clone(),
            slots,
            entity_tags: self.entity_tags.clone(),
            deferred,
        })
    }
}

fn saved_bytes<L: NameLookup>(
    saved: DataValueRef<'_>,
    root: RootId,
    names: &L,
) -> Result<Vec<u8>, PredicateIssue> {
    let mut bytes = Vec::new();
    let seed = SavedSeed::at_root(SHAPES, root, names, &mut bytes).ok_or(UNREADABLE)?;
    seed.deserialize(saved.into_deserializer())
        .map_err(|error| PredicateIssue::UnreadableEntityPredicate(Some(error.to_string())))?;
    Ok(bytes)
}

fn unreadable(error: ShapeError) -> PredicateIssue {
    PredicateIssue::UnreadableEntityPredicate(Some(error.to_string()))
}

fn holds_entries<L: NameLookup>(
    saved: Option<DataValueRef<'_>>,
    root: RootId,
    names: &L,
) -> Result<bool, PredicateIssue> {
    let Some(saved) = saved else {
        return Ok(false);
    };
    let bytes = saved_bytes(saved, root, names)?;
    let value = ValueRef::at_root(&SHAPES, root, &bytes).ok_or(UNREADABLE)?;
    match ValueView::of(value).map_err(unreadable)? {
        ValueView::Entries(mut entries) => Ok(entries.next().is_some()),
        _ => Err(UNREADABLE),
    }
}

fn read_effects<L: NameLookup>(
    saved: DataValueRef<'_>,
    names: &L,
) -> Result<Box<[EffectTest]>, PredicateIssue> {
    let bytes = saved_bytes(saved, MOB_EFFECTS_PREDICATE_ROOT, names)?;
    let value = ValueRef::at_root(&SHAPES, MOB_EFFECTS_PREDICATE_ROOT, &bytes).ok_or(UNREADABLE)?;
    let ValueView::Entries(entries) = ValueView::of(value).map_err(unreadable)? else {
        return Err(UNREADABLE);
    };
    entries
        .map(|entry| {
            let (EntryKey::Value(key), value) = entry.map_err(unreadable)? else {
                return Err(UNREADABLE);
            };
            let ValueView::Entry(EntryRef::Id(id)) = ValueView::of(key).map_err(unreadable)? else {
                return Err(UNREADABLE);
            };
            let kind = u16::try_from(id)
                .ok()
                .and_then(|id| Id::checked(id, MobEffect::ALL.len()))
                .ok_or(UNREADABLE)?;
            let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
                return Err(UNREADABLE);
            };
            let bounds = |index: u8| {
                record
                    .field(index)
                    .and_then(ValueView::int_bounds)
                    .map(|(min, max)| MinMaxBounds { min, max })
                    .map_err(unreadable)
            };
            let flag = |index: u8| match record.field(index).and_then(ValueView::optional) {
                Ok(None) => Ok(None),
                Ok(Some(value)) => match ValueView::of(value) {
                    Ok(ValueView::Leaf(Leaf::Bool(flag))) => Ok(Some(flag)),
                    _ => Err(UNREADABLE),
                },
                Err(_) => Err(UNREADABLE),
            };
            Ok(EffectTest {
                kind,
                amplifier: bounds(EFFECT_AMPLIFIER)?,
                duration: bounds(EFFECT_DURATION)?,
                ambient: flag(EFFECT_AMBIENT)?,
                visible: flag(EFFECT_VISIBLE)?,
            })
        })
        .collect()
}

fn type_bits(types: &[EntityType], registries: &Registries) -> Result<FixedBitSet, PredicateIssue> {
    let entries = registries
        .entries::<EntityType>()
        .ok_or(PredicateIssue::UnloadedEntityTypes)?;
    Ok(types
        .iter()
        .filter_map(|kind| entries.by_name(kind.location()))
        .map(mcrs_minecraft_resource_id::Id::index)
        .collect())
}

#[derive(Clone, Debug, PartialEq, Resolve)]
enum TypeSpecificPredicate<M: Refs = Resolved> {
    Lightning(LightningPredicate<M>),
    FishingHook(FishingHookPredicate),
    Player(Box<PlayerPredicate<M>>),
    CubeMob(CubeMobPredicate),
    Raider(RaiderPredicate),
    Sheep(SheepPredicate),
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct LightningPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    blocks_set_on_fire: MinMaxBounds<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entity_struck: Option<Box<EntityPredicate<M>>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
struct FishingHookPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_open_water: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
struct CubeMobPredicate {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    size: MinMaxBounds<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
struct RaiderPredicate {
    #[serde(default, skip_serializing_if = "is_false")]
    has_raid: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    is_captain: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
struct SheepPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sheared: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TypeSpecificScope {
    Every,
    EntityTypes(&'static [EntityType]),
    Unmatched,
}

impl TypeSpecificPredicate {
    fn scope(&self) -> TypeSpecificScope {
        match self {
            TypeSpecificPredicate::Lightning(lightning)
                if lightning.blocks_set_on_fire.is_any() && lightning.entity_struck.is_none() =>
            {
                TypeSpecificScope::EntityTypes(&[EntityType::LightningBolt])
            }
            TypeSpecificPredicate::FishingHook(FishingHookPredicate {
                in_open_water: None,
            }) => TypeSpecificScope::Every,
            TypeSpecificPredicate::Player(player) if player.tests_only_the_type() => {
                TypeSpecificScope::EntityTypes(&[EntityType::Player])
            }
            TypeSpecificPredicate::CubeMob(cube_mob) if cube_mob.size.is_any() => {
                TypeSpecificScope::EntityTypes(&[
                    EntityType::Slime,
                    EntityType::MagmaCube,
                    EntityType::SulfurCube,
                ])
            }
            TypeSpecificPredicate::Sheep(SheepPredicate { sheared: None }) => {
                TypeSpecificScope::EntityTypes(&[EntityType::Sheep])
            }
            TypeSpecificPredicate::Lightning(_)
            | TypeSpecificPredicate::FishingHook(_)
            | TypeSpecificPredicate::Player(_)
            | TypeSpecificPredicate::CubeMob(_)
            | TypeSpecificPredicate::Raider(_)
            | TypeSpecificPredicate::Sheep(_) => TypeSpecificScope::Unmatched,
        }
    }

    fn nested(&self) -> Option<&EntityPredicate> {
        match self {
            TypeSpecificPredicate::Lightning(lightning) => lightning.entity_struck.as_deref(),
            TypeSpecificPredicate::Player(player) => player.looking_at(),
            TypeSpecificPredicate::FishingHook(_)
            | TypeSpecificPredicate::CubeMob(_)
            | TypeSpecificPredicate::Raider(_)
            | TypeSpecificPredicate::Sheep(_) => None,
        }
    }
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct PlayerPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    level: MinMaxBounds<i32>,
    #[serde(default, skip_serializing_if = "is_default")]
    food: FoodPredicate,
    #[serde(
        default = "every_game_mode",
        skip_serializing_if = "is_every_game_mode"
    )]
    gamemode: Vec<GameMode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    stats: Vec<StatPredicate<M>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    recipes: BTreeMap<ResourceLocationBuf, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    advancements: BTreeMap<ResourceLocationBuf, AdvancementPredicate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    looking_at: Option<Box<EntityPredicate<M>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input: Option<InputPredicate>,
}

impl PlayerPredicate {
    fn tests_only_the_type(&self) -> bool {
        self.level.is_any()
            && self.food.level.is_any()
            && self.food.saturation.is_any()
            && self.gamemode == GameMode::ALL
            && self.stats.is_empty()
            && self.recipes.is_empty()
            && self.advancements.is_empty()
            && self.looking_at.is_none()
            && self.input.is_none()
    }

    fn looking_at(&self) -> Option<&EntityPredicate> {
        self.looking_at.as_deref()
    }
}

fn is_every_game_mode(modes: &[GameMode]) -> bool {
    modes == GameMode::ALL
}

fn is_false(flag: &bool) -> bool {
    !flag
}

fn every_game_mode() -> Vec<GameMode> {
    GameMode::ALL.to_vec()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
struct FoodPredicate {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    level: MinMaxBounds<i32>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    saturation: MinMaxBounds<f64>,
}

#[data_value]
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
enum AdvancementPredicate {
    Done(bool),
    Criteria(BTreeMap<String, bool>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
struct InputPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    forward: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backward: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    right: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jump: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sneak: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sprint: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Resolve)]
struct StatPredicate<M: Refs = Resolved> {
    stat: Stat<M>,
    value: MinMaxBounds<i32>,
}

#[derive(Clone, Debug, PartialEq, Resolve)]
enum Stat<M: Refs = Resolved> {
    Mined(M::Id<Block>),
    Crafted(M::Id<Item>),
    Used(M::Id<Item>),
    Broken(M::Id<Item>),
    PickedUp(M::Id<Item>),
    Dropped(M::Id<Item>),
    Killed(M::Id<EntityType>),
    KilledBy(M::Id<EntityType>),
    Custom(M::Id<CustomStat>),
}

impl Serialize for StatPredicate<Named> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (stat_type, stat): (StatType, &ResourceLocationBuf) = match &self.stat {
            Stat::Mined(stat) => (StatType::Mined, stat.location()),
            Stat::Crafted(stat) => (StatType::Crafted, stat.location()),
            Stat::Used(stat) => (StatType::Used, stat.location()),
            Stat::Broken(stat) => (StatType::Broken, stat.location()),
            Stat::PickedUp(stat) => (StatType::PickedUp, stat.location()),
            Stat::Dropped(stat) => (StatType::Dropped, stat.location()),
            Stat::Killed(stat) => (StatType::Killed, stat.location()),
            Stat::KilledBy(stat) => (StatType::KilledBy, stat.location()),
            Stat::Custom(stat) => (StatType::Custom, stat.location()),
        };
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("type", stat_type.as_static_str())?;
        map.serialize_entry("stat", stat)?;
        if !self.value.is_any() {
            map.serialize_entry("value", &self.value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for StatPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(rename = "type")]
            stat_type: StatType,
            stat: ResourceLocationBuf,
            #[serde(default)]
            value: MinMaxBounds<i32>,
        }

        let repr = Repr::deserialize(d)?;
        let entry = repr.stat;
        let stat = match repr.stat_type {
            StatType::Mined => Stat::Mined(ResourceKeyBuf::from_location(entry)),
            StatType::Crafted => Stat::Crafted(ResourceKeyBuf::from_location(entry)),
            StatType::Used => Stat::Used(ResourceKeyBuf::from_location(entry)),
            StatType::Broken => Stat::Broken(ResourceKeyBuf::from_location(entry)),
            StatType::PickedUp => Stat::PickedUp(ResourceKeyBuf::from_location(entry)),
            StatType::Dropped => Stat::Dropped(ResourceKeyBuf::from_location(entry)),
            StatType::Killed => Stat::Killed(ResourceKeyBuf::from_location(entry)),
            StatType::KilledBy => Stat::KilledBy(ResourceKeyBuf::from_location(entry)),
            StatType::Custom => Stat::Custom(ResourceKeyBuf::from_location(entry)),
        };
        Ok(StatPredicate {
            stat,
            value: repr.value,
        })
    }
}
