use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot_condition::{
    Condition, ConditionEvaluation, DynamicName, FloatProvider, IntProvider, LootContext,
    LootInputs, LootWorld, NamedEntries, bounded,
};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::item_rules::ItemRules;
use crate::loot_scratch::{Candidate, LootScratch};
use crate::modifier::{self, Modifier, ModifierOp};
use crate::set_attribute;
use crate::work_stack::WorkStack;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name_key: u64,
    pub pools: Box<[Pool]>,
    pub entries: Box<[Entry]>,
    pub items: Box<[Kind]>,
    pub nested: Box<[Option<u32>]>,
    pub modifiers: Box<[Modifier]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pool {
    pub condition: Option<Condition>,
    pub rolls: IntProvider,
    pub bonus_rolls: FloatProvider,
    pub entries: Span,
    pub modifiers: Box<[Modifier]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub condition: Option<Condition>,
    pub kind: EntryKind,
    pub modifiers: Box<[Modifier]>,
    pub weight: i32,
    pub quality: i32,
    pub parent: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EntryKind {
    Item(Kind),
    Empty,
    Tag(Span),
    ExpandedTag(Span),
    Tables(Span),
    ExpandedTables(Span),
    Dynamic(DynamicName),
    Alternatives(Span),
    Sequence(Span),
    Group(Span),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    fn indices(self) -> core::ops::Range<u32> {
        self.start..self.end
    }
}

pub(crate) struct Evaluation<'e, 'c, E, W> {
    pub(crate) tables: &'e [Table],
    pub(crate) named: &'e NamedEntries,
    pub(crate) context: &'e LootContext<'c, E>,
    pub(crate) world: &'e W,
    pub(crate) rules: &'e ItemRules,
}

#[derive(Clone, Copy)]
struct Place<'p> {
    table: &'p Table,
    pool: &'p Pool,
    leaf: u32,
    outer: Option<&'p Place<'p>>,
}

impl Table {
    fn entry(&self, index: u32) -> Option<&Entry> {
        self.entries.get(usize::try_from(index).ok()?)
    }

    fn item(&self, index: u32) -> Option<Kind> {
        self.items.get(usize::try_from(index).ok()?).copied()
    }

    pub(crate) fn nested(&self, index: u32) -> Option<u32> {
        self.nested
            .get(usize::try_from(index).ok()?)
            .copied()
            .flatten()
    }
}

impl<'e, 'c, E: Copy, W: LootWorld<E>> Evaluation<'e, 'c, E, W> {
    pub(crate) fn inputs(&self) -> LootInputs<'e, 'c, E, W> {
        LootInputs {
            named: self.named,
            context: self.context,
            world: self.world,
        }
    }

    pub(crate) fn root<R: Random>(
        &self,
        table: &Table,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) {
        self.table(table, None, random, scratch, stacks);
    }

    fn table<R: Random>(
        &self,
        table: &Table,
        outer: Option<&Place<'_>>,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) {
        for pool in &table.pools {
            self.pool(table, pool, outer, random, scratch, stacks);
        }
    }

    fn pool<R: Random>(
        &self,
        table: &Table,
        pool: &Pool,
        outer: Option<&Place<'_>>,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) {
        if !self.passes(pool.condition.as_ref(), random, &mut scratch.predicates) {
            return;
        }
        let mut evaluation =
            ConditionEvaluation::new(self.inputs(), random, &mut scratch.predicates);
        let rolls = evaluation.read_int(&pool.rolls);
        let bonus_rolls = evaluation.read_float(&pool.bonus_rolls);
        let bonus = (bonus_rolls * self.context.luck).floor() as i32;
        for _ in 0..rolls.saturating_add(bonus) {
            scratch.candidates.clear();
            for index in pool.entries.indices() {
                self.expand(table, index, random, scratch);
            }
            if let Some(chosen) = choose(&mut scratch.candidates, random) {
                let place = Place {
                    table,
                    pool,
                    leaf: chosen.entry,
                    outer,
                };
                self.make(&place, chosen.member, random, scratch, stacks);
            }
        }
    }

    fn expand<R: Random>(
        &self,
        table: &Table,
        index: u32,
        random: &mut R,
        scratch: &mut LootScratch,
    ) -> bool {
        let Some(entry) = table.entry(index) else {
            return false;
        };
        if !self.passes(entry.condition.as_ref(), random, &mut scratch.predicates) {
            return false;
        }
        let candidate = |member| Candidate {
            entry: index,
            member,
            weight: self.weight(entry),
        };
        match entry.kind {
            EntryKind::Item(_)
            | EntryKind::Empty
            | EntryKind::Tag(_)
            | EntryKind::Tables(_)
            | EntryKind::Dynamic(_) => {
                scratch.candidates.push(candidate(None));
                true
            }
            EntryKind::ExpandedTag(members) | EntryKind::ExpandedTables(members) => {
                scratch
                    .candidates
                    .extend(members.indices().map(|member| candidate(Some(member))));
                true
            }
            EntryKind::Alternatives(children) => children
                .indices()
                .any(|child| self.expand(table, child, random, scratch)),
            EntryKind::Sequence(children) => children
                .indices()
                .all(|child| self.expand(table, child, random, scratch)),
            EntryKind::Group(children) => {
                for child in children.indices() {
                    self.expand(table, child, random, scratch);
                }
                true
            }
        }
    }

