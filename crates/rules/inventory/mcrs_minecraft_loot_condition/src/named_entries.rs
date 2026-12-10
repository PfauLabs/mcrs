use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_predicate::{PredicateIssue, SmokeTable};

use crate::context_params::ContextParams;
use crate::member_kind::MemberKind;
use crate::node::{Condition, FloatProvider, IntProvider};

#[derive(Debug, Clone)]
pub struct NamedEntries {
    pub(crate) ints: Box<[NamedEntry<IntProvider>]>,
    pub(crate) floats: Box<[NamedEntry<FloatProvider>]>,
    pub(crate) predicates: Box<[NamedEntry<Condition>]>,
    pub(crate) smoke: Result<SmokeTable, PredicateIssue>,
    pub(crate) items: ItemTable,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NamedEntry<N> {
    pub(crate) node: N,
    pub(crate) reach: Reach,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Reach {
    pub(crate) reads: ContextParams,
    pub(crate) below: usize,
}

impl NamedEntries {
    pub(crate) fn reach(&self, kind: MemberKind, index: usize) -> Option<Reach> {
        match kind {
            MemberKind::IntProvider => self.ints.get(index).map(|named| named.reach),
            MemberKind::FloatProvider => self.floats.get(index).map(|named| named.reach),
            MemberKind::Predicate => self.predicates.get(index).map(|named| named.reach),
        }
    }
}
