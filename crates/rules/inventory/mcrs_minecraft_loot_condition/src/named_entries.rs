use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_location_predicate::SmokeTable;
use mcrs_minecraft_predicate::PredicateIssue;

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
