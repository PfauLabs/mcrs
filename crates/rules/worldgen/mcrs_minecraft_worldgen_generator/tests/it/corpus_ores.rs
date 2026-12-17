use crate::fault::Checked;
use crate::fault::Fault;
use crate::fault::OrFault;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_generator_fixtures::corpus_ores::ore_biomes;
use mcrs_minecraft_worldgen_generator_fixtures::corpus_ores::ore_program;
use mcrs_minecraft_worldgen_generator_fixtures::corpus_ores::ore_tables;
use mcrs_voxel::BlockPos;

use std::collections::BTreeMap;

use std::sync::Arc;

use mcrs_minecraft_chunk::VoxelId;

use mcrs_minecraft_worldgen_feature::placer::{
    ColumnDecoration, OreBuffers, PlacerBuffers, decorate,
};

use mcrs_minecraft_worldgen_underground_place::ore_modern::place_modern_ore;

use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_staging::ColumnBlocks;

use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;

use mcrs_minecraft_worldgen_generator::generator::{Generator, decoration_seed};
use mcrs_minecraft_worldgen_generator::structure_place::column_clip;

use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_staging::ColumnRegion;
use mcrs_minecraft_worldgen_terrain::dimension_layout;

use mcrs_minecraft_worldgen_staging::{FilledSnapshot, RegionSnapshots, region_column};

use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::fill_context_with;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot;

#[derive(Clone, Copy, Debug)]
enum Terrain {
    Overworld,
    Nether,
}

impl Terrain {
    fn settings(self) -> &'static str {
        match self {
            Terrain::Overworld => "overworld",
            Terrain::Nether => "nether",
        }
    }

    fn section(self, section_y: i32) -> Option<&'static str> {
        match self {
            Terrain::Overworld if section_y < 0 => Some("minecraft:deepslate"),
            Terrain::Overworld if section_y < 12 => Some("minecraft:stone"),
            Terrain::Nether if (0..8).contains(&section_y) => Some("minecraft:netherrack"),
            _ => None,
        }
    }

    fn top(self) -> i32 {
        match self {
            Terrain::Overworld => 192,
            Terrain::Nether => 128,
        }
    }
}

const FILLERS: [&str; 3] = [
    "minecraft:deepslate",
    "minecraft:stone",
    "minecraft:netherrack",
];

fn fillers() -> Checked<BTreeMap<&'static str, VoxelId>> {
    FILLERS
        .into_iter()
        .map(|name| {
            let state = blocks()
                .0
                .default_state(name)
                .or_fault(format!("corpus block {name}"))?;
            Ok((name, VoxelId::from(state.number())))
        })
        .collect()
}

fn snapshot(
    col: ColumnPos,
    layout: ColumnLayout,
    terrain: Terrain,
    fillers: &BTreeMap<&str, VoxelId>,
) -> FilledSnapshot {
    flat_snapshot(
        col,
        layout,
        |section_y| {
            terrain
                .section(section_y)
                .and_then(|name| fillers.get(name).copied())
        },
        Some(terrain.top()),
    )
}

