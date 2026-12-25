use core::fmt;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_enchantment_file::{
    ConditionalEffect, EffectSide, EnchantmentFile, EntityEffect, TargetedEffect, ValueEffect,
};
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::EnchantmentEntityEffectType;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_loot_condition_bake::{
    ConditionBaker, ConditionRejection, LootRegistriesMissing,
};
use mcrs_minecraft_loot_condition_file::{ConditionFile, NoReference};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::hit_facts::{HitFacts, KnownEntities};
use crate::table::{
    BakedAction, BakedConditional, BakedEnchantment, BakedTargeted, EnchantmentEffects,
    IdleActions, UnsupportedEffect,
};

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

#[derive(Debug)]
pub struct EnchantmentBake {
    pub effects: EnchantmentEffects,
    pub issues: Result<Vec<EnchantmentIssue>, LootRegistriesMissing>,
    pub unsupported: Vec<UnsupportedEffect>,
    pub idle: Vec<IdleActions>,
}

pub fn bake_enchantment_effects(
    registries: &Registries,
    loot: Option<LootSources<'_>>,
) -> EnchantmentBake {
    let mut issues = Vec::new();
    let Some(registry) = registries.registry::<EnchantmentFile>() else {
        return EnchantmentBake {
            effects: EnchantmentEffects::default(),
            issues: Ok(issues),
            unsupported: Vec::new(),
            idle: Vec::new(),
        };
    };
    let names = loot.map(|loot| RegistryNames::new(registries, loot.items));
    let (mut baker, missing) = match loot
        .zip(names.as_ref())
        .map(|(loot, names)| ConditionBaker::new(loot.definitions, registries, names, loot.named))
    {
        Some(Ok(baker)) => (Some(baker), None),
        Some(Err(missing)) => (None, Some(missing)),
        None => (None, None),
    };
    let mut unsupported = Vec::new();
    let mut idle = Vec::new();
    let by_enchantment = registry
        .iter()
        .map(|(_, name, file)| {
            if let Some(baker) = baker.as_mut() {
                check_requirements(baker, name, file, &mut issues);
            }
            let mut kinds = Vec::new();
            let mut targeted = |holder| {
                bake_post_attack(
                    baker.as_mut(),
                    registries,
                    file.effects.post_attack.as_deref(),
                    holder,
                    loot.map(|loot| HitFacts {
                        named: loot.named,
                        entities: KnownEntities::VictimAndAttackers,
                    }),
                    &mut kinds,
                    |position| {
                        unsupported.push(UnsupportedEffect {
                            enchantment: name.clone(),
                            component: EnchantmentEffectComponentType::PostAttack,
                            position,
                        });
                    },
                )
            };
            let post_attack_of_victim = targeted(EffectSide::Victim);
            let post_attack_of_attacker = targeted(EffectSide::Attacker);
            if !kinds.is_empty() {
                idle.push(IdleActions {
                    enchantment: name.clone(),
                    kinds,
                });
            }
            BakedEnchantment {
                post_attack_of_victim,
                post_attack_of_attacker,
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
                    .filter_map(|conditional| bake_value(baker.as_mut(), conditional))
                    .collect(),
                damage: bake_hit_effects(
                    baker.as_mut(),
                    file.effects.damage.as_deref(),
                    loot.map(|loot| HitFacts {
                        named: loot.named,
                        entities: KnownEntities::VictimAndAttackers,
                    }),
                    |position| {
                        unsupported.push(UnsupportedEffect {
                            enchantment: name.clone(),
                            component: EnchantmentEffectComponentType::Damage,
                            position,
                        });
                    },
                ),
                damage_protection: bake_hit_effects(
                    baker.as_mut(),
                    file.effects.damage_protection.as_deref(),
                    loot.map(|loot| HitFacts {
                        named: loot.named,
                        entities: KnownEntities::Victim,
                    }),
                    |position| {
                        unsupported.push(UnsupportedEffect {
                            enchantment: name.clone(),
                            component: EnchantmentEffectComponentType::DamageProtection,
                            position,
                        });
                    },
                ),
                attributes: file.effects.attributes.clone().unwrap_or_default(),
            }
        })
        .collect();
    EnchantmentBake {
        effects: EnchantmentEffects { by_enchantment },
        issues: missing.map_or(Ok(issues), Err),
        unsupported,
        idle,
    }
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
        for condition in requirements_of(file, component) {
            if let Err(problem) = baker.validate(condition, key_set) {
                issues.push(EnchantmentIssue {
                    enchantment: enchantment.clone(),
                    component,
                    problem,
                });
            }
        }
    }
}

fn bake_conditional<E>(
    baker: Option<&mut ConditionBaker<'_>>,
    requirements: Option<&ConditionFile<NoReference>>,
    effect: E,
) -> Option<BakedConditional<E>> {
    let requirements = match requirements {
        None => None,
        Some(file) => Some(baker?.condition(file).value),
    };
    Some(BakedConditional {
        requirements,
        effect,
    })
}

fn bake_value(
    baker: Option<&mut ConditionBaker<'_>>,
    conditional: &ConditionalEffect<ValueEffect>,
) -> Option<BakedConditional> {
    bake_conditional(
        baker,
        conditional.requirements.as_ref(),
        conditional.effect.clone(),
    )
}

fn offered<E>(
    baked: BakedConditional<E>,
    facts: Option<HitFacts<'_>>,
    position: usize,
    unsupported: &mut impl FnMut(usize),
) -> Option<BakedConditional<E>> {
    let offered = baked
        .requirements
        .as_ref()
        .is_none_or(|requirements| facts.is_some_and(|facts| facts.offers(requirements)));
    if !offered {
        unsupported(position);
    }
    offered.then_some(baked)
}

