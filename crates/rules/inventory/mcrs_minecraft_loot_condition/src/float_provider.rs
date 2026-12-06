use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::context_params::ContextParams;
use crate::evaluation::Evaluation;
use crate::loot_inputs::LootInputs;
use crate::loot_world::LootWorld;
use crate::node::FloatNode;

#[derive(Debug, Clone, PartialEq)]
pub struct FloatProvider(pub(crate) FloatNode);

impl FloatProvider {
    #[must_use]
    pub const fn constant(value: f32) -> Self {
        Self(FloatNode::Constant(value))
    }

    pub fn read<E: Copy, W: LootWorld<E>, R: Random>(
        &self,
        inputs: LootInputs<'_, '_, E, W>,
        random: &mut R,
        scratch: &mut PredicateScratch,
    ) -> f32 {
        Evaluation::new(inputs, random, scratch).read_float(&self.0)
    }

    #[must_use]
    pub fn reads(&self) -> ContextParams {
        self.0.reads()
    }
}
