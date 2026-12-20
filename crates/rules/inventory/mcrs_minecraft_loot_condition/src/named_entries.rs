use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_location_predicate::SmokeTable;
use mcrs_minecraft_loot::registry_keys::LootCondition;
use mcrs_minecraft_predicate::PredicateIssue;
use mcrs_minecraft_resource_id::Id;

use crate::context_params::ContextParams;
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
    pub fn empty(items: ItemTable) -> Self {
        Self {
            ints: Box::default(),
            floats: Box::default(),
            predicates: Box::default(),
            smoke: Ok(SmokeTable::default()),
            items,
        }
    }

    #[must_use]
    pub fn predicate_reads(&self, id: Id<LootCondition>) -> Option<ContextParams> {
        self.predicates
            .get(id.index())
            .map(|entry| entry.reach.reads)
    }
}
