use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_predicate::{PredicateIssue, SmokeTable};

use crate::context_params::ContextParams;
use crate::entry_kind::EntryKind;
use crate::node::{FloatNode, IntNode, Test};

#[derive(Debug, Clone)]
pub struct NamedEntries {
    pub(crate) ints: Box<[Named<IntNode>]>,
    pub(crate) floats: Box<[Named<FloatNode>]>,
    pub(crate) predicates: Box<[Named<Test>]>,
    pub(crate) smoke: Result<SmokeTable, PredicateIssue>,
    pub(crate) items: ItemTable,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Named<N> {
    pub(crate) node: N,
    pub(crate) reach: Reach,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Reach {
    pub(crate) reads: ContextParams,
    pub(crate) below: usize,
}

impl NamedEntries {
    pub(crate) fn reach(&self, kind: EntryKind, index: usize) -> Option<Reach> {
        match kind {
            EntryKind::Int => self.ints.get(index).map(|named| named.reach),
            EntryKind::Float => self.floats.get(index).map(|named| named.reach),
            EntryKind::Predicate => self.predicates.get(index).map(|named| named.reach),
        }
    }
}
