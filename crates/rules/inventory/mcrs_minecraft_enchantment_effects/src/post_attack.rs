use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_file::EffectSide;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource_id::Id;

use crate::conditional::for_each_passing;
use crate::effect_inputs::EffectInputs;
use crate::enchanted_hit::{EnchantedHit, HitWorld};
use crate::table::{BakedAction, EnchantmentEffects};

const TICKS_PER_SECOND: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostAttackHolder {
    Victim,
    Attacker,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PostAttackAction {
    Damage {
        amount: f32,
        damage_type: Id<DamageType>,
    },
    Wear {
        amount: i32,
    },
    Status {
        kind: MobEffect,
        duration: u32,
        amplifier: u8,
    },
}

#[derive(Clone, Copy)]
pub struct PostAttackStack<'a> {
    pub enchantments: &'a Enchantments<'a>,
    pub slot: EquipmentSlot,
    pub holder: PostAttackHolder,
}

pub fn post_attack<R: Random>(
    effects: &EnchantmentEffects,
    named: &NamedEntries,
    stack: PostAttackStack<'_>,
    hit: EnchantedHit,
    random: &mut R,
    scratch: &mut PredicateScratch,
    mut apply: impl FnMut(Id<Enchantment>, EffectSide, PostAttackAction),
) {
    let Some(mut context) = hit.context() else {
        return;
    };
    let inputs = EffectInputs {
        effects,
        named,
        world: &HitWorld(hit),
    };
    for_each_passing(
        &inputs,
        stack.enchantments,
        |enchantment| {
            if !enchantment.slots.contains(&stack.slot) {
                return &[];
            }
            match stack.holder {
                PostAttackHolder::Victim => &enchantment.post_attack_of_victim,
                PostAttackHolder::Attacker => &enchantment.post_attack_of_attacker,
            }
        },
        &mut context,
        random,
        scratch,
        |enchantment, level, targeted, random| {
            for action in &targeted.actions {
                if let Some(action) = resolve(action, level, random) {
                    apply(enchantment, targeted.affected, action);
                }
            }
        },
    );
}

fn resolve<R: Random>(
    action: &BakedAction,
    level: i32,
    random: &mut R,
) -> Option<PostAttackAction> {
    Some(match action {
        BakedAction::Damage {
            damage_type,
            min,
            max,
        } => PostAttackAction::Damage {
            amount: drawn(min.calculate(level), max.calculate(level), random),
            damage_type: *damage_type,
        },
        BakedAction::Wear { amount } => PostAttackAction::Wear {
            amount: amount.calculate(level) as i32,
        },
        BakedAction::Status {
            kinds,
            min_duration,
            max_duration,
            min_amplifier,
            max_amplifier,
        } => {
            let bound = u32::try_from(kinds.len()).ok().filter(|&bound| bound > 0)?;
            let kind = *kinds.get(usize::try_from(random.next_u32_bound(bound)).ok()?)?;
            let seconds = drawn(
                min_duration.calculate(level),
                max_duration.calculate(level),
                random,
            );
            let amplifier = drawn(
                min_amplifier.calculate(level),
                max_amplifier.calculate(level),
                random,
            );
            PostAttackAction::Status {
                kind,
                duration: nearest(seconds * TICKS_PER_SECOND) as u32,
                amplifier: nearest(amplifier) as u8,
            }
        }
    })
}

fn drawn<R: Random>(min: f32, max: f32, random: &mut R) -> f32 {
    random.next_f32() * (max - min) + min
}

fn nearest(value: f32) -> f32 {
    let below = value.floor();
    if value - below >= 0.5 {
        below + 1.0
    } else {
        below
    }
}
