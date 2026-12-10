use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_worldgen_feature::compile::LoadedFeatures;
use mcrs_minecraft_worldgen_generator::DecorationScratch;
use std::sync::Arc;

use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_registries::{KeySet, Registries};
use mcrs_minecraft_worldgen_feature::compile::{CompiledPlacedFeature, FeatureSteps};
use mcrs_minecraft_worldgen_feature::placement::PlacementModifier;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature};
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;
use mcrs_minecraft_worldgen_generator::features::FeatureTables;
use mcrs_minecraft_worldgen_generator::stages::{ColumnRegion, FillContext, dimension_y_sections};
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_staging::RegionSnapshots;

use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_worldgen_corpus_fixtures::support::biome_registry;
use mcrs_minecraft_worldgen_corpus_fixtures::support::blocks;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::TEMPERATE;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::block_state_of;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::build_program;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::one_step;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::try_build_program;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::region_of;

const ORE: &str = r#"{
  "type": "minecraft:ore",
  "size": 9,
  "discard_chance_on_air_exposure": 0.0,
  "targets": [
    {
      "state": "minecraft:coal_ore",
      "target": { "predicate_type": "minecraft:block_match", "block": "minecraft:stone" }
    }
  ]
}"#;

const PLACEMENT: &str = r#"[
  { "type": "minecraft:count", "count": 20 },
  { "type": "minecraft:in_square" },
  { "type": "minecraft:height_range", "height": {
      "type": "minecraft:uniform",
      "min_inclusive": { "absolute": 8 },
      "max_inclusive": { "absolute": 60 } } },
  { "type": "minecraft:biome" }
]"#;

const BIOME: &str = "minecraft:plains";

fn tables() -> FeatureTables {
    tables_of(ORE, PLACEMENT)
}

fn tables_of(feature_json: &str, placement_json: &str) -> FeatureTables {
    let feature: Feature = serde_json::from_str(feature_json).expect("the feature parses");
    let placement: Vec<PlacementModifier> =
        serde_json::from_str(placement_json).expect("the placement parses");
    one_step(vec![test_entry(feature, placement)], BIOME)
}

fn test_entry(feature: Feature, placement: Vec<PlacementModifier>) -> Arc<CompiledPlacedFeature> {
    Arc::new(CompiledPlacedFeature {
        id: Some(ResourceLocationBuf::read("minecraft:ore_coal_test").unwrap()),
        placed: PlacedFeature {
            feature: Holder::Inline(Box::new(feature)),
            placement,
        },
    })
}

fn program_of(tables: &FeatureTables, registry: &Registries) -> FeatureProgram {
    build_program(tables, &LoadedFeatures::default(), registry, 0)
}

fn stone() -> VoxelId {
    VoxelId::from(
        blocks()
            .0
            .default_state("minecraft:stone")
            .unwrap()
            .number(),
    )
}

fn coal_ore() -> VoxelId {
    VoxelId::from(
        blocks()
            .0
            .default_state("minecraft:coal_ore")
            .unwrap()
            .number(),
    )
}

fn region(center: ColumnPos, y_sections: &Arc<[i32]>) -> RegionSnapshots {
    region_of(center, |col| {
        flat_snapshot(col, y_sections, |_| Some(stone()), Some(100))
    })
}

fn run(center: ColumnPos) -> Vec<(ColumnPos, Vec<(u32, VoxelId)>)> {
    run_tables(tables(), center)
}

fn run_tables(tables: FeatureTables, center: ColumnPos) -> Vec<(ColumnPos, Vec<(u32, VoxelId)>)> {
    let terrain = Arc::new(build_beta_router().unwrap());
    let y_sections = dimension_y_sections(&terrain.router, -64, 24);
    let registry = biome_registry(&[BIOME]).unwrap();
    let program = Arc::new(program_of(&tables, &registry));
    let ctx = FillContext {
        program: mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::modern_program(Some(
            Arc::clone(&program),
        )),
        world: Some(Arc::clone(
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
        )),
        ..bare_fill_context(terrain)
    };

    let snapshots = region(center, &y_sections);
    let mut column = ColumnBlocks::from_sections(&snapshots[4].sections, &y_sections);
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut column,
        &ctx,
        &program,
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
        &mut cubes,
    );
    region.run(0, &[], &mut DecorationScratch::default());
    region
        .finish()
        .into_iter()
        .map(|(col, delta)| (col, delta.writes))
        .collect()
}

