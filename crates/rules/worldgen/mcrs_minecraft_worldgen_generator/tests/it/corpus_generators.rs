use crate::fault::{Checked, Fault, OrFault};

use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_worldgen_fixtures::registry;

use std::collections::{BTreeMap, BTreeSet};

use std::sync::Arc;

use std::sync::LazyLock;

use mcrs_minecraft_codec::Holder;

use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature};

use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;

use mcrs_minecraft_worldgen_generator::generator::{Generator, Nested};

use mcrs_minecraft_worldgen_feature::compile::LoadedFeatures;

use mcrs_minecraft_registry_fixtures::biome_registry;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::build_program;

use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::one_step;

const BIOME: &str = "minecraft:badlands";

const EXPECTED_MISSING: [&str; 0] = [];

fn corpus_tables() -> (FeatureTables, &'static LoadedFeatures) {
    let corpus = corpus_features();
    let step: Vec<Arc<CompiledPlacedFeature>> = corpus
        .features
        .keys()
        .map(|id| {
            Arc::new(CompiledPlacedFeature {
                id: Some(id.clone()),
                placed: PlacedFeature {
                    feature: Holder::Reference(id.clone()),
                    placement: Vec::new(),
                },
            })
        })
        .collect();
    (one_step(step, BIOME), corpus)
}

fn corpus_program() -> Checked<&'static (FeatureTables, FeatureProgram)> {
    static PROGRAM: LazyLock<Checked<(FeatureTables, FeatureProgram)>> = LazyLock::new(|| {
        let (tables, corpus) = corpus_tables();
        let program = build_program(&tables, corpus, &biome_registry(&[BIOME])?, 0);
        Ok((tables, program))
    });
    PROGRAM
        .as_ref()
        .map_err(|fault| Fault::new(format!("{fault:?}")))
}

fn places_something(generator: &Generator) -> bool {
    let nested = |nested: &Nested| nested.generator.as_ref().is_some_and(places_something);
    match generator {
        Generator::RandomSelector { features, default } => {
            features.iter().any(|(_, feature)| nested(feature)) || nested(default)
        }
        Generator::WeightedRandomSelector(features) => {
            features.iter().any(|(_, feature)| nested(feature))
        }
        Generator::RandomBooleanSelector {
            feature_true,
            feature_false,
        } => nested(feature_true) || nested(feature_false),
        Generator::Overlay(features) | Generator::Sequence(features) => features.iter().any(nested),
        Generator::CoralTree(feature) | Generator::CoralClaw(feature) => nested(feature),
        Generator::NoOp => false,
        _ => true,
    }
}

fn runnable() -> Checked<BTreeSet<ResourceLocationBuf>> {
    let (tables, program) = corpus_program()?;
    let step = tables
        .features
        .steps
        .first()
        .or_fault("the corpus has a step")?;
    let mut named = BTreeSet::new();
    for (index, entry) in step.iter().enumerate() {
        if program.generator_at(0, index).is_some_and(places_something) {
            named.insert(entry.id.clone().or_fault("every corpus entry is named")?);
        }
    }
    Ok(named)
}

#[test]
fn every_feature_and_every_feature_type_of_the_corpus_has_a_generator() -> Checked {
    the_census_of_what_still_places_nothing()?;
    every_feature_type_the_corpus_uses_compiles_to_a_generator()
}

fn the_census_of_what_still_places_nothing() -> Checked {
    let runnable = runnable()?;
    let features: BTreeMap<ResourceLocationBuf, Feature> = registry("feature");
    let missing: BTreeSet<&str> = features
        .keys()
        .filter(|id| !runnable.contains(*id))
        .map(mcrs_minecraft_resource::ResourceLocationBuf::as_str)
        .collect();
    let expected: BTreeSet<&str> = EXPECTED_MISSING.iter().copied().collect();
    assert_eq!(
        missing, expected,
        "the set of features with no generator moved"
    );
    Ok(())
}

fn corpus_feature_types() -> BTreeMap<&'static str, Vec<Feature>> {
    fn collect(feature: &Feature, out: &mut BTreeMap<&'static str, Vec<Feature>>) {
        out.entry(feature.location())
            .or_default()
            .push(feature.clone());
        feature.visit_placed_features(&mut |placed| {
            if let Holder::Inline(placed) = placed
                && let Holder::Inline(nested) = &placed.feature
            {
                collect(nested, out);
            }
        });
    }

    let mut types = BTreeMap::new();
    for feature in registry::<Feature>("feature").values() {
        collect(feature, &mut types);
    }
    types
}

const EXPECTED_MISSING_TYPES: [&str; 0] = [];

fn every_feature_type_the_corpus_uses_compiles_to_a_generator() -> Checked {
    let types = corpus_feature_types();
    let mut kinds = Vec::new();
    let mut step: Vec<Arc<CompiledPlacedFeature>> = Vec::new();
    for (kind, features) in &types {
        for feature in features {
            kinds.push(*kind);
            step.push(Arc::new(CompiledPlacedFeature {
                id: None,
                placed: PlacedFeature {
                    feature: Holder::Inline(Box::new(feature.clone())),
                    placement: Vec::new(),
                },
            }));
        }
    }
    let tables = one_step(step, BIOME);
    let program = build_program(&tables, corpus_features(), &biome_registry(&[BIOME])?, 0);
    let covered: BTreeSet<&str> = tables
        .features
        .steps
        .first()
        .or_fault("the corpus has a step")?
        .iter()
        .zip(&kinds)
        .enumerate()
        .filter(|(index, _)| program.generator_at(0, *index).is_some())
        .map(|(_, (_, kind))| *kind)
        .collect();
    let missing: BTreeSet<&str> = types
        .keys()
        .copied()
        .filter(|kind| !covered.contains(kind))
        .collect();
    assert_eq!(
        missing,
        EXPECTED_MISSING_TYPES.into_iter().collect::<BTreeSet<_>>(),
        "the set of feature types with no generator moved"
    );
    Ok(())
}
