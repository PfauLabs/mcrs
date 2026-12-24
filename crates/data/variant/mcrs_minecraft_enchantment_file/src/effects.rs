use alloc::format;
use alloc::vec::Vec;
use core::fmt;

use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_loot_condition_file::{ConditionFile, ConditionShape};
use mcrs_minecraft_registries::{
    Named, Namer, Refs, Resolve, ResolveError, Resolved, Resolver, registry_value,
};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_sound::Sound;
use serde::de::{Error as _, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::attribute_effect::AttributeEffect;
use crate::entity_effect::EntityEffect;
use crate::location_effect::LocationEffect;
use crate::sounds::CrossbowChargingSounds;
use crate::value_effect::ValueEffect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EmptyValue {}

impl<'de> Deserialize<'de> for EmptyValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        mcrs_minecraft_codec::ObjectOnly::<IgnoredAny>::deserialize(deserializer)?;
        Ok(EmptyValue {})
    }
}

mcrs_minecraft_registries::resolve_as_is!(EmptyValue);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionalEffect<E> {
    pub effect: E,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "inline_condition"
    )]
    pub requirements: Option<ConditionFile>,
}

impl<E: Resolve> Resolve for ConditionalEffect<E> {
    type Named = ConditionalEffect<E::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        Ok(ConditionalEffect {
            effect: E::resolve(named.effect, ctx).map_err(|e| e.at("effect"))?,
            requirements: named.requirements,
        })
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        Ok(ConditionalEffect {
            effect: self.effect.name(names).map_err(|e| e.at("effect"))?,
            requirements: self.requirements.clone(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectSide {
    Attacker,
    DamagingEntity,
    Victim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DropSide {
    Attacker,
    Victim,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetedEffect<M: Refs = Resolved> {
    pub enchanted: EffectSide,
    pub affected: EffectSide,
    pub effect: EntityEffect<M>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "inline_condition"
    )]
    pub requirements: Option<ConditionFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquipmentDrop {
    pub enchanted: DropSide,
    pub effect: ValueEffect,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "inline_condition"
    )]
    pub requirements: Option<ConditionFile>,
}

mcrs_minecraft_registries::resolve_as_is!(EquipmentDrop);

fn inline_condition<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ConditionFile>, D::Error> {
    let condition = Option::<ConditionFile>::deserialize(deserializer)?;
    if let Some(ConditionFile(shape)) = &condition
        && let ConditionShape::Key(key) = &**shape
    {
        return Err(D::Error::custom(format_args!(
            "requirements must be an inline condition, not the key {key}"
        )));
    }
    Ok(condition)
}

type ValueEffects = Option<Vec<ConditionalEffect<ValueEffect>>>;
type EntityEffects<M> = Option<Vec<ConditionalEffect<EntityEffect<M>>>>;

#[registry_value]
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct EnchantmentEffects<M: Refs = Resolved> {
    #[serde(
        rename = "minecraft:damage_protection",
        skip_serializing_if = "Option::is_none"
    )]
    pub damage_protection: ValueEffects,
    #[serde(
        rename = "minecraft:damage_immunity",
        skip_serializing_if = "Option::is_none"
    )]
    pub damage_immunity: Option<Vec<ConditionalEffect<EmptyValue>>>,
    #[serde(rename = "minecraft:damage", skip_serializing_if = "Option::is_none")]
    pub damage: ValueEffects,
    #[serde(
        rename = "minecraft:smash_damage_per_fallen_block",
        skip_serializing_if = "Option::is_none"
    )]
    pub smash_damage_per_fallen_block: ValueEffects,
    #[serde(
        rename = "minecraft:knockback",
        skip_serializing_if = "Option::is_none"
    )]
    pub knockback: ValueEffects,
    #[serde(
        rename = "minecraft:armor_effectiveness",
        skip_serializing_if = "Option::is_none"
    )]
    pub armor_effectiveness: ValueEffects,
    #[serde(
        rename = "minecraft:post_attack",
        skip_serializing_if = "Option::is_none"
    )]
    pub post_attack: Option<Vec<TargetedEffect<M>>>,
    #[serde(
        rename = "minecraft:post_piercing_attack",
        skip_serializing_if = "Option::is_none"
    )]
    pub post_piercing_attack: EntityEffects<M>,
    #[serde(
        rename = "minecraft:hit_block",
        skip_serializing_if = "Option::is_none"
    )]
    pub hit_block: EntityEffects<M>,
    #[serde(
        rename = "minecraft:item_damage",
        skip_serializing_if = "Option::is_none"
    )]
    pub item_damage: ValueEffects,
    #[serde(
        rename = "minecraft:equipment_drops",
        skip_serializing_if = "Option::is_none"
    )]
    pub equipment_drops: Option<Vec<EquipmentDrop>>,
    #[serde(
        rename = "minecraft:location_changed",
        skip_serializing_if = "Option::is_none"
    )]
    pub location_changed: Option<Vec<ConditionalEffect<LocationEffect<M>>>>,
    #[serde(rename = "minecraft:tick", skip_serializing_if = "Option::is_none")]
    pub tick: EntityEffects<M>,
    #[serde(rename = "minecraft:ammo_use", skip_serializing_if = "Option::is_none")]
    pub ammo_use: ValueEffects,
    #[serde(
        rename = "minecraft:projectile_piercing",
        skip_serializing_if = "Option::is_none"
    )]
    pub projectile_piercing: ValueEffects,
    #[serde(
        rename = "minecraft:projectile_spawned",
        skip_serializing_if = "Option::is_none"
    )]
    pub projectile_spawned: EntityEffects<M>,
    #[serde(
        rename = "minecraft:projectile_spread",
        skip_serializing_if = "Option::is_none"
    )]
    pub projectile_spread: ValueEffects,
    #[serde(
        rename = "minecraft:projectile_count",
        skip_serializing_if = "Option::is_none"
    )]
    pub projectile_count: ValueEffects,
    #[serde(
        rename = "minecraft:trident_return_acceleration",
        skip_serializing_if = "Option::is_none"
    )]
    pub trident_return_acceleration: ValueEffects,
    #[serde(
        rename = "minecraft:fishing_time_reduction",
        skip_serializing_if = "Option::is_none"
    )]
    pub fishing_time_reduction: ValueEffects,
    #[serde(
        rename = "minecraft:fishing_luck_bonus",
        skip_serializing_if = "Option::is_none"
    )]
    pub fishing_luck_bonus: ValueEffects,
    #[serde(
        rename = "minecraft:block_experience",
        skip_serializing_if = "Option::is_none"
    )]
    pub block_experience: ValueEffects,
    #[serde(
        rename = "minecraft:mob_experience",
        skip_serializing_if = "Option::is_none"
    )]
    pub mob_experience: ValueEffects,
    #[serde(
        rename = "minecraft:repair_with_xp",
        skip_serializing_if = "Option::is_none"
    )]
    pub repair_with_xp: ValueEffects,
    #[serde(
        rename = "minecraft:attributes",
        skip_serializing_if = "Option::is_none"
    )]
    pub attributes: Option<Vec<AttributeEffect<M>>>,
    #[serde(
        rename = "minecraft:crossbow_charge_time",
        skip_serializing_if = "Option::is_none"
    )]
    pub crossbow_charge_time: Option<ValueEffect>,
    #[serde(
        rename = "minecraft:crossbow_charging_sounds",
        skip_serializing_if = "Option::is_none"
    )]
    pub crossbow_charging_sounds: Option<Vec<CrossbowChargingSounds<M>>>,
    #[serde(
        rename = "minecraft:trident_sound",
        skip_serializing_if = "Option::is_none"
    )]
    pub trident_sound: Option<Vec<Sound<M>>>,
    #[serde(
        rename = "minecraft:prevent_equipment_drop",
        skip_serializing_if = "Option::is_none"
    )]
    pub prevent_equipment_drop: Option<EmptyValue>,
    #[serde(
        rename = "minecraft:prevent_armor_change",
        skip_serializing_if = "Option::is_none"
    )]
    pub prevent_armor_change: Option<EmptyValue>,
    #[serde(
        rename = "minecraft:trident_spin_attack_strength",
        skip_serializing_if = "Option::is_none"
    )]
    pub trident_spin_attack_strength: Option<ValueEffect>,
}

