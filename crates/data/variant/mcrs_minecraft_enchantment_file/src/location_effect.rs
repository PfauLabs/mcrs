use alloc::vec::Vec;

use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};

use crate::attribute_effect::AttributeEffect;
use crate::entity_effect::{
    ApplyExhaustion, ApplyImpulse, ApplyMobEffect, ChangeItemDamage, DamageEntity, Explode, Ignite,
    PlaySound, ReplaceBlock, ReplaceDisk, RunFunction, SetBlockProperties, SpawnParticles,
    SummonEntity,
};

#[registry_value]
#[data_value(registry = mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::EnchantmentLocationBasedEffectType)]
#[derive(Debug, Clone, PartialEq)]
pub enum LocationEffect<M: Refs = Resolved> {
    AllOf { effects: Vec<LocationEffect<M>> },
    Attribute(AttributeEffect<M>),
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
