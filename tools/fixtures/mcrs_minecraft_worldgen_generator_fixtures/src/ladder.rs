use crate::corpus_ores::one_biome_registry;
use crate::corpus_ores::ore_program;
use crate::corpus_ores::ore_tables;

use crate::feature_programs::build_program_with;
use crate::feature_programs::corpus_features;
use crate::feature_programs::one_step;
use mcrs_minecraft_registry_fixtures::biome_id;
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus_biomes;
use mcrs_minecraft_registry_fixtures::corpus_climate;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;

use mcrs_minecraft_worldgen_terrain::ModernCarverBlockIds;

use crate::fill_contexts::DimensionContext;
use mcrs_minecraft_worldgen_terrain::{
    ColumnGenerator, ColumnProgram, TerrainContext, dimension_y_sections,
};

use mcrs_minecraft_worldgen_staging::SectionData;

use mcrs_minecraft_worldgen_seed_map::{IndexInputs, StructureIndex};

use mcrs_minecraft_worldgen_generator::structures::live_sets;

use crate::structures::frozen_shared;

use crate::fill_contexts::column_biomes;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{BetaCaveBlockIds, SurfaceStates};

use fixedbitset::FixedBitSet;

use glam::IVec3;

use mcrs_minecraft_chunk::VoxelId;

use mcrs_minecraft_heightmap::heightmap_predicates;

use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;

use mcrs_voxel::ColumnPos;

use std::collections::BTreeMap;

use std::sync::Arc;

pub type Column = Vec<Vec<VoxelId>>;

pub type Region = BTreeMap<ColumnPos, Column>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumer {
    BetaOre,
    ModernOre,
    Tree,
    Corpus,
    Structure {
        id: &'static str,
        biome: &'static str,
    },
}

const TREE_BIOME: &str = "minecraft:forest";

const TREE_FEATURE: &str = "minecraft:trees_birch_and_oak_leaf_litter";

const TREE_SEED: u64 = 4242;

const CORPUS_BIOME: &str = "minecraft:plains";

const CORPUS_SEED: u64 = 0xC0FFEE;

const STRUCTURE_SEED: u64 = 0x51A6E;

pub struct Dimension {
    pub ctx: DimensionContext,
    pub centre: ColumnPos,
}

pub fn structure_dimension(structure: &str, biome_id: &str) -> Dimension {
    let frozen = frozen_shared();
    let seed = STRUCTURE_SEED;
    let (mut ctx, _) = crate::trees::dimension_with(
        biome_id,
        |registry| {
            build_program_with(
                &one_step(vec![], biome_id),
                corpus_features(),
                registry,
                seed as i64,
                Some(frozen),
            )
        },
        seed,
    );
    let biome = self::biome_id(test_registries(), biome_id).unwrap();
    let mut mask = FixedBitSet::with_capacity(corpus_biomes().unwrap().len());
    mask.insert(biome.index());
    let tables = DimensionStructureTables {
        frozen: Arc::clone(frozen),
        live: live_sets(frozen, &mask).expect("every set names a frozen structure"),
    };
    let tables = Arc::new(tables);
    let index = StructureIndex::new(IndexInputs {
        tables: Arc::clone(&tables),
        seed: seed as i64,
        terrain: Arc::clone(&ctx.terrain.terrain),
        biomes: ColumnBiomes::Fixed(biome.narrow().unwrap()),
        predicates: ctx.terrain.predicates.clone(),
        world: Arc::clone(
            &ctx.decoration
                .features
                .as_ref()
                .expect("the dimension has a program")
                .world,
        ),
        climate: Arc::clone(corpus_climate().unwrap()),
        accessor_min_y: -64,
        accessor_height: 384,
    })
    .expect("the corpus places no set at the origin");
    let wanted = frozen.structure_ids[&ResourceLocationBuf::read(structure).unwrap()];
    let (pos, _) = index
        .locate(IVec3::ZERO, &[wanted])
        .unwrap_or_else(|| panic!("no {structure} within the search radius"));
    let centre = ColumnPos::new(pos.x >> 4, pos.z >> 4);
    assert!(
        !index.starts_reaching(centre).is_empty(),
        "{structure} at {centre:?} does not reach its own column"
    );
    ctx.structures = Some(Arc::new(index));
    ctx.decoration.structures = Some(tables);
    Dimension { ctx, centre }
}