impl<M: Refs> EnchantmentEffects<M> {
    #[must_use]
    pub fn contains(&self, component: EnchantmentEffectComponentType) -> bool {
        use EnchantmentEffectComponentType as Component;
        match component {
            Component::DamageProtection => self.damage_protection.is_some(),
            Component::DamageImmunity => self.damage_immunity.is_some(),
            Component::Damage => self.damage.is_some(),
            Component::SmashDamagePerFallenBlock => self.smash_damage_per_fallen_block.is_some(),
            Component::Knockback => self.knockback.is_some(),
            Component::ArmorEffectiveness => self.armor_effectiveness.is_some(),
            Component::PostAttack => self.post_attack.is_some(),
            Component::PostPiercingAttack => self.post_piercing_attack.is_some(),
            Component::HitBlock => self.hit_block.is_some(),
            Component::ItemDamage => self.item_damage.is_some(),
            Component::EquipmentDrops => self.equipment_drops.is_some(),
            Component::LocationChanged => self.location_changed.is_some(),
            Component::Tick => self.tick.is_some(),
            Component::AmmoUse => self.ammo_use.is_some(),
            Component::ProjectilePiercing => self.projectile_piercing.is_some(),
            Component::ProjectileSpawned => self.projectile_spawned.is_some(),
            Component::ProjectileSpread => self.projectile_spread.is_some(),
            Component::ProjectileCount => self.projectile_count.is_some(),
            Component::TridentReturnAcceleration => self.trident_return_acceleration.is_some(),
            Component::FishingTimeReduction => self.fishing_time_reduction.is_some(),
            Component::FishingLuckBonus => self.fishing_luck_bonus.is_some(),
            Component::BlockExperience => self.block_experience.is_some(),
            Component::MobExperience => self.mob_experience.is_some(),
            Component::RepairWithXp => self.repair_with_xp.is_some(),
            Component::Attributes => self.attributes.is_some(),
            Component::CrossbowChargeTime => self.crossbow_charge_time.is_some(),
            Component::CrossbowChargingSounds => self.crossbow_charging_sounds.is_some(),
            Component::TridentSound => self.trident_sound.is_some(),
            Component::PreventEquipmentDrop => self.prevent_equipment_drop.is_some(),
            Component::PreventArmorChange => self.prevent_armor_change.is_some(),
            Component::TridentSpinAttackStrength => self.trident_spin_attack_strength.is_some(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        !EnchantmentEffectComponentType::ALL
            .iter()
            .any(|&component| self.contains(component))
    }
}

impl<'de> Deserialize<'de> for EnchantmentEffects<Named> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_option(EffectsVisitor)
    }
}

