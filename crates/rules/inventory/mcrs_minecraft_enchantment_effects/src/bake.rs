use core::fmt;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_enchantment_file::{ConditionalEffect, EnchantmentFile, ValueEffect};
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_loot_condition_bake::{ConditionBaker, ConditionRejection};
use mcrs_minecraft_loot_condition_file::{ConditionFile, NoReference};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::table::{BakedEnchantment, BakedValueEffect, EnchantmentEffects};

#[derive(Clone, Copy, Debug)]
pub struct LootSources<'a> {
    pub definitions: &'a BlockDefinitions,
    pub items: &'a ItemTable,
    pub named: &'a NamedEntries,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnchantmentIssue {
    pub enchantment: ResourceLocationBuf,
    pub component: EnchantmentEffectComponentType,
    pub problem: ConditionRejection,
}

impl fmt::Display for EnchantmentIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "enchantment {}, {:?}: {}",
            self.enchantment, self.component, self.problem
        )
    }
}

impl core::error::Error for EnchantmentIssue {}

#[must_use]
pub fn bake_enchantment_effects(
    registries: &Registries,
    loot: Option<LootSources<'_>>,
) -> (EnchantmentEffects, Vec<EnchantmentIssue>) {
    let mut issues = Vec::new();
    let Some(registry) = registries.registry::<EnchantmentFile>() else {
        return (EnchantmentEffects::default(), issues);
    };
    let names = loot.map(|loot| RegistryNames::new(registries, loot.items));
    let mut baker = loot.zip(names.as_ref()).and_then(|(loot, names)| {
        ConditionBaker::new(loot.definitions, registries, names, loot.named).ok()
    });
    let by_enchantment = registry
        .iter()
        .map(|(_, name, file)| {
            if let Some(baker) = baker.as_mut() {
                check_requirements(baker, name, file, &mut issues);
            }
            BakedEnchantment {
                slots: SlotGroup::matched_slots(&file.slots).collect(),
                components: EnchantmentEffectComponentType::ALL
                    .iter()
                    .copied()
                    .filter(|&component| file.effects.contains(component))
                    .collect(),
                item_damage: file
                    .effects
                    .item_damage
                    .iter()
                    .flatten()
                    .filter_map(|conditional| bake_value_effect(baker.as_mut(), conditional))
                    .collect(),
                attributes: file.effects.attributes.clone().unwrap_or_default(),
            }
        })
        .collect();
    (EnchantmentEffects { by_enchantment }, issues)
}

fn check_requirements(
    baker: &mut ConditionBaker<'_>,
    enchantment: &ResourceLocationBuf,
    file: &EnchantmentFile,
    issues: &mut Vec<EnchantmentIssue>,
) {
    for &component in EnchantmentEffectComponentType::ALL {
        let Some(key_set) = key_set_of(component) else {
            continue;
        };
        for condition in requirements_of(file, component).filter_map(inline_condition) {
            if let Err(problem) = baker.validate(&condition, key_set) {
                issues.push(EnchantmentIssue {
                    enchantment: enchantment.clone(),
                    component,
                    problem,
                });
            }
        }
    }
}

fn bake_value_effect(
    baker: Option<&mut ConditionBaker<'_>>,
    conditional: &ConditionalEffect<ValueEffect>,
) -> Option<BakedValueEffect> {
    let requirements = match &conditional.requirements {
        None => None,
        Some(file) => Some(baker?.condition(&inline_condition(file)?).value),
    };
    Some(BakedValueEffect {
        requirements,
        effect: conditional.effect.clone(),
    })
}

fn requirements_of(
    _file: &EnchantmentFile,
    _component: EnchantmentEffectComponentType,
) -> impl Iterator<Item = &ConditionFile<NoReference>> {
    core::iter::empty()
}

fn inline_condition(_file: &ConditionFile<NoReference>) -> Option<ConditionFile> {
    None
}

fn key_set_of(component: EnchantmentEffectComponentType) -> Option<ContextKeySet> {
    use EnchantmentEffectComponentType as Component;
    match component {
        Component::DamageProtection
        | Component::DamageImmunity
        | Component::Damage
        | Component::SmashDamagePerFallenBlock
        | Component::Knockback
        | Component::ArmorEffectiveness
        | Component::PostAttack
        | Component::EquipmentDrops => Some(ContextKeySet::EnchantedDamage),
        Component::ItemDamage
        | Component::AmmoUse
        | Component::ProjectilePiercing
        | Component::BlockExperience
        | Component::RepairWithXp => Some(ContextKeySet::EnchantedItem),
        Component::PostPiercingAttack
        | Component::Tick
        | Component::ProjectileSpawned
        | Component::ProjectileSpread
        | Component::ProjectileCount
        | Component::TridentReturnAcceleration
        | Component::FishingTimeReduction
        | Component::FishingLuckBonus
        | Component::MobExperience => Some(ContextKeySet::EnchantedEntity),
        Component::LocationChanged => Some(ContextKeySet::EnchantedLocation),
        Component::HitBlock => Some(ContextKeySet::HitBlock),
        Component::Attributes
        | Component::CrossbowChargeTime
        | Component::CrossbowChargingSounds
        | Component::TridentSound
        | Component::PreventEquipmentDrop
        | Component::PreventArmorChange
        | Component::TridentSpinAttackStrength => None,
    }
}