fn bake_hit_effects(
    mut baker: Option<&mut ConditionBaker<'_>>,
    conditionals: Option<&[ConditionalEffect<ValueEffect>]>,
    facts: Option<HitFacts<'_>>,
    mut unsupported: impl FnMut(usize),
) -> Vec<BakedConditional> {
    conditionals
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(position, conditional)| {
            let baked = bake_value(baker.as_deref_mut(), conditional)?;
            offered(baked, facts, position, &mut unsupported)
        })
        .collect()
}

fn bake_post_attack(
    mut baker: Option<&mut ConditionBaker<'_>>,
    registries: &Registries,
    targeted: Option<&[TargetedEffect]>,
    holder: EffectSide,
    facts: Option<HitFacts<'_>>,
    idle: &mut Vec<EnchantmentEntityEffectType>,
    mut unsupported: impl FnMut(usize),
) -> Vec<BakedConditional<BakedTargeted>> {
    targeted
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, targeted)| targeted.enchanted == holder)
        .filter_map(|(position, targeted)| {
            let baked = bake_conditional(
                baker.as_deref_mut(),
                targeted.requirements.as_ref(),
                targeted.affected,
            )?;
            let baked = offered(baked, facts, position, &mut unsupported)?;
            let mut actions = Vec::new();
            bake_actions(&targeted.effect, registries, &mut actions, idle);
            (!actions.is_empty()).then(|| BakedConditional {
                requirements: baked.requirements,
                effect: BakedTargeted {
                    affected: baked.effect,
                    actions,
                },
            })
        })
        .collect()
}

fn bake_actions(
    effect: &EntityEffect,
    registries: &Registries,
    actions: &mut Vec<BakedAction>,
    idle: &mut Vec<EnchantmentEntityEffectType>,
) {
    match effect {
        EntityEffect::AllOf { effects } => {
            for effect in effects {
                bake_actions(effect, registries, actions, idle);
            }
        }
        EntityEffect::DamageEntity(damage) => actions.push(BakedAction::Damage {
            damage_type: damage.damage_type,
            min: damage.min_damage.clone(),
            max: damage.max_damage.clone(),
        }),
        EntityEffect::ChangeItemDamage(change) => actions.push(BakedAction::Wear {
            amount: change.amount.clone(),
        }),
        EntityEffect::ApplyMobEffect(apply) => actions.push(BakedAction::Status {
            kinds: apply
                .to_apply
                .members(registries.tags::<MobEffect>())
                .into_iter()
                .flatten()
                .filter_map(MobEffect::from_id)
                .collect(),
            min_duration: apply.min_duration.clone(),
            max_duration: apply.max_duration.clone(),
            min_amplifier: apply.min_amplifier.clone(),
            max_amplifier: apply.max_amplifier.clone(),
        }),
        other => {
            let kind = other.kind();
            if !idle.contains(&kind) {
                idle.push(kind);
            }
        }
    }
}

fn requirements_of(
    file: &EnchantmentFile,
    component: EnchantmentEffectComponentType,
) -> Vec<&ConditionFile<NoReference>> {
    use EnchantmentEffectComponentType as Component;
    let effects = &file.effects;
    match component {
        Component::DamageProtection => conditional(&effects.damage_protection),
        Component::DamageImmunity => conditional(&effects.damage_immunity),
        Component::Damage => conditional(&effects.damage),
        Component::SmashDamagePerFallenBlock => conditional(&effects.smash_damage_per_fallen_block),
        Component::Knockback => conditional(&effects.knockback),
        Component::ArmorEffectiveness => conditional(&effects.armor_effectiveness),
        Component::PostAttack => effects
            .post_attack
            .iter()
            .flatten()
            .filter_map(|targeted| targeted.requirements.as_ref())
            .collect(),
        Component::PostPiercingAttack => conditional(&effects.post_piercing_attack),
        Component::HitBlock => conditional(&effects.hit_block),
        Component::ItemDamage => conditional(&effects.item_damage),
        Component::EquipmentDrops => effects
            .equipment_drops
            .iter()
            .flatten()
            .filter_map(|drop| drop.requirements.as_ref())
            .collect(),
        Component::LocationChanged => conditional(&effects.location_changed),
        Component::Tick => conditional(&effects.tick),
        Component::AmmoUse => conditional(&effects.ammo_use),
        Component::ProjectilePiercing => conditional(&effects.projectile_piercing),
        Component::ProjectileSpawned => conditional(&effects.projectile_spawned),
        Component::ProjectileSpread => conditional(&effects.projectile_spread),
        Component::ProjectileCount => conditional(&effects.projectile_count),
        Component::TridentReturnAcceleration => conditional(&effects.trident_return_acceleration),
        Component::FishingTimeReduction => conditional(&effects.fishing_time_reduction),
        Component::FishingLuckBonus => conditional(&effects.fishing_luck_bonus),
        Component::BlockExperience => conditional(&effects.block_experience),
        Component::MobExperience => conditional(&effects.mob_experience),
        Component::RepairWithXp => conditional(&effects.repair_with_xp),
        Component::Attributes
        | Component::CrossbowChargeTime
        | Component::CrossbowChargingSounds
        | Component::TridentSound
        | Component::PreventEquipmentDrop
        | Component::PreventArmorChange
        | Component::TridentSpinAttackStrength => Vec::new(),
    }
}

fn conditional<E>(effects: &Option<Vec<ConditionalEffect<E>>>) -> Vec<&ConditionFile<NoReference>> {
    effects
        .iter()
        .flatten()
        .filter_map(|conditional| conditional.requirements.as_ref())
        .collect()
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
