use crate::fault::{Checked, Fault, OrFault};

use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_worldgen_fixtures::registry;

use std::collections::{BTreeMap, BTreeSet};

use std::sync::Arc;

use std::sync::LazyLock;

use mcrs_minecraft_block_predicate::provider::Holder;

use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;
use mcrs_minecraft_worldgen_feature::placer::OreBuffers;

use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature};

use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;

use mcrs_minecraft_worldgen_generator::generator::{Generator, Nested};

use mcrs_minecraft_worldgen_feature::compile::LoadedFeatures;

use mcrs_minecraft_registry_fixtures::biome_registry;
use mcrs_minecraft_registry_fixtures::blocks;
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

fn generator_of<'a>(
    tables: &FeatureTables,
    program: &'a FeatureProgram,
    name: &str,
) -> Checked<Option<&'a Generator>> {
    let index = tables
        .features
        .steps
        .first()
        .or_fault("the corpus has a step")?
        .iter()
        .position(|entry| {
            entry
                .id
                .as_ref()
                .is_some_and(|entry| entry.as_str() == name)
        })
        .or_fault(format!("the corpus declares {name}"))?;
    Ok(program.generator_at(0, index))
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
        if program
            .generator_at(0, index)
            .is_some_and(Generator::places_something)
        {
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

#[test]
fn the_corpus_features_compile_to_their_shapes() -> Checked {
    the_tree_selectors_reach_their_fallen_entry()?;
    a_simple_random_selector_compiles_to_equal_weights()?;
    a_pale_oak_runs_its_moss_patch()?;
    the_pale_garden_carpet_compiles_to_a_shape_table()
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

fn the_tree_selectors_reach_their_fallen_entry() -> Checked {
    let (tables, program) = corpus_program()?;

    fn has_fallen(nested: &Nested) -> bool {
        matches!(nested.generator, Some(Generator::FallenTree(_)))
    }

    let Some(Generator::RandomSelector { features, default }) =
        generator_of(tables, program, "minecraft:trees_plains")?
    else {
        return Err(Fault::new("trees_plains is a random_selector"));
    };
    assert!(
        features.iter().any(|(_, nested)| has_fallen(nested)) || has_fallen(default),
        "no entry of trees_plains reaches fallen_oak_tree"
    );
    Ok(())
}

fn a_simple_random_selector_compiles_to_equal_weights() -> Checked {
    let (tables, program) = corpus_program()?;
    let Some(Generator::WeightedRandomSelector(features)) =
        generator_of(tables, program, "minecraft:forest_flowers")?
    else {
        return Err(Fault::new("forest_flowers is a simple_random_selector"));
    };
    assert!(features.iter().all(|(weight, _)| *weight == 1));
    Ok(())
}

fn a_pale_oak_runs_its_moss_patch() -> Checked {
    let (tables, program) = corpus_program()?;
    assert!(
        program
            .run(&mut Vec::new(), &mut OreBuffers::default(), &mut Vec::new())
            .moss_patch
            .is_some(),
        "the decorator has no patch to run"
    );
    let Some(Generator::Tree(tree)) = generator_of(tables, program, "minecraft:pale_oak")? else {
        return Err(Fault::new("pale_oak is a tree"));
    };
    assert!(
        tree.decorators.iter().any(|decorator| matches!(
            decorator.0,
            mcrs_minecraft_worldgen_feature::tree::TreeDecorator::PaleMoss { .. }
        )),
        "pale_oak lost its pale moss decorator"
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

fn the_pale_garden_carpet_compiles_to_a_shape_table() -> Checked {
    let (tables, program) = corpus_program()?;
    let Some(Generator::SimpleBlock(config)) =
        generator_of(tables, program, "minecraft:pale_moss_vegetation")?
    else {
        return Err(Fault::new("pale_moss_vegetation is a simple_block"));
    };
    let carpet = config
        .tables
        .mossy_carpet
        .as_ref()
        .or_fault("the corpus holds pale_moss_carpet")?;
    assert_eq!(
        carpet.by_state.len(),
        mcrs_minecraft_worldgen_tree_place::mossy_carpet::SHAPE_COUNT,
        "every state of the block has a shape"
    );
    let moss_block = blocks()
        .0
        .block("minecraft:pale_moss_block")
        .or_fault("the corpus holds pale_moss_block")?
        .default_state_id;
    assert!(
        carpet
            .attaches
            .iter()
            .all(|mask| mask.contains(usize::from(moss_block.number()))),
        "a full cube is something the carpet can climb on every side"
    );
    Ok(())
}
