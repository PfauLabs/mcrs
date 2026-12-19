use std::sync::Arc;

use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;

use crate::feature_programs::corpus_features;
use crate::feature_programs::one_step;

pub(crate) fn every_placed_feature() -> FeatureTables {
    let corpus = corpus_features();
    let step = corpus
        .placed_features
        .iter()
        .map(|(id, entry)| {
            Arc::new(CompiledPlacedFeature {
                id: Some(id.clone()),
                placed: entry.clone(),
            })
        })
        .collect();
    one_step(step, "minecraft:plains")
}
