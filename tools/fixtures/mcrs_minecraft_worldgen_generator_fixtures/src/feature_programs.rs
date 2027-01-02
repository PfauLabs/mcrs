use crate::fill_contexts::TEMPERATE;
use crate::fill_contexts::parameter_lists;
use crate::fill_contexts::world_states;
use mcrs_minecraft_registry_fixtures::biome_id;
use mcrs_minecraft_registry_fixtures::biomes_of;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus_biomes;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use mcrs_minecraft_registries::Registries;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;

use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_worldgen_feature::compile::{FeatureSteps, LoadedFeatures};
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_fixtures::registry;
use mcrs_minecraft_worldgen_generator::feature_program::CompiledElement;
use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;
use mcrs_minecraft_worldgen_generator::features::FeatureTables;
use mcrs_minecraft_worldgen_generator::generator::Generator;
use mcrs_minecraft_worldgen_structure::frozen::{
    ElementId, FrozenElement, FrozenStructure, FrozenStructures, FrozenStructuresBuilder,
    StructureId, StructureKind,
};
use mcrs_minecraft_worldgen_structure::spawn_condition::VariantTables;
use mcrs_minecraft_worldgen_structure::{Structure, TerrainAdaptation};

pub fn for_each_feature(feature: &Feature, f: &mut dyn FnMut(&Feature)) {
    f(feature);
    feature.visit_placed_features(&mut |holder| {
        if let Holder::Inline(placed) = holder
            && let Holder::Inline(inner) = &placed.feature
        {
            for_each_feature(inner, f);
        }
    });
}

pub fn corpus_features() -> &'static LoadedFeatures {
    static CORPUS: LazyLock<LoadedFeatures> = LazyLock::new(|| {
        let features: BTreeMap<ResourceLocationBuf, Feature> = registry("feature");
        let placed_features: BTreeMap<ResourceLocationBuf, PlacedFeature> =
            registry("placed_feature");
        let mut templates = BTreeMap::new();
        for feature in features.values() {
            for_each_feature(feature, &mut |node| {
                for id in node.templates() {
                    templates.entry(id.clone()).or_insert_with(|| {
                        crate::structures::template_file(id)
                            .unwrap_or_else(|| panic!("{id}: the template is not shipped"))
                    });
                }
            });
        }
        LoadedFeatures {
            features,
            placed_features,
            templates,
            processor_lists: registry("processor_list"),
            block_state_providers: registry("block_state_provider"),
            placed_feature_tags: placed_feature_tags(),
        }
    });
    &CORPUS
}

fn placed_feature_tags() -> BTreeMap<ResourceLocationBuf, Vec<ResourceLocationBuf>> {
    use mcrs_minecraft_resource_id::Namer;

    let registries = test_registries();
    let tags = registries
        .tags::<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>()
        .expect("the loaded registries hold the placed feature tags");
    tags.iter()
        .map(|(tag, name)| {
            let members = tags
                .members(tag)
                .filter_map(|id| Namer::name(registries, id).cloned())
                .collect();
            (name.clone(), members)
        })
        .collect()
}

pub fn one_step(entries: Vec<Arc<CompiledPlacedFeature>>, biome: &str) -> FeatureTables {
    let mut carried = FixedBitSet::with_capacity(entries.len());
    carried.insert_range(..);
    FeatureTables {
        features: FeatureSteps {
            token: vec![(0..entries.len()).collect()],
            steps: vec![entries],
            per_biome: vec![vec![carried]],
        },
        biome_order: vec![ResourceLocationBuf::read(biome).unwrap()],
        climate: BTreeMap::from([(ResourceLocationBuf::read(biome).unwrap(), TEMPERATE)]),
    }
}

pub fn build_program(
    tables: &FeatureTables,
    corpus: &LoadedFeatures,
    registries: &Registries,
    seed: i64,
) -> FeatureProgram {
    build_program_with(tables, corpus, registries, seed, None)
}

pub fn build_program_with(
    tables: &FeatureTables,
    corpus: &LoadedFeatures,
    registries: &Registries,
    seed: i64,
    structures: Option<&FrozenStructures>,
) -> FeatureProgram {
    try_build_program(tables, corpus, registries, seed, structures)
        .unwrap_or_else(|error| panic!("the feature program does not resolve: {error}"))
}

