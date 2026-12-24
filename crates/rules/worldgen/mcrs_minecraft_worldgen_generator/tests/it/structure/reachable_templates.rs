use super::super::fault::Checked;
use super::super::fault::OrFault;
use super::structures::{frozen, preset};
use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_registries::Resolver;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, NoiseChunkGenerator};
use mcrs_minecraft_worldgen_feature::pool::PoolElement;
use mcrs_minecraft_worldgen_generator::structures::placed_structures;
use mcrs_minecraft_worldgen_generator::world_tables::{DimensionInputs, WorldTables};
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::{
    corpus_features, possible_biome_mask,
};
use mcrs_minecraft_worldgen_generator_fixtures::structures::{
    Corpus, corpus_registries, freeze_placed, template_files,
};
use mcrs_minecraft_worldgen_structure::frozen::{DimensionStructureTables, FrozenStructures};
use mcrs_minecraft_worldgen_structure::{PoolAlias, Structure};
use std::cell::RefCell;
use std::collections::BTreeSet;

#[derive(Debug, Default, PartialEq)]
struct Tables {
    pools: BTreeSet<ResourceLocationBuf>,
    templates: BTreeSet<ResourceLocationBuf>,
}

impl Tables {
    fn of(frozen: &FrozenStructures) -> Self {
        Self {
            pools: frozen.pool_ids.keys().cloned().collect(),
            templates: frozen.template_ids.keys().cloned().collect(),
        }
    }

    fn nameable(corpus: &Corpus, dimensions: &[FixedBitSet]) -> Checked<Self> {
        let every = frozen();
        let mut tables = Self::default();
        let mut pending = Vec::new();
        for set in corpus.sets.values() {
            for entry in &set.structures {
                let id = every
                    .structure_ids
                    .get(&entry.structure)
                    .or_fault(&entry.structure)?;
                let biomes = &every.structure(*id).or_fault(&entry.structure)?.biomes;
                if dimensions
                    .iter()
                    .all(|dimension| biomes.is_disjoint(dimension))
                {
                    continue;
                }
                let structure = corpus
                    .structures
                    .get(&entry.structure)
                    .or_fault(&entry.structure)?;
                tables
                    .templates
                    .extend(structure.templates().iter().map(|name| name.to_buf()));
                if let Structure::Jigsaw { jigsaw, .. } = structure {
                    pending.push(jigsaw.start_pool.clone());
                    alias_targets(&jigsaw.pool_aliases, &mut pending);
                }
            }
        }
        while let Some(id) = pending.pop() {
            let Some(pool) = corpus.pools.get(&id) else {
                continue;
            };
            if !tables.pools.insert(id) {
                continue;
            }
            pending.push(pool.fallback.clone());
            let mut elements: Vec<&PoolElement> =
                pool.elements.iter().map(|entry| &entry.element).collect();
            while let Some(element) = elements.pop() {
                match element {
                    PoolElement::Single(single) | PoolElement::LegacySingle(single) => {
                        let id = every
                            .template_ids
                            .get(&single.location)
                            .or_fault(&single.location)?;
                        let manifest = every
                            .manifests
                            .get(usize::try_from(id.0)?)
                            .or_fault(&single.location)?;
                        pending.extend(
                            manifest
                                .jigsaws
                                .iter()
                                .flatten()
                                .map(|jigsaw| jigsaw.pool.clone()),
                        );
                        tables.templates.insert(single.location.clone());
                    }
                    PoolElement::List { elements: list, .. } => elements.extend(list),
                    PoolElement::Feature { .. } | PoolElement::Empty {} => {}
                }
            }
        }
        Ok(tables)
    }
}

fn alias_targets(aliases: &[PoolAlias], targets: &mut Vec<ResourceLocationBuf>) {
    for alias in aliases {
        match alias {
            PoolAlias::Direct { target, .. } => targets.push(target.clone()),
            PoolAlias::Random { targets: any, .. } => {
                targets.extend(any.0.iter().map(|target| target.data.clone()));
            }
            PoolAlias::RandomGroup { groups } => {
                for group in &groups.0 {
                    alias_targets(&group.data, targets);
                }
            }
        }
    }
}

#[test]
fn a_dimension_freezes_the_pools_and_the_templates_its_structures_can_name() -> Checked {
    let corpus = corpus_registries();
    let overworld = possible_biome_mask(&preset("minecraft:overworld"));
    let nether = possible_biome_mask(&preset("minecraft:nether"));
    let end = possible_biome_mask(&BiomeSource::TheEnd);
    let tables = |dimensions: &[FixedBitSet]| -> Checked<Tables> {
        let placed = placed_structures(
            test_registries(),
            &corpus.sets,
            &corpus.structures,
            dimensions,
        )?;
        let asked = RefCell::new(Vec::new());
        let frozen = Tables::of(&freeze_placed(&corpus, &placed, &|names| {
            asked.borrow_mut().extend(names.iter().cloned());
            template_files(names)
        }));
        assert_eq!(frozen, Tables::nameable(&corpus, dimensions)?);
        let mut asked = asked.into_inner();
        asked.sort();
        let templates: Vec<_> = frozen.templates.iter().cloned().collect();
        assert_eq!(asked, templates);
        Ok(frozen)
    };
    let all = tables(&[overworld, nether.clone(), end.clone()])?;
    let alone = tables(std::slice::from_ref(&nether))?;
    tables(&[nether, end])?;
    assert_eq!(tables(&[])?, Tables::default());
    assert!(!alone.templates.is_empty());
    assert!(alone.templates.is_subset(&all.templates) && alone.templates != all.templates);
    Ok(())
}

#[test]
fn a_world_without_structures_reads_only_the_templates_of_its_features() -> Checked {
    let sources = [
        preset("minecraft:overworld"),
        preset("minecraft:nether"),
        BiomeSource::TheEnd,
    ];
    let settings = test_registries().id(&"minecraft:overworld".parse()?)?;
    let generators = sources.map(|biome_source| {
        ChunkGenerator::Noise(NoiseChunkGenerator {
            biome_source,
            settings,
        })
    });
    let name = ResourceLocationBuf::read("example:any")?;
    let dimensions = generators.each_ref().map(|generator| DimensionInputs {
        name: &name,
        generator,
        structures: DimensionStructureTables::default(),
        min_y: 0,
        section_count: 16,
    });
    let asked = RefCell::new(Vec::new());
    WorldTables::build(test_registries(), &dimensions, &|names| {
        asked.borrow_mut().extend(names.iter().cloned());
        template_files(names)
    })?;
    let features: Vec<_> = corpus_features().templates.keys().cloned().collect();
    assert_eq!(asked.into_inner(), features);
    Ok(())
}
