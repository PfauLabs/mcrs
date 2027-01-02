use crate::fault::Checked;

use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_worldgen_fixtures::registry;

use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_codec::Holder;

use mcrs_minecraft_worldgen_feature::proto::Feature;

use mcrs_minecraft_worldgen_generator::generator::{Generator, Nested};

use mcrs_minecraft_registry_fixtures::biome_registry;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::{
    build_element_program, element_generator,
};

use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;

const BIOME: &str = "minecraft:badlands";

const EXPECTED_MISSING: [&str; 0] = [];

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
    let ids: Vec<&ResourceLocationBuf> = corpus_features().features.keys().collect();
    let (program, elements) = build_element_program(
        ids.iter()
            .map(|&id| Holder::Reference(id.clone()))
            .collect(),
        &biome_registry(&[BIOME])?,
        0,
    );
    Ok(ids
        .into_iter()
        .zip(elements)
        .filter(|&(_, element)| element_generator(&program, element).is_some_and(places_something))
        .map(|(id, _)| id.clone())
        .collect())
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
    let (kinds, features): (Vec<&str>, Vec<Holder<Feature>>) = types
        .iter()
        .flat_map(|(kind, features)| features.iter().map(move |feature| (*kind, feature)))
        .map(|(kind, feature)| (kind, Holder::Inline(Box::new(feature.clone()))))
        .unzip();
    let (program, elements) = build_element_program(features, &biome_registry(&[BIOME])?, 0);
    let covered: BTreeSet<&str> = kinds
        .into_iter()
        .zip(elements)
        .filter(|&(_, element)| element_generator(&program, element).is_some())
        .map(|(kind, _)| kind)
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
