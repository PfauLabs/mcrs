use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker};
use std::collections::HashMap;
use std::sync::Arc;

use mcrs_minecraft_biome::climate::ParameterList;
use mcrs_minecraft_biome::overworld_preset::{nether_parameter_list, overworld_parameter_list};
use mcrs_minecraft_biome::parameter_list::Preset;
use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_worldgen_carver::mask::CarvingMask;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_voxel::ColumnPos;

use super::carving_regions::planned_mask;
use crate::fault::Checked;
use crate::fault::Fault;
use crate::fault::OrFault;
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::corpus_state_of;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
use mcrs_minecraft_worldgen_corpus_fixtures::support::carvers_of;
use mcrs_minecraft_worldgen_generator_fixtures::column_plans::plan_alone;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::DimensionContext;
use mcrs_minecraft_worldgen_generator_fixtures::surface::fill_context;
use mcrs_minecraft_worldgen_seed_map::extent;
use mcrs_minecraft_worldgen_terrain::GenerationPlanner;
use mcrs_minecraft_worldgen_terrain::{CarverBiomeTable, ModernCarverBlockIds};
use mcrs_minecraft_worldgen_terrain::{ColumnGenerator, fill_pooled};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x100_0000_01b3;

fn mix(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(FNV_PRIME)
}

fn mask_digest(mask: &CarvingMask) -> u64 {
    let mut hash = mix(
        mix(FNV_OFFSET, u64::from(mask.min_y() as u32)),
        u64::from(mask.max_y() as u32),
    );
    mask.visit(|x, z, bottom, top| {
        for value in [x, z, bottom, top] {
            hash = mix(hash, u64::from(value as u32));
        }
    });
    hash
}

#[derive(Clone, Copy)]
enum Dimension {
    Overworld,
    Nether,
}

impl Dimension {
    fn settings(self) -> &'static str {
        match self {
            Dimension::Overworld => "overworld",
            Dimension::Nether => "nether",
        }
    }

    fn preset(self) -> Preset {
        match self {
            Dimension::Overworld => Preset::Overworld,
            Dimension::Nether => Preset::Nether,
        }
    }

    fn biomes(self) -> &'static ParameterList<mcrs_minecraft_resource::ResourceLocation<'static>> {
        match self {
            Dimension::Overworld => overworld_parameter_list(),
            Dimension::Nether => nether_parameter_list(),
        }
    }
}

fn world(dimension: Dimension, seed: u64) -> Checked<(NoiseRouter, CarverBiomeTable)> {
    let router = build_settings_router(dimension.settings(), seed)?.router;
    let list = dimension.preset().parameter_list();
    for &biome in list.values() {
        carvers_of(biome)?;
    }
    let table = CarverBiomeTable::from_climate(list, |biome| carvers_of(biome).unwrap_or_default());
    Ok((router, table))
}

fn square(x: std::ops::Range<i32>, z: std::ops::Range<i32>) -> Vec<(i32, i32)> {
    x.flat_map(|x| z.clone().map(move |z| (x, z))).collect()
}

fn assert_pinned<T: PartialEq + std::fmt::Debug>(got: Vec<(String, T)>, pinned: &[T]) {
    assert_eq!(got.len(), pinned.len(), "the number of pinned sets");
    let moved: Vec<String> = got
        .iter()
        .zip(pinned)
        .filter(|((_, got), pinned)| got != *pinned)
        .map(|((label, got), pinned)| format!("{label}: pinned {pinned:?}, now {got:?}"))
        .collect();
    assert!(moved.is_empty(), "{}", moved.join("\n"));
}

struct MaskSet {
    dimension: Dimension,
    seed: u64,
    columns: Vec<(i32, i32)>,
}

impl MaskSet {
    fn label(&self) -> Checked<String> {
        let (Some(first), Some(last)) = (self.columns.first(), self.columns.last()) else {
            return Err(Fault::new("a mask set holds columns"));
        };
        Ok(format!(
            "{} seed {} columns {first:?}..{last:?}",
            self.dimension.settings(),
            self.seed
        ))
    }
}

