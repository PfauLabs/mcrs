use core::num::NonZeroU8;

use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item::component::equippable::EquipmentSlot;
use mcrs_minecraft_item_predicate::BakedItemPredicate;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_loot_condition::{
    Condition, ConditionEvaluation, ContextParam, ContextParams, FloatProvider, IntProvider,
    LootInputs, LootWorld, Tool, between, binomial, bounded, equipment_level,
};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource_id::Id;

use crate::item_rules::ItemRules;
use crate::set_attribute::SetAttribute;
use crate::work_stack::WorkStack;

#[derive(Debug, Clone, PartialEq)]
pub struct Modifier {
    pub condition: Option<Condition>,
    pub op: ModifierOp,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModifierOp {
    Unresolved,
    Pending,
    SetCount {
        count: IntProvider,
        add: bool,
    },
    ExplosionDecay,
    Limit {
        min: Option<IntProvider>,
        max: Option<IntProvider>,
    },
    OreDrops(Option<Id<Enchantment>>),
    UniformBonus {
        enchantment: Option<Id<Enchantment>>,
        multiplier: i32,
    },
    BinomialBonus {
        enchantment: Option<Id<Enchantment>>,
        extra: i32,
        probability: f32,
    },
    Named(u32),
    EnchantedCountIncrease(CountIncrease),
    Filtered {
        filter: Box<BakedItemPredicate>,
        on_pass: Box<[Modifier]>,
        on_fail: Box<[Modifier]>,
    },
    Discard,
    SetItem(Kind),
    SetDamage {
        damage: FloatProvider,
        add: bool,
    },
    EnchantRandomly {
        options: Option<Box<[Id<Enchantment>]>>,
        only_compatible: bool,
    },
    SetEnchantments {
        levels: Box<[SetLevel]>,
        add: bool,
    },
    Sequence(Box<[Modifier]>),
    SetAttributes {
        elements: Box<[SetAttribute]>,
        replace: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CountIncrease {
    pub enchantment: Option<Id<Enchantment>>,
    pub slots: Box<[EquipmentSlot]>,
    pub count: FloatProvider,
    pub limit: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetLevel {
    pub enchantment: Id<Enchantment>,
    pub level: IntProvider,
}

impl ModifierOp {
    pub fn reads(&self) -> ContextParams {
        fn providers<'a>(providers: impl Iterator<Item = &'a IntProvider>) -> ContextParams {
            providers.fold(ContextParams::EMPTY, |reads, provider| {
                reads.union(provider.reads())
            })
        }
        match self {
            ModifierOp::Unresolved
            | ModifierOp::Pending
            | ModifierOp::Sequence(_)
            | ModifierOp::Named(_)
            | ModifierOp::Filtered { .. }
            | ModifierOp::Discard
            | ModifierOp::SetItem(_) => ContextParams::EMPTY,
            ModifierOp::SetCount { count, .. } => count.reads(),
            ModifierOp::SetDamage { damage, .. } => damage.reads(),
            ModifierOp::ExplosionDecay => ContextParams::of(&[ContextParam::ExplosionRadius]),
            ModifierOp::Limit { min, max } => providers([min, max].into_iter().flatten()),
            ModifierOp::OreDrops(_)
            | ModifierOp::UniformBonus { .. }
            | ModifierOp::BinomialBonus { .. } => ContextParams::of(&[ContextParam::Tool]),
            ModifierOp::EnchantedCountIncrease(increase) => {
                ContextParams::of(&[ContextParam::AttackingEntity]).union(increase.count.reads())
            }
            ModifierOp::EnchantRandomly { .. } => ContextParams::EMPTY,
            ModifierOp::SetAttributes { elements, .. } => elements
                .iter()
                .fold(ContextParams::EMPTY, |reads, element| {
                    reads.union(element.amount.reads())
                }),
            ModifierOp::SetEnchantments { levels, .. } => {
                providers(levels.iter().map(|level| &level.level))
            }
        }
    }
}

impl CountIncrease {
    pub(crate) fn apply<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        stack: &mut WorkStack,
        inputs: LootInputs<'_, '_, E, W>,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) {
        let level = inputs
            .context
            .attacking_entity
            .zip(self.enchantment)
            .map_or(0, |(attacker, enchantment)| {
                equipment_level(inputs.world, attacker, enchantment, &self.slots)
            });
        if level > 0 {
            let per_level =
                ConditionEvaluation::new(inputs, random, scratch).read_float(&self.count);
            stack.count = count_increase(stack.count(), level, per_level, self.limit);
        }
    }
}

fn count_increase(count: i32, level: u32, per_level: f32, limit: i32) -> i32 {
    let product = level as f32 * per_level;
    let increased = count.saturating_add((product + 0.5).floor() as i32);
    if limit > 0 && increased > limit {
        limit
    } else {
        increased
    }
}

pub(crate) fn apply_bonus<R: Random>(
    op: &ModifierOp,
    tool: Tool<'_>,
    count: i32,
    random: &mut R,
) -> i32 {
    let level = |enchantment: Option<Id<Enchantment>>| {
        let level = enchantment.map_or(0, |enchantment| tool.level(enchantment));
        i32::try_from(level).unwrap_or(i32::MAX)
    };
    match op {
        ModifierOp::OreDrops(enchantment) => {
            let level = level(*enchantment);
            if level <= 0 {
                return count;
            }
            bounded(random, i64::from(level) + 2).map_or(count, |bonus| {
                count.saturating_mul(bonus.saturating_sub(1).max(0) + 1)
            })
        }
        ModifierOp::UniformBonus {
            enchantment,
            multiplier,
        } => {
            let bound = i64::from(*multiplier) * i64::from(level(*enchantment)) + 1;
            bounded(random, bound).map_or(count, |bonus| count.saturating_add(bonus))
        }
        ModifierOp::BinomialBonus {
            enchantment,
            extra,
            probability,
        } => {
            let trials = level(*enchantment).saturating_add(*extra);
            count.saturating_add(binomial(random, trials, *probability))
        }
        _ => count,
    }
}

pub(crate) fn set_damage<E: Copy, W: LootWorld<E>, R: Random>(
    stack: &mut WorkStack,
    damage: &FloatProvider,
    add: bool,
    inputs: LootInputs<'_, '_, E, W>,
    items: &ItemTable,
    random: &mut R,
    scratch: &mut PredicateScratch,
) {
    let Some(read) = stack.read() else {
        return;
    };
    let view = StackWithTable::new(read, items);
    let unbreakable: Option<Unbreakable> = mcrs_minecraft_item_shape::Holds::get(&view);
    if unbreakable.is_some() {
        return;
    }
    let max: Option<MaxDamage> = mcrs_minecraft_item_shape::Holds::get(&view);
    let held: Option<Damage> = mcrs_minecraft_item_shape::Holds::get(&view);
    let (Some(MaxDamage(max @ 0..)), Some(Damage(current))) = (max, held) else {
        return;
    };
    let value = ConditionEvaluation::new(inputs, random, scratch).read_float(damage);
    let (max_f32, current_f32) = (max as f32, current.clamp(0, max) as f32);
    let base = if add {
        1.0 - current_f32 / max_f32
    } else {
        0.0
    };
    let part = 1.0 - (value + base).clamp(0.0, 1.0);
    let written = (part * max_f32).floor() as i32;
    stack.set_typed(Damage(written.clamp(0, max)), items);
}

fn raised_enchantments(stack: &WorkStack, rules: &ItemRules) -> Option<Vec<EnchantmentLevel>> {
    let read = stack.read()?;
    if Some(read.kind()) == rules.enchanted_book {
        return None;
    }
    let view = StackWithTable::new(read, &rules.items);
    let held: Option<Enchantments<'_>> = Holds::get(&view);
    held.map(|held| held.iter().collect())
}

fn with_level(levels: &mut Vec<EnchantmentLevel>, enchantment: Id<Enchantment>, level: u8) {
    levels.retain(|entry| entry.enchantment != enchantment);
    if let Some(level) = NonZeroU8::new(level) {
        levels.push(EnchantmentLevel { enchantment, level });
    }
}

fn level_of(levels: &[EnchantmentLevel], enchantment: Id<Enchantment>) -> u8 {
    levels
        .iter()
        .find(|entry| entry.enchantment == enchantment)
        .map_or(0, |entry| entry.level.get())
}

fn write_enchantments(stack: &mut WorkStack, mut levels: Vec<EnchantmentLevel>, rules: &ItemRules) {
    levels.sort_unstable_by_key(|entry| entry.enchantment);
    if let Some(enchantments) = Enchantments::new(&levels) {
        stack.set_typed(enchantments, &rules.items);
    }
}

pub(crate) fn enchant_randomly<R: Random>(
    stack: &mut WorkStack,
    options: Option<&[Id<Enchantment>]>,
    only_compatible: bool,
    rules: &ItemRules,
    random: &mut R,
) {
    let kind = stack.kind();
    let is_book = kind.is_some() && kind == rules.book;
    let candidates = || {
        let listed = options.into_iter().flatten().copied();
        let every = rules
            .enchantments
            .iter()
            .map(|rule| rule.id)
            .filter(|_| options.is_none());
        listed.chain(every).filter(move |&id| {
            !only_compatible
                || is_book
                || kind.is_some_and(|kind| {
                    rules
                        .enchantment(id)
                        .is_some_and(|rule| rule.supports(kind))
                })
        })
    };
    let length = candidates().count();
    let Some(index) = i64::try_from(length)
        .ok()
        .and_then(|length| bounded(random, length))
    else {
        return;
    };
    let Some(enchantment) = usize::try_from(index)
        .ok()
        .and_then(|index| candidates().nth(index))
    else {
        return;
    };
    let max_level = rules
        .enchantment(enchantment)
        .map_or(1, |rule| i32::try_from(rule.max_level).unwrap_or(i32::MAX));
    let level = between(random, 1, max_level).unwrap_or(1);
    if is_book && let Some(enchanted_book) = rules.enchanted_book {
        stack.replace(enchanted_book, 1);
    }
    raise(stack, enchantment, level, rules);
}

fn raise(stack: &mut WorkStack, enchantment: Id<Enchantment>, level: i32, rules: &ItemRules) {
    let Some(mut enchantments) = raised_enchantments(stack, rules) else {
        return;
    };
    if level <= 0 {
        return;
    }
    let level = u8::try_from(level.min(255)).unwrap_or(u8::MAX);
    let level = level.max(level_of(&enchantments, enchantment));
    with_level(&mut enchantments, enchantment, level);
    write_enchantments(stack, enchantments, rules);
}

pub(crate) fn set_enchantments<E: Copy, W: LootWorld<E>, R: Random>(
    stack: &mut WorkStack,
    levels: &[SetLevel],
    add: bool,
    inputs: LootInputs<'_, '_, E, W>,
    rules: &ItemRules,
    random: &mut R,
    scratch: &mut PredicateScratch,
) {
    if stack.kind().is_some()
        && stack.kind() == rules.book
        && let Some(enchanted_book) = rules.enchanted_book
    {
        stack.set_kind(enchanted_book, &rules.items);
    }
    let Some(mut enchantments) = raised_enchantments(stack, rules) else {
        return;
    };
    for entry in levels {
        let value = ConditionEvaluation::new(inputs, random, scratch).read_int(&entry.level);
        let current = i32::from(level_of(&enchantments, entry.enchantment));
        let new = if add {
            current.saturating_add(value)
        } else {
            value
        };
        let new = u8::try_from(new.clamp(0, 255)).unwrap_or(0);
        with_level(&mut enchantments, entry.enchantment, new);
    }
    write_enchantments(stack, enchantments, rules);
}