struct EffectsVisitor;

impl<'de> Visitor<'de> for EffectsVisitor {
    type Value = EnchantmentEffects<Named>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a map of enchantment effect components")
    }

    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Ok(EnchantmentEffects::default())
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Ok(EnchantmentEffects::default())
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(self)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        use EnchantmentEffectComponentType as Component;

        let mut effects = EnchantmentEffects::<Named>::default();
        while let Some(key) = map.next_key::<ResourceLocationBuf>()? {
            let component =
                EnchantmentEffectComponentType::get(key.as_location()).ok_or_else(|| {
                    A::Error::custom(format!("unknown enchantment effect component: {key}"))
                })?;
            match component {
                Component::DamageProtection => {
                    effects.damage_protection = Some(map.next_value()?);
                }
                Component::DamageImmunity => effects.damage_immunity = Some(map.next_value()?),
                Component::Damage => effects.damage = Some(map.next_value()?),
                Component::SmashDamagePerFallenBlock => {
                    effects.smash_damage_per_fallen_block = Some(map.next_value()?);
                }
                Component::Knockback => effects.knockback = Some(map.next_value()?),
                Component::ArmorEffectiveness => {
                    effects.armor_effectiveness = Some(map.next_value()?);
                }
                Component::PostAttack => effects.post_attack = Some(map.next_value()?),
                Component::PostPiercingAttack => {
                    effects.post_piercing_attack = Some(map.next_value()?);
                }
                Component::HitBlock => effects.hit_block = Some(map.next_value()?),
                Component::ItemDamage => effects.item_damage = Some(map.next_value()?),
                Component::EquipmentDrops => effects.equipment_drops = Some(map.next_value()?),
                Component::LocationChanged => effects.location_changed = Some(map.next_value()?),
                Component::Tick => effects.tick = Some(map.next_value()?),
                Component::AmmoUse => effects.ammo_use = Some(map.next_value()?),
                Component::ProjectilePiercing => {
                    effects.projectile_piercing = Some(map.next_value()?);
                }
                Component::ProjectileSpawned => {
                    effects.projectile_spawned = Some(map.next_value()?);
                }
                Component::ProjectileSpread => {
                    effects.projectile_spread = Some(map.next_value()?);
                }
                Component::ProjectileCount => effects.projectile_count = Some(map.next_value()?),
                Component::TridentReturnAcceleration => {
                    effects.trident_return_acceleration = Some(map.next_value()?);
                }
                Component::FishingTimeReduction => {
                    effects.fishing_time_reduction = Some(map.next_value()?);
                }
                Component::FishingLuckBonus => {
                    effects.fishing_luck_bonus = Some(map.next_value()?);
                }
                Component::BlockExperience => effects.block_experience = Some(map.next_value()?),
                Component::MobExperience => effects.mob_experience = Some(map.next_value()?),
                Component::RepairWithXp => effects.repair_with_xp = Some(map.next_value()?),
                Component::Attributes => effects.attributes = Some(map.next_value()?),
                Component::CrossbowChargeTime => {
                    effects.crossbow_charge_time = Some(map.next_value()?);
                }
                Component::CrossbowChargingSounds => {
                    effects.crossbow_charging_sounds = Some(map.next_value()?);
                }
                Component::TridentSound => effects.trident_sound = Some(map.next_value()?),
                Component::PreventEquipmentDrop => {
                    effects.prevent_equipment_drop = Some(map.next_value()?);
                }
                Component::PreventArmorChange => {
                    effects.prevent_armor_change = Some(map.next_value()?);
                }
                Component::TridentSpinAttackStrength => {
                    effects.trident_spin_attack_strength = Some(map.next_value()?);
                }
            }
        }
        Ok(effects)
    }
}