    fn weight(&self, entry: &Entry) -> i32 {
        let weight = entry.quality as f32 * self.context.luck + entry.weight as f32;
        let weight = weight.floor() as i32;
        weight.max(0)
    }

    fn make<R: Random>(
        &self,
        place: &Place<'_>,
        member: Option<u32>,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) {
        let table = place.table;
        let Some(entry) = table.entry(place.leaf) else {
            return;
        };
        match &entry.kind {
            EntryKind::Item(kind) => {
                self.emit(place, WorkStack::one(*kind), random, scratch, stacks);
            }
            EntryKind::Tag(members) => {
                for kind in members.indices().filter_map(|index| table.item(index)) {
                    self.emit(place, WorkStack::one(kind), random, scratch, stacks);
                }
            }
            EntryKind::ExpandedTag(_) => {
                if let Some(kind) = member.and_then(|index| table.item(index)) {
                    self.emit(place, WorkStack::one(kind), random, scratch, stacks);
                }
            }
            EntryKind::Tables(members) => {
                for index in members.indices() {
                    self.nested(place, table.nested(index), random, scratch, stacks);
                }
            }
            EntryKind::ExpandedTables(_) => {
                let nested = member.and_then(|index| table.nested(index));
                self.nested(place, nested, random, scratch, stacks);
            }
            EntryKind::Dynamic(name) => {
                for stack in self.context.dynamic_name(*name) {
                    self.emit(
                        place,
                        WorkStack::copy(stack.as_ref()),
                        random,
                        scratch,
                        stacks,
                    );
                }
            }
            EntryKind::Empty
            | EntryKind::Alternatives(_)
            | EntryKind::Sequence(_)
            | EntryKind::Group(_) => {}
        }
    }

    fn nested<R: Random>(
        &self,
        place: &Place<'_>,
        nested: Option<u32>,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) {
        let table = nested
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.tables.get(index));
        if let Some(table) = table {
            self.table(table, Some(place), random, scratch, stacks);
        }
    }

    fn emit<R: Random>(
        &self,
        place: &Place<'_>,
        mut stack: WorkStack,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) {
        let mut at = Some(place);
        while let Some(place) = at {
            self.modify(place, &mut stack, random, &mut scratch.predicates);
            at = place.outer;
        }
        stack.divide(&self.rules.items, stacks);
    }

    fn modify<R: Random>(
        &self,
        place: &Place<'_>,
        stack: &mut WorkStack,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) {
        let Some(entry) = place.table.entry(place.leaf) else {
            return;
        };
        let table = place.table;
        self.apply_all(&entry.modifiers, table, stack, random, scratch);
        let mut parent = entry.parent;
        while let Some(composite) = parent.and_then(|index| table.entry(index)) {
            self.apply_all(&composite.modifiers, table, stack, random, scratch);
            parent = composite.parent;
        }
        self.apply_all(&place.pool.modifiers, table, stack, random, scratch);
        self.apply_all(&table.modifiers, table, stack, random, scratch);
    }

    fn apply_all<R: Random>(
        &self,
        modifiers: &[Modifier],
        holder: &Table,
        stack: &mut WorkStack,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) {
        for modifier in modifiers {
            self.apply(modifier, holder, stack, random, scratch);
        }
    }

    fn apply<R: Random>(
        &self,
        modifier: &Modifier,
        holder: &Table,
        stack: &mut WorkStack,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) {
        let inputs = self.inputs();
        let rules = self.rules;
        if !self.passes(modifier.condition.as_ref(), random, scratch) {
            return;
        }
        let count = stack.count();
        match &modifier.op {
            ModifierOp::Unresolved | ModifierOp::Pending => {}
            ModifierOp::SetCount { count: value, add } => {
                let value = ConditionEvaluation::new(inputs, random, scratch).read_int(value);
                stack.count = if *add {
                    count.saturating_add(value)
                } else {
                    value
                };
            }
            ModifierOp::ExplosionDecay => {
                if let Some(radius) = self.context.explosion_radius {
                    let chance = 1.0 / radius;
                    stack.count = (0..count)
                        .map(|_| i32::from(random.next_f32() <= chance))
                        .sum();
                }
            }
            ModifierOp::Limit { min, max } => {
                let floor = min
                    .as_ref()
                    .map(|min| ConditionEvaluation::new(inputs, random, scratch).read_int(min));
                let ceiling = max
                    .as_ref()
                    .map(|max| ConditionEvaluation::new(inputs, random, scratch).read_int(max));
                stack.count = match (floor, ceiling) {
                    (None, None) => count,
                    (None, Some(ceiling)) => count.min(ceiling),
                    (Some(floor), None) => count.max(floor),
                    (Some(floor), Some(ceiling)) => count.max(floor).min(floor.max(ceiling)),
                };
            }
            ModifierOp::OreDrops(_)
            | ModifierOp::UniformBonus { .. }
            | ModifierOp::BinomialBonus { .. } => {
                if let Some(tool) = self.context.tool {
                    stack.count = modifier::apply_bonus(&modifier.op, tool, count, random);
                }
            }
            ModifierOp::Discard => stack.discard(),
            ModifierOp::SetItem(kind) => {
                if stack.read().is_some() {
                    stack.set_kind(*kind, &rules.items);
                }
            }
            ModifierOp::SetDamage { damage, add } => {
                modifier::set_damage(stack, damage, *add, inputs, &rules.items, random, scratch);
            }
            ModifierOp::EnchantRandomly {
                options,
                only_compatible,
            } => modifier::enchant_randomly(
                stack,
                options.as_deref(),
                *only_compatible,
                rules,
                random,
            ),
            ModifierOp::SetEnchantments { levels, add } => {
                modifier::set_enchantments(stack, levels, *add, inputs, rules, random, scratch);
            }
            ModifierOp::Sequence(modifiers) => {
                self.apply_all(modifiers, holder, stack, random, scratch);
            }
            ModifierOp::Named(slot) => {
                let target = holder
                    .nested(*slot)
                    .and_then(|target| self.tables.get(usize::try_from(target).ok()?));
                if let Some(target) = target {
                    self.apply_all(&target.modifiers, target, stack, random, scratch);
                }
            }
            ModifierOp::EnchantedCountIncrease(increase) => {
                increase.apply(stack, inputs, random, scratch);
            }
            ModifierOp::SetAttributes { elements, replace } => {
                let items = &rules.items;
                set_attribute::set_attributes(
                    stack, elements, *replace, inputs, items, random, scratch,
                );
            }
            ModifierOp::Filtered {
                filter,
                on_pass,
                on_fail,
            } => {
                let branch = if stack.passes(filter, &rules.items) {
                    on_pass
                } else {
                    on_fail
                };
                self.apply_all(branch, holder, stack, random, scratch);
            }
        }
    }

    fn passes<R: Random>(
        &self,
        condition: Option<&Condition>,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) -> bool {
        condition.is_none_or(|condition| {
            ConditionEvaluation::new(self.inputs(), random, scratch).test(condition)
        })
    }
}