fn mask_sets() -> Vec<MaskSet> {
    let overworld = |seed, columns| MaskSet {
        dimension: Dimension::Overworld,
        seed,
        columns,
    };
    vec![
        overworld(12345, square(0..8, 0..8)),
        overworld(12345, square(-8..0, -8..0)),
        overworld(12345, square(-8..0, 0..8)),
        overworld(12345, square(8..16, -12..-4)),
        overworld(845, square(-4..4, -4..4)),
        MaskSet {
            dimension: Dimension::Nether,
            seed: 12345,
            columns: square(-4..4, -4..4),
        },
    ]
}

const MASK_DIGESTS: [u64; 6] = [
    12183299809201213350,
    11230498476353398081,
    16394469500140620552,
    5132566234595688373,
    1545640513992272029,
    17836901075532815685,
];

fn assert_masks_are_pinned(sets: &[MaskSet], pinned: &[u64]) -> Checked {
    let digests: Checked<Vec<_>> = sets
        .iter()
        .map(|set| {
            let (router, table) = world(set.dimension, set.seed)?;
            let height = extent(&router);
            let mut planner = GenerationPlanner::default();
            let mut digest = FNV_OFFSET;
            for &column in &set.columns {
                let mask = planned_mask(&mut planner, &router, &table, height, column)?;
                digest = mix(digest, mask_digest(&mask));
            }
            Ok((set.label()?, digest))
        })
        .collect();
    assert_pinned(digests?, pinned);
    Ok(())
}

#[test]
fn the_per_column_mask_is_what_it_was() -> Checked {
    assert_masks_are_pinned(&mask_sets()[..1], &MASK_DIGESTS[..1])
}

fn biome_registry(dimension: Dimension) -> Checked<Registries> {
    let mut names: Vec<&str> = Vec::new();
    let texts: Vec<String> = (dimension.biomes().values())
        .map(ToString::to_string)
        .collect();
    let preset = texts.iter().map(String::as_str);
    let surface = [
        "minecraft:eroded_badlands",
        "minecraft:frozen_ocean",
        "minecraft:deep_frozen_ocean",
    ];
    for name in preset.chain(surface) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort_unstable();
    Ok(mcrs_minecraft_registry_fixtures::biome_registry(&names)?)
}

fn carving_context(dimension: Dimension, seed: u64) -> Checked<DimensionContext> {
    let registry = biome_registry(dimension)?;
    let (terrain, material) = mcrs_minecraft_worldgen_corpus_fixtures::support::material_router(
        dimension.settings(),
        seed,
        &registry,
    )?;
    let source = BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(
            dimension.preset().name(),
        ),
    ));
    let mut context = fill_context(terrain, material, registry, source);
    let (_, table) = world(dimension, seed)?;
    context.terrain.program.carvers = Some(Arc::new(table));
    let bedrock = corpus()
        .id_of("minecraft:bedrock")
        .or_fault("the corpus holds bedrock")?;
    if let ColumnGenerator::Modern { carver_blocks, .. } = &mut context.terrain.program.generator {
        *carver_blocks = ModernCarverBlockIds::resolve(corpus(), [bedrock]);
    }
    Ok(context)
}

fn block_key(keys: &mut HashMap<u16, u64>, state: VoxelId) -> Checked<u64> {
    if let Some(&key) = keys.get(&state.0) {
        return Ok(key);
    }
    let id = corpus_state_of(state).or_fault("a voxel of the column is a state of the corpus")?;
    let block = corpus()
        .owner(id)
        .or_fault("a state of the corpus has an owner")?;
    let name = block
        .identifier
        .as_str()
        .bytes()
        .fold(FNV_OFFSET, |hash, byte| mix(hash, u64::from(byte)));
    let key = mix(name, u64::from(id.number() - block.base_state_id.number()));
    keys.insert(state.0, key);
    Ok(key)
}