fn veins_of(
    program: &FeatureProgram,
    named: &[String],
    ctx: &DimensionWorldgen,
    layout: ColumnLayout,
    col: ColumnPos,
    terrain: Terrain,
) -> Checked<(BTreeMap<String, usize>, usize)> {
    let fillers = fillers()?;
    let snapshots: RegionSnapshots = std::array::from_fn(|slot| {
        Arc::new(snapshot(
            region_column(col, slot),
            layout,
            terrain,
            &fillers,
        ))
    });
    let mut column = ColumnBlocks::from_sections(&snapshots[4].sections, layout);
    let mut region_writes = mcrs_minecraft_worldgen_staging::RegionWrites::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let inputs = ctx.terrain.region_inputs();
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut column,
        &inputs,
        ctx.decoration.survive_rules(),
        ctx.decoration.world_states(),
        &mut region_writes,
        &mut biome,
    );

    let noise = &ctx.terrain.terrain;
    let origin = BlockPos::new(col.x * 16, noise.router.noise.min_y, col.z * 16);
    let seed = decoration_seed(noise.router.world_seed as i64, origin.x, origin.z);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut unnamed: Option<usize> = None;
    let mut scratch = PlacerBuffers::default();
    let mut ore_scratch = OreBuffers::default();
    let mut present = Vec::new();
    program.present(&[0], &mut present);
    decorate(
        program.rows(&present, 0..1),
        |feature| &feature.nested.placement,
        |biome, step, index| program.carries(biome, step, index),
        &mut ColumnDecoration {
            volume: &mut region,
            states: mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
            origin,
            clip: column_clip(col, layout),
            seed,
        },
        &mut scratch,
        |(_, index), feature, site, at| {
            let Some(Generator::Ore(ore)) = &feature.nested.generator else {
                return false;
            };
            let placed = place_modern_ore(ore, site, at, &mut ore_scratch);
            if placed {
                match named.get(index) {
                    Some(feature) => *counts.entry(feature.clone()).or_default() += 1,
                    None => unnamed = Some(index),
                }
            }
            placed
        },
        |_, _, _| {},
    );

    let written = region
        .finish()
        .iter()
        .map(|(_, delta)| delta.writes.len())
        .sum();
    if let Some(index) = unnamed {
        return Err(Fault::new(format!("feature {index} has no name")));
    }
    Ok((counts, written))
}

const UNITS: [ColumnPos; 9] = [
    ColumnPos::new(0, 0),
    ColumnPos::new(1, 0),
    ColumnPos::new(0, 1),
    ColumnPos::new(-7, 13),
    ColumnPos::new(13, -7),
    ColumnPos::new(100, 100),
    ColumnPos::new(-250, 371),
    ColumnPos::new(1024, -1024),
    ColumnPos::new(-3, -3),
];

#[test]
fn the_corpus_ore_counts_stay_in_the_band_the_first_run_set() -> Checked {
    let (tables, named) = ore_tables();
    let program = Arc::new(ore_program(&tables));
    assert_eq!(
        tables.features.steps[0].len(),
        43,
        "the corpus's placed ore features"
    );

    let mut report: Vec<String> = Vec::new();
    for terrain in [Terrain::Overworld, Terrain::Nether] {
        let noise = Arc::new(build_settings_router(terrain.settings(), 12345).unwrap());
        let layout = dimension_layout(&noise.router, -64, 24).expect("a column extent");
        let mut ctx = fill_context_with(noise, Some(Arc::clone(&program)));
        ctx.terrain.program.biomes = ore_biomes();

        let mut bands: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut blocks_band = (usize::MAX, 0usize);
        for col in UNITS {
            let (counts, written) = veins_of(&program, &named, &ctx, layout, col, terrain)?;
            for feature in &named {
                let veins = counts.get(feature).copied().unwrap_or(0);
                let band = bands.entry(feature.clone()).or_insert((usize::MAX, 0));
                band.0 = band.0.min(veins);
                band.1 = band.1.max(veins);
            }
            blocks_band.0 = blocks_band.0.min(written);
            blocks_band.1 = blocks_band.1.max(written);
        }
        for (feature, (low, high)) in &bands {
            report.push(format!("{terrain:?} {feature} {low}..={high}"));
        }
        report.push(format!(
            "{terrain:?} blocks per column {}..={}",
            blocks_band.0, blocks_band.1
        ));
    }

    let recorded: Vec<&str> = RECORDED.trim().lines().map(str::trim).collect();
    assert_eq!(
        report, recorded,
        "the ore counts left the band the first run set — a regression guard, \
         not a parity claim: re-record only with the reason for the move"
    );
    Ok(())
}

const RECORDED: &str = include_str!("../fixtures/corpus_ore_bands.txt");