pub fn try_build_program(
    tables: &FeatureTables,
    corpus: &LoadedFeatures,
    registries: &Registries,
    seed: i64,
    structures: Option<&FrozenStructures>,
) -> Result<FeatureProgram, mcrs_minecraft_worldgen_feature::compile::FeatureCompileError> {
    let placed: Vec<StructureId> = structures.map_or_else(Vec::new, |frozen| {
        (0..=u16::MAX)
            .take(frozen.structures().len())
            .map(StructureId)
            .collect()
    });
    let mut tables = tables.clone();
    for (_, name, _) in biomes_of(registries).unwrap().iter() {
        tables.climate.entry(name.clone()).or_insert(TEMPERATE);
    }
    FeatureProgram::build(
        &tables,
        corpus,
        &blocks().0,
        registries,
        seed,
        structures.map(|frozen| (frozen, placed.as_slice())),
        world_states(),
    )
}

pub fn build_element_program(
    features: Vec<Holder<Feature>>,
    registries: &Registries,
    seed: i64,
) -> (FeatureProgram, Vec<ElementId>) {
    let structures: BTreeMap<ResourceLocationBuf, Structure> = registry("structure");
    let id = ResourceLocationBuf::read("minecraft:village_plains").unwrap();
    let Some(Structure::Jigsaw { jigsaw, .. }) = structures.get(&id) else {
        panic!("{id} is not a jigsaw structure");
    };
    let mut frozen = FrozenStructuresBuilder::default();
    let elements: Vec<ElementId> = features
        .into_iter()
        .map(|feature| {
            let placed = PlacedFeature {
                feature,
                placement: Vec::new(),
            };
            frozen
                .add_element(FrozenElement::Feature {
                    feature: Holder::Inline(Box::new(placed)),
                    projection: Projection::Rigid,
                })
                .unwrap()
        })
        .collect();
    let start_pool = frozen.declare_pool(&jigsaw.start_pool).unwrap();
    frozen.fill_pool(start_pool, start_pool, elements.clone(), 0);
    frozen
        .add_structure(FrozenStructure {
            id,
            step: DecorationStep::SurfaceStructures,
            step_index: 0,
            adaptation: TerrainAdaptation::None,
            biomes: Arc::default(),
            kind: StructureKind::Jigsaw {
                start_pool,
                config: jigsaw.clone(),
            },
        })
        .unwrap();
    let biomes = biomes_of(registries).unwrap();
    let (_, biome, _) = biomes.iter().next().unwrap();
    let program = build_program_with(
        &one_step(Vec::new(), biome.as_str()),
        corpus_features(),
        registries,
        seed,
        Some(&frozen.build(VariantTables::default())),
    );
    (program, elements)
}

pub fn element_generator(program: &FeatureProgram, id: ElementId) -> Option<&Generator> {
    match program.element(id)? {
        CompiledElement::Feature(nested) => nested.generator.as_ref(),
        _ => None,
    }
}

pub fn possible_biome_mask(source: &mcrs_minecraft_biome::source::BiomeSource) -> FixedBitSet {
    let registries = test_registries();
    let mut mask = FixedBitSet::with_capacity(corpus_biomes().unwrap().values().len());
    for name in mcrs_minecraft_worldgen_generator::features::possible_biomes(
        source,
        registries,
        parameter_lists(),
    )
    .unwrap()
    {
        mask.insert(biome_id(registries, name.as_str()).unwrap().index());
    }
    mask
}

pub fn beta_populate_program(registries: &Registries, seed: i64) -> FeatureProgram {
    let id = ResourceLocationBuf::read("minecraft:beta_populate").unwrap();
    let entry = Arc::new(CompiledPlacedFeature {
        placed: corpus_features().placed_features[&id].clone(),
        id: Some(id),
    });
    let mut carried = FixedBitSet::with_capacity(1);
    carried.insert(0);
    let biome_order: Vec<ResourceLocationBuf> = biomes_of(registries)
        .unwrap()
        .iter()
        .map(|(_, name, _)| name.clone())
        .collect();
    let tables = FeatureTables {
        features: FeatureSteps {
            token: vec![vec![0]],
            steps: vec![vec![entry]],
            per_biome: vec![vec![carried]; biome_order.len()],
        },
        biome_order,
        climate: BTreeMap::new(),
    };
    build_program(&tables, corpus_features(), registries, seed)
}

pub fn block_state_of(
    name: &str,
    properties: &[(&str, &str)],
) -> mcrs_minecraft_block_predicate::block_state::BlockState {
    properties.iter().fold(
        mcrs_minecraft_block_predicate::block_state::BlockState::minecraft(name).unwrap(),
        |state, (property, value)| state.with(property, value),
    )
}
