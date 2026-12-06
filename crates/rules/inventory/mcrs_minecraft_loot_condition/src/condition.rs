use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::context_params::ContextParams;
use crate::evaluation::Evaluation;
use crate::loot_inputs::LootInputs;
use crate::loot_world::LootWorld;
use crate::node::Test;

#[derive(Debug, Clone, PartialEq)]
pub struct Condition(pub(crate) Test);

impl Condition {
    pub fn test<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        inputs: LootInputs<'_, '_, E, W>,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) -> bool {
        Evaluation::new(inputs, random, scratch).test(&self.0)
    }

    #[must_use]
    pub fn reads(&self) -> ContextParams {
        self.0.reads()
    }
}
