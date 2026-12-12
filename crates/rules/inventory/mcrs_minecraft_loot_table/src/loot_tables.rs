use core::fmt;

use mcrs_minecraft_block::definition::LootId;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot::registry_keys::{LootTable, NamedItemModifier};
use mcrs_minecraft_loot_condition::{
    ConditionEvaluation, ContextParam, ContextParams, LootContext, LootInputs, LootWorld,
    NamedEntries,
};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_resource_id::Id;

use crate::item_rules::ItemRules;
use crate::keyed_seed::{self, KeyedSeed};
use crate::loot_scratch::LootScratch;
use crate::predicate_ref::PredicateRef;
use crate::table::{Evaluation, Table};

#[derive(Debug, Clone)]
pub struct LootTables {
    tables: Box<[Table]>,
    named: usize,
    reads: Box<[ContextParams]>,
    by_block: Box<[Option<Id<LootTable>>]>,
    rules: ItemRules,
}

impl LootTables {
    #[must_use]
    pub fn new(
        tables: Box<[Table]>,
        named: usize,
        reads: Box<[ContextParams]>,
        by_block: Box<[Option<Id<LootTable>>]>,
        rules: ItemRules,
    ) -> Self {
        Self {
            tables,
            named,
            reads,
            by_block,
            rules,
        }
    }

    #[must_use]
    pub fn reads_at(&self, index: usize) -> Option<ContextParams> {
        self.reads.get(index).copied()
    }

    #[must_use]
    pub fn table_reads(&self, id: Id<LootTable>) -> Option<ContextParams> {
        self.reads
            .get(id.index())
            .filter(|_| id.index() < self.named)
            .copied()
    }

    #[must_use]
    pub fn modifier_reads(&self, id: Id<NamedItemModifier>) -> Option<ContextParams> {
        self.named
            .checked_add(id.index())
            .and_then(|index| self.reads.get(index))
            .copied()
    }

    pub fn test_predicate<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        named: &NamedEntries,
        predicate: PredicateRef<'_>,
        context: &LootContext<'_, E>,
        world: &W,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) -> Option<bool> {
        let condition = match predicate {
            PredicateRef::Named(id) => &named.predicates.get(id.index())?.node,
            PredicateRef::Baked(condition) => condition,
        };
        let inputs = LootInputs {
            named,
            context,
            world,
        };
        Some(ConditionEvaluation::new(inputs, random, scratch).test(condition))
    }

    #[must_use]
    pub fn block_table(&self, loot: LootId) -> Option<Id<LootTable>> {
        self.by_block.get(usize::from(loot.0)).copied().flatten()
    }

    pub fn keyed_stream(&self, seed: KeyedSeed) -> Result<XoroshiroRandom, RollError> {
        let baked = self.table(seed.table)?;
        Ok(keyed_seed::stream(seed, baked.name_key))
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "the named entries are lent beside the tables"
        )
    )]
    pub fn roll<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        named: &NamedEntries,
        table: Id<LootTable>,
        context: &LootContext<'_, E>,
        world: &W,
        random: &mut R,
        scratch: &mut LootScratch,
        stacks: &mut Vec<Option<ItemStack>>,
    ) -> Result<(), RollError> {
        let baked = self.table(table)?;
        check(context)?;
        let evaluation = Evaluation {
            tables: &self.tables,
            named,
            context,
            world,
            rules: &self.rules,
        };
        evaluation.root(baked, random, scratch, stacks);
        Ok(())
    }

    fn table(&self, table: Id<LootTable>) -> Result<&Table, RollError> {
        self.tables
            .get(table.index())
            .filter(|_| table.index() < self.named)
            .ok_or(RollError::UnknownTable(table))
    }
}

fn check<E>(context: &LootContext<'_, E>) -> Result<(), RollError> {
    let held = context.held();
    let required = ContextParams::required(context.key_set());
    let allowed = ContextParams::allowed(context.key_set());
    for param in ContextParam::ALL {
        if required.contains(param) && !held.contains(param) {
            return Err(RollError::MissingParam(param));
        }
        if held.contains(param) && !allowed.contains(param) {
            return Err(RollError::UnexpectedParam(param));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RollError {
    UnknownTable(Id<LootTable>),
    MissingParam(ContextParam),
    UnexpectedParam(ContextParam),
}

impl fmt::Display for RollError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RollError::UnknownTable(table) => write!(f, "no loot table {}", table.number()),
            RollError::MissingParam(param) => {
                write!(f, "the context lacks the required parameter {param}")
            }
            RollError::UnexpectedParam(param) => {
                write!(
                    f,
                    "the context holds the parameter {param}, which its key set does not allow"
                )
            }
        }
    }
}

impl core::error::Error for RollError {}
