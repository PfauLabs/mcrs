use std::sync::Arc;

use mcrs_minecraft_block_predicate::provider::Holder;

use mcrs_minecraft_registries::Registries;

use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;

use mcrs_minecraft_worldgen_feature::proto::Feature;

use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;

use crate::feature_programs::build_program;
use crate::feature_programs::corpus_features;
use crate::feature_programs::one_step;
use mcrs_minecraft_registry_fixtures::biome_registry;

const BIOME: &str = "minecraft:badlands";

pub(crate) fn ore_tables() -> (FeatureTables, Vec<String>) {
    let corpus = corpus_features();

    let mut named: Vec<String> = Vec::new();
    let mut step: Vec<Arc<CompiledPlacedFeature>> = Vec::new();
    for (id, entry) in &corpus.placed_features {
        let feature = match &entry.feature {
            Holder::Reference(name) => corpus
                .features
                .get(name)
                .unwrap_or_else(|| panic!("{id} names {name}, which the corpus does not declare")),
            Holder::Inline(inline) => inline.as_ref(),
        };
        if !matches!(feature, Feature::Ore { .. }) {
            continue;
        }
        named.push(match &entry.feature {
            Holder::Reference(name) => name.as_str().to_owned(),
            Holder::Inline(_) => format!("{id} (inline)"),
        });
        step.push(Arc::new(CompiledPlacedFeature {
            id: Some(id.clone()),
            placed: entry.clone(),
        }));
    }
    (one_step(step, BIOME), named)
}

pub(crate) fn one_biome_registry() -> Registries {
    biome_registry(&[
        BIOME,
        "minecraft:eroded_badlands",
        "minecraft:frozen_ocean",
        "minecraft:deep_frozen_ocean",
    ])
    .unwrap()
}

pub(crate) fn ore_biomes() -> mcrs_minecraft_worldgen_seed_map::ColumnBiomes {
    crate::fill_contexts::column_biomes(&mcrs_minecraft_biome::source::BiomeSource::Fixed {
        biome: mcrs_minecraft_registry_fixtures::biome_id(&one_biome_registry(), BIOME).unwrap(),
    })
}

pub(crate) fn ore_program(tables: &FeatureTables) -> FeatureProgram {
    let program = build_program(tables, corpus_features(), &one_biome_registry(), 0);
    assert!(
        program.slot_of(0).is_some(),
        "{BIOME} is not the entry the registry numbers 0, so the palette these \
         tests fill with carries no features at all"
    );
    program
}