fn choose<R: Random>(candidates: &mut Vec<Candidate>, random: &mut R) -> Option<Candidate> {
    candidates.retain(|candidate| candidate.weight > 0);
    match candidates.as_slice() {
        [] => None,
        [only] => Some(*only),
        many => {
            let total = many.iter().fold(0, |total: i64, candidate| {
                total.saturating_add(i64::from(candidate.weight))
            });
            let mut pick = bounded(random, total)?;
            many.iter().copied().find(|candidate| {
                pick -= candidate.weight;
                pick < 0
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_item_component::Builtin;
    use mcrs_minecraft_item_table::ItemTable;
    use mcrs_minecraft_location_predicate::BlockHost;
    use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
    use mcrs_minecraft_loot_condition_bake::add_loot_conditions;
    use mcrs_minecraft_loot_condition_bake::bake_named_entries;
    use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
    use mcrs_minecraft_registry_fixtures::{test_corpus, test_item_table, test_registries_with};
    use mcrs_minecraft_resource_id::Id;

    #[test]
    fn loot_mod_004_apply_bonus_without_a_tool_keeps_the_count_and_the_generator() {
        let rules = ItemRules {
            items: ItemTable::leak([Vec::<Builtin>::new()]),
            enchantments: Box::new([]),
            book: None,
            enchanted_book: None,
        };
        let context = LootContext::<()>::try_new(ContextKeySet::Empty).expect("a source key set");
        let registries = test_registries_with(add_loot_conditions);
        let (named, _) = bake_named_entries(&test_corpus().0.0, &registries, test_item_table())
            .expect("the loot registries are declared");
        let evaluation = Evaluation {
            tables: &[],
            named: &named,
            context: &context,
            world: &BlockHost::none(),
            rules: &rules,
        };
        let enchantment = Id::checked(0, 1);
        for op in [
            ModifierOp::OreDrops(enchantment),
            ModifierOp::UniformBonus {
                enchantment,
                multiplier: 1,
            },
            ModifierOp::BinomialBonus {
                enchantment,
                extra: 3,
                probability: 0.5,
            },
        ] {
            let modifier = Modifier {
                condition: None,
                op,
            };
            let mut random = XoroshiroRandom::new(7);
            let before = random.clone();
            let mut stack = WorkStack::one(Kind(0));
            stack.count = 2;
            let holder = Table {
                name_key: 0,
                pools: Box::new([]),
                entries: Box::new([]),
                items: Box::new([]),
                nested: Box::new([]),
                modifiers: Box::new([]),
            };
            evaluation.apply(
                &modifier,
                &holder,
                &mut stack,
                &mut random,
                &mut PredicateScratch::default(),
            );
            assert_eq!((stack.count, &random), (2, &before), "{modifier:?}");
        }
    }
}