#[test]
fn a_modern_run_places_the_ore_the_window_biome_carries() {
    let deltas = run(ColumnPos::new(3, -5));
    let written: usize = deltas.iter().map(|(_, writes)| writes.len()).sum();
    assert_eq!(written, 128, "the twenty veins of this column");
    assert!(
        deltas.len() > 1,
        "a vein seeded at the border reaches the neighbour"
    );
    let ore = coal_ore();
    for (col, writes) in &deltas {
        for (cell, state) in writes {
            assert_eq!(*state, ore, "{col:?} took a block that is not the ore");
            assert!(*cell < 24 * ColumnBlocks::SECTION_VOLUME as u32);
        }
    }
}

#[test]
fn a_biome_the_source_cannot_answer_with_carries_no_features() {
    let registry = biome_registry(&[BIOME]).unwrap();
    let program = program_of(&tables(), &registry);
    assert!(program.slot_of(0).is_some());
    assert!(program.slot_of(1).is_none());
    assert!(
        program
            .present(&[])
            .iter()
            .all(fixedbitset::FixedBitSet::is_clear)
    );
    assert!(!program.present(&[0])[0].is_clear());
}

#[test]
fn a_missing_name_fails_the_build_and_an_unsupported_shape_only_skips() {
    let registry = biome_registry(&[BIOME]).unwrap();
    let selecting = tables_of(
        r#"{ "type": "minecraft:random_selector", "features": [],
             "default": "test:absent" }"#,
        "[]",
    );
    let error = try_build_program(&selecting, &LoadedFeatures::default(), &registry, 0, None)
        .err()
        .expect("a missing name fails the build")
        .to_string();
    assert_eq!(
        error,
        "minecraft:ore_coal_test: unknown placed feature: test:absent"
    );

    let surviving_stone = tables_of(
        ORE,
        r#"[{ "type": "minecraft:block_predicate_filter",
              "predicate": { "type": "minecraft:would_survive",
                             "state": "minecraft:stone" } }]"#,
    );
    let program = program_of(&surviving_stone, &registry);
    assert!(
        program.generator_at(0, 0).is_none(),
        "stone has no canSurvive rule to answer the filter with"
    );
    assert!(
        program.present(&[0])[0].contains(0),
        "the biome still carries it"
    );
}

#[test]
fn a_nested_feature_without_a_generator_still_spends_its_chain() {
    fn selector(nested_chain: &str) -> String {
        format!(
            r#"{{
  "type": "minecraft:random_selector",
  "features": [
    {{
      "chance": 0.5,
      "feature": {{
        "feature": {{ "type": "minecraft:no_op" }},
        "placement": {nested_chain}
      }}
    }}
  ],
  "default": {{ "feature": {ORE}, "placement": [] }}
}}"#
        )
    }

    let center = ColumnPos::new(6, -3);
    let chained = run_tables(
        tables_of(
            &selector(
                r#"[{ "type": "minecraft:count", "count": 8 }, { "type": "minecraft:in_square" }]"#,
            ),
            PLACEMENT,
        ),
        center,
    );
    let bare = run_tables(tables_of(&selector("[]"), PLACEMENT), center);

    assert!(
        !chained.is_empty() && !bare.is_empty(),
        "the selector placed nothing either way"
    );
    assert_ne!(
        chained, bare,
        "the nested chain spent no draws on the parent's source"
    );
}

