use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::context_params::ContextParams;
use crate::evaluation::Evaluation;
use crate::loot_inputs::LootInputs;
use crate::loot_world::LootWorld;
use crate::node::IntNode;

#[derive(Debug, Clone, PartialEq)]
pub struct IntProvider(pub(crate) IntNode);

impl IntProvider {
    #[must_use]
    pub const fn constant(value: i32) -> Self {
        Self(IntNode::Constant(value))
    }

    pub fn read<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        inputs: LootInputs<'_, '_, E, W>,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) -> i32 {
        Evaluation::new(inputs, random, scratch).read_int(&self.0)
    }

    #[must_use]
    pub fn reads(&self) -> ContextParams {
        self.0.reads()
    }
}