fn feature_dimension(ctx: DimensionContext) -> Dimension {
    Dimension {
        ctx,
        centre: ColumnPos::new(0, 0),
    }
}

pub fn fill_context(consumer: Consumer) -> Dimension {
    let (source, registry, tables) = match consumer {
        Consumer::Structure { id, biome } => return structure_dimension(id, biome),
        Consumer::Tree => {
            let (ctx, _) = crate::trees::tree_dimension(TREE_BIOME, TREE_FEATURE, TREE_SEED);
            return feature_dimension(ctx);
        }
        Consumer::Corpus => {
            let tables = Arc::new(crate::corpus_generators::every_placed_feature());
            let (ctx, _) = crate::trees::dimension_over(CORPUS_BIOME, tables, CORPUS_SEED);
            return feature_dimension(ctx);
        }
        Consumer::BetaOre => {
            let (source, registry) =
                mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source()
                    .unwrap();
            (Some(Arc::new(source)), registry, None)
        }
        Consumer::ModernOre => {
            let (tables, _) = ore_tables();
            (None, one_biome_registry(), Some(Arc::new(tables)))
        }
    };
    let terrain = Arc::new(build_beta_router().unwrap());
    let y_sections = dimension_y_sections(&terrain.router, -64, 24);
    let (program, features) = match consumer {
        Consumer::BetaOre => (
            ColumnProgram {
                generator: ColumnGenerator::Beta {
                    ids: BetaCaveBlockIds::resolve(&blocks().0),
                    lookup: match source.as_deref() {
                        Some(mcrs_minecraft_biome::source::BiomeSource::Beta {
                            lookup, ..
                        }) => Arc::clone(lookup),
                        _ => panic!("the Beta consumer has a Beta biome source"),
                    },
                },
                biomes: column_biomes(source.as_deref().expect("the Beta consumer has a source")),
                carvers: source
                    .as_deref()
                    .map(|source| Arc::new(crate::fill_contexts::beta_carver_table(source))),
            },
            Some(Arc::new(crate::feature_programs::beta_populate_program(
                &registry,
                terrain.router.world_seed as i64,
            ))),
        ),
        _ => (
            ColumnProgram {
                generator: ColumnGenerator::Modern {
                    surface: Some((
                        crate::fill_contexts::surface_ids_over(&registry),
                        SurfaceStates::new(&blocks().0),
                    )),
                    carver_blocks: ModernCarverBlockIds::resolve(
                        &blocks().0,
                        block_tags().unwrap().members(
                            block_tags()
                                .unwrap()
                                .id(mcrs_minecraft_block_key::block_tag_keys::UNCARVABLE)
                                .expect("the corpus holds the uncarvable tag"),
                        ),
                    ),
                },
                biomes: crate::corpus_ores::ore_biomes(),
                carvers: None,
            },
            tables.as_ref().map(|tables| Arc::new(ore_program(tables))),
        ),
    };
    let decoration = crate::fill_contexts::feature_decoration(&terrain, features);
    let ctx = DimensionContext {
        terrain: TerrainContext {
            blocks: blocks().0.clone(),
            predicates: heightmap_predicates(blocks(), block_tags().unwrap()),
            program,
            terrain,
            material: None,
            y_sections: y_sections.clone(),
        },
        structures: None,
        decoration,
    };
    Dimension {
        ctx,
        centre: ColumnPos::new(0, 0),
    }
}

pub fn decode(sections: &[Option<SectionData>]) -> Column {
    sections
        .iter()
        .map(|section| {
            let mut cells = vec![VoxelId::default(); ColumnBlocks::SECTION_VOLUME];
            if let Some((palette, _)) = section {
                for (index, cell) in cells.iter_mut().enumerate() {
                    *cell = palette
                        .get_cell(index & 15, index >> 8, (index >> 4) & 15)
                        .unwrap();
                }
            }
            cells
        })
        .collect()
}

pub fn region_columns(radius: i32) -> Vec<ColumnPos> {
    (-radius..=radius)
        .flat_map(|x| (-radius..=radius).map(move |z| ColumnPos::new(x, z)))
        .collect()
}