#[test]
fn a_biome_carries_a_feature_it_names_at_any_step() {
    const OTHER: &str = "minecraft:desert";

    let registry = biome_registry(&[BIOME, OTHER]).unwrap();

    let shared = test_entry(
        serde_json::from_str::<Feature>(ORE).expect("the ore feature parses"),
        serde_json::from_str::<Vec<PlacementModifier>>(PLACEMENT).expect("the placement parses"),
    );
    let bits = |set: bool| {
        let mut bits = fixedbitset::FixedBitSet::with_capacity(1);
        if set {
            bits.insert(0);
        }
        bits
    };
    let tables = FeatureTables {
        features: FeatureSteps {
            steps: vec![vec![shared.clone()], vec![shared]],
            per_biome: vec![vec![bits(true), bits(false)], vec![bits(false), bits(true)]],
            token: vec![vec![0], vec![0]],
        },
        biome_order: vec![
            ResourceLocationBuf::read(BIOME).unwrap(),
            ResourceLocationBuf::read(OTHER).unwrap(),
        ],
        climate: [BIOME, OTHER]
            .into_iter()
            .map(|id| (ResourceLocationBuf::read(id).unwrap(), TEMPERATE))
            .collect(),
    };
    let program = program_of(&tables, &registry);
    let other = mcrs_minecraft_worldgen_corpus_fixtures::support::biome_id(&registry, OTHER)
        .unwrap()
        .number();

    assert!(
        program.carries(other, 0, 0),
        "the biome names this placed feature at step 1, so the filter passes at step 0 too"
    );
}

#[test]
fn the_empty_fluid_matches_every_state_that_holds_no_fluid() {
    use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, StateQuery};

    let registries = biome_registry(&[BIOME]).unwrap();
    let resolver = mcrs_minecraft_worldgen_generator::resolver::Resolver::new(
        &blocks().0,
        &registries,
        0,
        &[],
        &mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features()
            .block_state_providers,
    )
    .expect("the corpus resolves");
    let set = fluid_set("minecraft:empty");
    let mask = resolver
        .states(StateQuery::Fluids(
            &set,
            &mcrs_minecraft_block_predicate::state_properties::StatePropertiesPredicate::ANY,
        ))
        .expect("the empty fluid resolves");

    for name in ["minecraft:air", "minecraft:stone", "minecraft:short_grass"] {
        let state = blocks().0.default_state(name).unwrap();
        assert!(
            mask.contains(state.number() as usize),
            "{name} holds no fluid, so the empty fluid matches it"
        );
    }
    let water = blocks().0.default_state("minecraft:water").unwrap();
    assert!(
        !mask.contains(water.number() as usize),
        "water is not the empty fluid"
    );
}

#[test]
fn a_source_only_fluid_query_holds_sources_and_waterlogged_blocks() {
    use mcrs_minecraft_block_predicate::state_properties::StatePropertiesPredicate;
    use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, StateQuery};

    let registries = biome_registry(&[BIOME]).unwrap();
    let providers = std::collections::BTreeMap::new();
    let resolver = mcrs_minecraft_worldgen_generator::resolver::Resolver::new(
        &blocks().0,
        &registries,
        0,
        &[],
        &providers,
    )
    .expect("the corpus resolves");
    let resolver = &resolver;
    let sources: StatePropertiesPredicate = serde_json::from_str(r#"{"source": "true"}"#).unwrap();
    let mask = resolver
        .states(StateQuery::Fluids(&fluid_set("minecraft:water"), &sources))
        .expect("water resolves");
    for (name, properties, held) in [
        ("water", &[("level", "0")][..], true),
        ("oak_stairs", &[("waterlogged", "true")][..], true),
        ("water", &[("level", "1")][..], false),
        ("water", &[("level", "8")][..], false),
    ] {
        let state = resolver
            .resolve(&block_state_of(name, properties))
            .expect("a corpus block state");
        assert_eq!(
            mask.contains(usize::from(state.0)),
            held,
            "{name} {properties:?}"
        );
    }
}

fn fluid_set(name: &str) -> KeySet<Fluid> {
    KeySet::List(Box::new([ResourceKeyBuf::from_location(
        ResourceLocationBuf::read(name).unwrap(),
    )]))
}
