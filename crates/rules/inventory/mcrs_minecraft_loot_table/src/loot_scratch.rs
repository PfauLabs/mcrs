use mcrs_minecraft_predicate::PredicateScratch;

#[derive(Debug, Clone, Default)]
pub struct LootScratch {
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) predicates: PredicateScratch,
}

impl LootScratch {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) entry: u32,
    pub(crate) member: Option<u32>,
    pub(crate) weight: i32,
}