fn column_digest(
    context: &DimensionContext,
    column: (i32, i32),
    keys: &mut HashMap<u16, u64>,
    buffers: &mut FillWorker,
) -> Checked<u64> {
    let mut group = FillGroup::default();
    let mut blocks = ColumnBlocks::new(&[]);
    let col = ColumnPos::new(column.0, column.1);
    let snapshot = fill_pooled(
        &context.terrain,
        context.structures.as_deref(),
        col,
        plan_alone(context, col),
        &mut group,
        &mut blocks,
        buffers,
    )
    .or_fault("the dimension has a noise router")?;
    let mut hash = FNV_OFFSET;
    let mut fault = None;
    for (index, section) in snapshot.sections.iter().enumerate() {
        hash = mix(hash, index as u64);
        let Some((blocks, _)) = section else {
            hash = mix(hash, u64::MAX);
            continue;
        };
        blocks.0.for_each(|state| match block_key(keys, state) {
            Ok(key) => hash = mix(hash, key),
            Err(error) => fault = fault.take().or(Some(error)),
        });
    }
    match fault {
        Some(error) => Err(error),
        None => Ok(hash),
    }
}

struct ColumnSet {
    dimension: Dimension,
    seed: u64,
    surfaced: bool,
    columns: Vec<(i32, i32)>,
}

impl ColumnSet {
    fn label(&self) -> String {
        format!(
            "{} seed {} {} columns {:?}",
            self.dimension.settings(),
            self.seed,
            if self.surfaced {
                "surfaced"
            } else {
                "unsurfaced"
            },
            self.columns
        )
    }
}

fn column_sets() -> Vec<ColumnSet> {
    let set = |dimension, seed, surfaced, columns: &[(i32, i32)]| ColumnSet {
        dimension,
        seed,
        surfaced,
        columns: columns.to_vec(),
    };
    let land = [
        (8, -8),
        (12, -6),
        (-20, -24),
        (-18, -24),
        (15, -24),
        (18, -12),
    ];
    let ocean = [(0, 0), (-1, 0), (0, -1), (-1, -1), (4, 4), (-8, 8)];
    let nether = [(0, 0), (-1, -1), (1, -2), (-3, 2), (8, -8), (-20, -24)];
    vec![
        set(Dimension::Overworld, 12345, true, &land),
        set(Dimension::Overworld, 12345, false, &land[..3]),
        set(Dimension::Overworld, 845, true, &ocean),
        set(Dimension::Overworld, 845, false, &ocean[..3]),
        set(Dimension::Nether, 12345, true, &nether),
        set(Dimension::Nether, 12345, false, &nether[..3]),
    ]
}

const COLUMN_DIGESTS: [u64; 6] = [
    17617883404800145981,
    1624805763646232669,
    17481713535027520269,
    15624454957044676763,
    9191105234893699405,
    11861930964516073630,
];

fn assert_columns_are_pinned(sets: &[ColumnSet], pinned: &[u64]) -> Checked {
    let mut keys = HashMap::new();
    let digests: Checked<Vec<_>> = sets
        .iter()
        .map(|set| {
            let mut context = carving_context(set.dimension, set.seed)?;
            if !set.surfaced {
                context.terrain.material = None;
            }
            let mut digest = FNV_OFFSET;
            let mut buffers = FillWorker::default();
            for &column in &set.columns {
                digest = mix(
                    digest,
                    column_digest(&context, column, &mut keys, &mut buffers)?,
                );
            }
            Ok((set.label(), digest))
        })
        .collect();
    assert_pinned(digests?, pinned);
    Ok(())
}

#[test]
fn the_carved_column_is_what_it_was() -> Checked {
    assert_columns_are_pinned(&column_sets()[..2], &COLUMN_DIGESTS[..2])
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_per_column_mask_of_every_other_set_is_what_it_was() -> Checked {
        assert_masks_are_pinned(&mask_sets()[1..], &MASK_DIGESTS[1..])
    }

    #[test]
    fn the_carved_ocean_and_nether_columns_are_what_they_were() -> Checked {
        assert_columns_are_pinned(&column_sets()[2..], &COLUMN_DIGESTS[2..])
    }
}
