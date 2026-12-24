use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::game_event_keys::GameEvent;
use mcrs_minecraft_block_predicate::predicate::BlockPredicate;
use mcrs_minecraft_block_predicate::provider::BlockStateProvider;
use mcrs_minecraft_codec::{
    CompactList, IntArray, NonNegativeInt, Validate, is_default, validated,
};
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_particle::ParticleOptions;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_sound::Sound;
use mcrs_minecraft_value_provider::{DispatchedFloatProvider, FloatProvider};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

#[registry_value]
#[data_value(registry = mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::EnchantmentEntityEffectType)]
#[derive(Debug, Clone, PartialEq)]
pub enum EntityEffect<M: Refs = Resolved> {
    AllOf { effects: Vec<EntityEffect<M>> },
    ApplyMobEffect(ApplyMobEffect<M>),
    ChangeItemDamage(ChangeItemDamage),
    DamageEntity(DamageEntity<M>),
    Explode(Explode<M>),
    Ignite(Ignite),
    ApplyImpulse(ApplyImpulse),
    ApplyExhaustion(ApplyExhaustion),
    PlaySound(PlaySound<M>),
    ReplaceBlock(ReplaceBlock<M>),
    ReplaceDisk(ReplaceDisk<M>),
    RunFunction(RunFunction),
    SetBlockProperties(SetBlockProperties<M>),
    SpawnParticles(SpawnParticles<M>),
    SummonEntity(SummonEntity<M>),
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplyMobEffect<M: Refs = Resolved> {
    pub to_apply: M::Set<MobEffect>,
    pub min_duration: LevelBasedValue,
    pub max_duration: LevelBasedValue,
    pub min_amplifier: LevelBasedValue,
    pub max_amplifier: LevelBasedValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeItemDamage {
    pub amount: LevelBasedValue,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DamageEntity<M: Refs = Resolved> {
    pub damage_type: M::Id<DamageType>,
    pub min_damage: LevelBasedValue,
    pub max_damage: LevelBasedValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockInteraction {
    None,
    Block,
    Mob,
    Tnt,
    Trigger,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Explode<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "is_default")]
    pub attribute_to_user: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_type: Option<M::Id<DamageType>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knockback_multiplier: Option<LevelBasedValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub immune_blocks: Option<M::Set<Block>>,
    #[serde(default, skip_serializing_if = "is_zero_vector")]
    pub offset: [f64; 3],
    pub radius: LevelBasedValue,
    #[serde(default, skip_serializing_if = "is_default")]
    pub create_fire: bool,
    pub block_interaction: BlockInteraction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_particle: Option<ParticleOptions<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub large_particle: Option<ParticleOptions<M>>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "bounded_weights"
    )]
    pub block_particles: Vec<ExplosionParticleEntry<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound<M>>,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExplosionParticleEntry<M: Refs = Resolved> {
    pub data: ExplosionParticle<M>,
    pub weight: NonNegativeInt,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExplosionParticle<M: Refs = Resolved> {
    pub particle: ParticleOptions<M>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scaling: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub speed: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ignite {
    pub duration: LevelBasedValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplyImpulse {
    pub direction: [f64; 3],
    pub coordinate_scale: [f64; 3],
    pub magnitude: LevelBasedValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApplyExhaustion {
    pub amount: LevelBasedValue,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaySound<M: Refs = Resolved> {
    #[serde(deserialize_with = "bounded_sounds")]
    pub sound: CompactList<Sound<M>>,
    #[serde(deserialize_with = "volume")]
    pub volume: FloatProvider,
    #[serde(deserialize_with = "pitch")]
    pub pitch: FloatProvider,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplaceBlock<M: Refs = Resolved> {
    #[serde(default = "no_offset", skip_serializing_if = "is_no_offset")]
    pub offset: IntArray<3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicate: Option<BlockPredicate<M>>,
    pub block_state: BlockStateProvider<M>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_game_event: Option<M::Id<GameEvent>>,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplaceDisk<M: Refs = Resolved> {
    pub block_state: BlockStateProvider<M>,
    pub radius: LevelBasedValue,
    pub height: LevelBasedValue,
    #[serde(default = "no_offset", skip_serializing_if = "is_no_offset")]
    pub offset: IntArray<3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicate: Option<BlockPredicate<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_game_event: Option<M::Id<GameEvent>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunFunction {
    pub function: ResourceLocationBuf,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetBlockProperties<M: Refs = Resolved> {
    pub properties: BTreeMap<String, String>,
    #[serde(default = "no_offset", skip_serializing_if = "is_no_offset")]
    pub offset: IntArray<3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_game_event: Option<M::Id<GameEvent>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticlePositionKind {
    EntityPosition,
    InBoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct ParticlePosition {
    #[serde(rename = "type")]
    pub kind: ParticlePositionKind,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
}

impl Validate for ParticlePosition {
    fn validate(&self) -> Result<(), String> {
        let scale = self.scale;
        if scale.is_nan() || scale <= 0.0 {
            return Err(format!("scale must be positive: {scale}"));
        }
        if self.kind == ParticlePositionKind::EntityPosition && !is_one(&scale) {
            return Err(format!("entity_position takes no scale: {scale}"));
        }
        Ok(())
    }
}

validated!(ParticlePosition);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParticleVelocity {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub movement_scale: f32,
    #[serde(default = "still", skip_serializing_if = "is_still")]
    pub base: FloatProvider,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpawnParticles<M: Refs = Resolved> {
    pub particle: ParticleOptions<M>,
    pub horizontal_position: ParticlePosition,
    pub vertical_position: ParticlePosition,
    pub horizontal_velocity: ParticleVelocity,
    pub vertical_velocity: ParticleVelocity,
    #[serde(default = "still", skip_serializing_if = "is_still")]
    pub speed: FloatProvider,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonEntity<M: Refs = Resolved> {
    pub entity: M::Set<EntityType>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub join_team: bool,
}

fn one() -> f32 {
    1.0
}

fn is_one(value: &f32) -> bool {
    value.to_bits() == 1.0f32.to_bits()
}

fn is_zero(value: &f32) -> bool {
    value.to_bits() == 0
}

fn is_zero_vector(value: &[f64; 3]) -> bool {
    value.iter().all(|axis| axis.to_bits() == 0)
}

fn no_offset() -> IntArray<3> {
    IntArray([0; 3])
}

fn is_no_offset(offset: &IntArray<3>) -> bool {
    *offset == no_offset()
}

fn still() -> FloatProvider {
    FloatProvider::Constant(0.0)
}

fn is_still(provider: &FloatProvider) -> bool {
    matches!(provider, FloatProvider::Constant(value) if is_zero(value))
}

fn bounded_weights<'de, D, T>(deserializer: D) -> Result<Vec<ExplosionParticleEntry<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Refs,
    Vec<ExplosionParticleEntry<T>>: Deserialize<'de>,
{
    let entries = Vec::<ExplosionParticleEntry<T>>::deserialize(deserializer)?;
    entries
        .iter()
        .try_fold(0i32, |sum, entry| sum.checked_add(entry.weight.0))
        .ok_or_else(|| D::Error::custom("the sum of the weights is too large"))?;
    Ok(entries)
}

fn bounded_sounds<'de, D, T>(deserializer: D) -> Result<CompactList<T>, D::Error>
where
    D: Deserializer<'de>,
    CompactList<T>: Deserialize<'de>,
{
    let sounds = CompactList::<T>::deserialize(deserializer)?;
    if sounds.0.len() > 255 {
        return Err(D::Error::custom("a sound list has at most 255 items"));
    }
    Ok(sounds)
}

fn volume<'de, D: Deserializer<'de>>(deserializer: D) -> Result<FloatProvider, D::Error> {
    within(deserializer, 1.0e-5, 10.0)
}

fn pitch<'de, D: Deserializer<'de>>(deserializer: D) -> Result<FloatProvider, D::Error> {
    within(deserializer, 1.0e-5, 2.0)
}

fn within<'de, D: Deserializer<'de>>(
    deserializer: D,
    low: f32,
    high: f32,
) -> Result<FloatProvider, D::Error> {
    use DispatchedFloatProvider as Typed;

    let provider = FloatProvider::deserialize(deserializer)?;
    let (min, max) = match provider {
        FloatProvider::Constant(value) | FloatProvider::Dispatched(Typed::Constant { value }) => {
            (value, value)
        }
        FloatProvider::Dispatched(Typed::Uniform {
            min_inclusive,
            max_exclusive,
        }) => (min_inclusive, max_exclusive),
        FloatProvider::Dispatched(
            Typed::ClampedNormal { min, max, .. } | Typed::Trapezoid { min, max, .. },
        ) => (min, max),
    };
    if !(low <= min && max <= high) {
        return Err(D::Error::custom(format!(
            "a float provider from {min} to {max} leaves the range {low} to {high}"
        )));
    }
    Ok(provider)
}
