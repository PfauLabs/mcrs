use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_location_predicate::SmokeTable;
use mcrs_minecraft_loot::registry_keys::LootCondition;
use mcrs_minecraft_predicate::{PredicateIssue, PredicateScratch};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource_id::Id;

use crate::context_params::ContextParams;
use crate::evaluation::ConditionEvaluation;
use crate::loot_context::LootContext;
use crate::loot_inputs::LootInputs;
use crate::loot_world::LootWorld;
use crate::node::{Condition, FloatProvider, IntProvider};

#[derive(Debug, Clone)]
pub struct NamedEntries {
    pub ints: Box<[NamedEntry<IntProvider>]>,
    pub floats: Box<[NamedEntry<FloatProvider>]>,
    pub predicates: Box<[NamedEntry<Condition>]>,
    pub smoke: Result<SmokeTable, PredicateIssue>,
    pub items: ItemTable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedEntry<N> {
    pub node: N,
    pub reach: Reach,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reach {
    pub reads: ContextParams,
    pub below: usize,
}

impl NamedEntries {
    #[must_use]
    pub fn predicate_reads(&self, id: Id<LootCondition>) -> Option<ContextParams> {
        self.predicates
            .get(id.index())
            .map(|entry| entry.reach.reads)
    }

    pub fn test_predicate<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        id: Id<LootCondition>,
        context: &LootContext<'_, E>,
        world: &W,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) -> Option<bool> {
        let named = self.predicates.get(id.index())?;
        let inputs = LootInputs {
            named: self,
            context,
            world,
        };
        Some(ConditionEvaluation::new(inputs, random, scratch).test(&named.node))
    }
}
