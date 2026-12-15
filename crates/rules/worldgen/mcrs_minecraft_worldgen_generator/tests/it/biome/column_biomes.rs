use crate::fault::{Checked, Fault, OrFault};
use glam::IVec3;
use mcrs_minecraft_biome::parameter_list::Preset;
use mcrs_minecraft_biome::quart_pos::QuartPos;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed, quart_cell};
use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_minecraft_heightmap::heightmap_predicates;
use mcrs_minecraft_registry_fixtures::biomes_of;
use mcrs_minecraft_registry_fixtures::{block_tags, blocks, preset_ids, registry_numbered_as};
use mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source;
use mcrs_minecraft_worldgen_corpus_fixtures::support::{build_beta_router, build_settings_router};
use mcrs_minecraft_worldgen_density_router::{NoiseRouter, NoiseTerrain};
use mcrs_minecraft_worldgen_seed_map::{
    BiomeBuffers, BiomeGrid, BiomeLookup, ColumnBiomes, EndBiomes, IndexInputs,
    MultiNoiseBiomeTable, StructureIndex, beta_biome_grid, column_biome_palettes, end_biome_grid,
    multi_noise_grid, upscale_biomes,
};
use mcrs_minecraft_worldgen_staging::{stored_biome, stored_biomes_between};
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_terrain::dimension_y_sections;
use mcrs_voxel::{BlockPos, ColumnPos};
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

type Container = VoxelPalette<u8, 16>;

const IDS: EndBiomes = EndBiomes {
    end: 1,
    highlands: 2,
    midlands: 3,
    islands: 4,
    barrens: 5,
};

fn end_terrain() -> Checked<&'static Arc<NoiseTerrain>> {
    static TERRAIN: LazyLock<Checked<Arc<NoiseTerrain>>> =
        LazyLock::new(|| Ok(Arc::new(build_settings_router("end", 7)?)));
    TERRAIN
        .as_ref()
        .map_err(|fault| Fault::new(format!("{fault:?}")))
}

fn end_index() -> Checked<StructureIndex> {
    let index = StructureIndex::new(IndexInputs {
        tables: Arc::new(DimensionStructureTables {
            frozen: Arc::default(),
            live: Vec::new(),
        }),
        seed: 7,
        terrain: Arc::clone(end_terrain()?),
        biomes: BiomeLookup::TheEnd(IDS),
        predicates: heightmap_predicates(blocks(), block_tags().or_fault("the block tags load")?),
        world: Arc::default(),
        climate: Arc::from([]),
        accessor_min_y: 0,
        accessor_height: 256,
    })?;
    Ok(index)
}

fn chunk_on_a_biome_edge(biome: &mut impl FnMut(IVec3) -> Option<u16>) -> Checked<(i32, i32)> {
    let mut pick = |x: i32, z: i32| biome(IVec3::new(x * 16, 0, z * 16));
    (100..2000)
        .map(|chunk_x| (chunk_x, 37))
        .find(|&(x, z)| {
            [(-1, 0), (-1, 1), (0, 1)]
                .into_iter()
                .any(|(dx, dz)| pick(x + dx, z + dz) != pick(x + dz, z + dx))
        })
        .or_fault("the outer end has biome edges")
}

#[test]
fn every_quart_of_an_end_column_takes_the_biome_the_structures_pick() {
    let narrowed = IDS.try_map(u8::try_from).unwrap();
    let router = &end_terrain().unwrap().router;
    let y_sections = dimension_y_sections(router, 0, 16);
    let index = end_index().unwrap();
    let mut biome = index.noise_biomes();
    let edge = chunk_on_a_biome_edge(&mut biome).unwrap();
    let mut buffers = BiomeBuffers::default();
    for (chunk_x, chunk_z) in [(0, 0), (64, 0), (0, -65), edge] {
        let grid = end_biome_grid(
            router,
            &narrowed,
            chunk_x * 16,
            chunk_z * 16,
            &y_sections,
            &mut buffers,
        )
        .expect("an end column has rows");
        let size = grid.volume().size();
        for z in 0..size.z {
            for x in 0..size.x {
                for y in 0..size.y {
                    let block = IVec3::new(
                        grid.volume().block_x(x),
                        grid.volume().block_y(y),
                        grid.volume().block_z(z),
                    );
                    assert_eq!(
                        Some(u16::from(grid.get(x, y, z))),
                        biome(block),
                        "chunk {chunk_x},{chunk_z}, block {block}"
                    );
                }
            }
        }
    }
}

#[test]
fn an_end_column_near_the_origin_stores_the_end_alone() {
    let biomes = ColumnBiomes::new(Some(&BiomeSource::TheEnd), None, Some(IDS)).unwrap();
    let router = &end_terrain().unwrap().router;
    let y_sections = dimension_y_sections(router, 0, 16);
    let (palettes, _) = column_biome_palettes(
        router,
        &biomes,
        None,
        ColumnPos::new(0, 0),
        &y_sections,
        &mut FiddleCache::default(),
        &mut BiomeBuffers::default(),
    )
    .expect("the column samples its biomes");
    let mut stored = BTreeSet::new();
    for palette in &palettes {
        palette.for_each_distinct(|biome| {
            stored.insert(biome);
        });
    }
    assert_eq!(stored, BTreeSet::from([1]));
}

struct RealColumn {
    block_x: i32,
    sections: Vec<i32>,
    zoom_seed: i64,
    grid: BiomeGrid,
    containers: Vec<Container>,
}

fn real_column() -> Checked<RealColumn> {
    let router = build_settings_router("overworld", 2)?.router;
    let table = overworld_table()?;
    let sections: Vec<i32> = (-4..20).collect();
    let zoom_seed = obfuscate_seed(2);

    for chunk_x in 0..64 {
        let block_x = chunk_x * 16;
        let grid = multi_noise_grid(
            &router,
            &table,
            None,
            ColumnPos::new(chunk_x, 0),
            &sections,
            &mut BiomeBuffers::default(),
        )?;
        let containers = upscale_biomes(
            grid.window(),
            zoom_seed,
            &sections,
            &mut FiddleCache::default(),
        );
        let mixed = containers.iter().any(|container| {
            let mut distinct = 0;
            container.for_each_distinct(|_| distinct += 1);
            distinct > 1
        });
        if mixed {
            return Ok(RealColumn {
                block_x,
                sections,
                zoom_seed,
                grid,
                containers,
            });
        }
    }
    Err(Fault::new("no column with a section of several biomes"))
}

#[test]
fn the_stored_read_equals_the_clamped_zoom_at_every_block() {
    let column = real_column().unwrap();
    let first = column.sections[0];
    let min = column.grid.volume.min_block();
    let rows = column.grid.volume.size().y;
    let expected = |pos: BlockPos| {
        let quart = quart_cell(column.zoom_seed, pos);
        column.grid.get(
            quart.x - (min.x >> 2),
            (quart.y - (min.y >> 2)).clamp(0, rows - 1),
            quart.z - (min.z >> 2),
        )
    };

    let lowest = first * 16;
    let highest = (first + column.sections.len() as i32) * 16 - 1;
    for y in lowest..=highest {
        for z in 0..16 {
            for x in 0..16 {
                let pos = BlockPos::new(column.block_x + x, y, z);
                assert_eq!(
                    stored_biome(&column.containers, first, pos.x, pos.y, pos.z),
                    expected(pos),
                    "block {x},{y},{z} of the column at x {}",
                    column.block_x
                );
            }
        }
    }
}

#[test]
fn the_biomes_between_two_heights_hold_every_biome_read_between_them() {
    let column = real_column().unwrap();
    let first = column.sections[0];
    let lowest = first * 16;
    let highest = (first + column.sections.len() as i32) * 16 - 1;
    let strips = [(0, 0), (15, 0), (0, 15), (15, 15), (8, 8)];
    let ranges = [
        (0, 5),
        (100, 20),
        (10, 20),
        (15, 16),
        (lowest, highest),
        (lowest - 100, lowest - 50),
        (lowest - 100, 0),
        (300, highest + 400),
        (-5000, 5000),
    ];

    let mut out = Vec::new();
    for (lo, hi) in ranges {
        stored_biomes_between(&column.containers, first, lo, hi, &mut out);

        let (lo, hi) = (
            lo.min(hi).clamp(lowest, highest),
            lo.max(hi).clamp(lowest, highest),
        );
        for (x, z) in strips {
            for y in lo..=hi {
                let biome = u16::from(stored_biome(
                    &column.containers,
                    first,
                    column.block_x + x,
                    y,
                    z,
                ));
                assert!(
                    out.contains(&biome),
                    "biome {biome} at {x},{y},{z} for {lo}..{hi}"
                );
            }
        }

        let mut covered = Vec::new();
        for y in lo..=hi {
            let section = ((y - lowest) / 16) as usize;
            column.containers[section].for_each_distinct(|biome| covered.push(u16::from(biome)));
        }
        for biome in &out {
            assert!(
                covered.contains(biome),
                "biome {biome} is in no covered section for {lo}..{hi}"
            );
        }
        let mut distinct = out.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), out.len(), "a value repeats for {lo}..{hi}");
    }
}

fn overworld_table() -> Checked<MultiNoiseBiomeTable> {
    let ids = preset_ids();
    let registry = registry_numbered_as(&ids)?;
    let biomes = biomes_of(&registry).or_fault("the preset biomes resolve")?;
    Ok(MultiNoiseBiomeTable::of_preset(Preset::Overworld, biomes)?)
}

fn column_grid(
    router: &NoiseRouter,
    biomes: &ColumnBiomes,
    col: ColumnPos,
    y_sections: &[i32],
    buffers: &mut BiomeBuffers,
) -> Checked<BiomeGrid> {
    let (block_x, block_z) = (col.x * 16, col.z * 16);
    match biomes {
        ColumnBiomes::MultiNoise(table) => Ok(multi_noise_grid(
            router, table, None, col, y_sections, buffers,
        )?),
        ColumnBiomes::Beta(beta) => Ok(BiomeGrid::from_window(beta_biome_grid(
            router, beta, block_x, block_z, buffers,
        ))),
        ColumnBiomes::TheEnd(end) => {
            let grid = end_biome_grid(router, end, block_x, block_z, y_sections, buffers)?;
            Ok(BiomeGrid::from_window(grid))
        }
        ColumnBiomes::Fixed(_) | ColumnBiomes::None => Err(Fault::new("the variant has no grid")),
    }
}

#[test]
fn the_source_biome_at_a_quart_is_the_biome_of_the_column_grid() {
    let overworld = build_settings_router("overworld", 2).unwrap().router;
    let beta_router = build_beta_router().unwrap().router;
    let (beta_source, _) = build_beta_biome_source().unwrap();
    let index = end_index().unwrap();
    let edge = chunk_on_a_biome_edge(&mut index.noise_biomes()).unwrap();
    let edge = ColumnPos::new(edge.0, edge.1);
    let cases: [(&str, &NoiseRouter, ColumnBiomes, Vec<ColumnPos>); 3] = [
        (
            "multi noise",
            &overworld,
            ColumnBiomes::MultiNoise(Arc::new(overworld_table().unwrap())),
            vec![ColumnPos::new(26, 90), ColumnPos::new(-3, -7)],
        ),
        (
            "beta",
            &beta_router,
            ColumnBiomes::new(Some(&beta_source), None, None).unwrap(),
            vec![ColumnPos::new(0, 0), ColumnPos::new(-11, 6)],
        ),
        (
            "the end",
            &end_terrain().unwrap().router,
            ColumnBiomes::new(Some(&BiomeSource::TheEnd), None, Some(IDS)).unwrap(),
            vec![
                ColumnPos::new(0, 0),
                ColumnPos::new(64, 0),
                ColumnPos::new(0, -65),
                edge,
            ],
        ),
    ];
    let mut buffers = BiomeBuffers::default();
    let mut point = BiomeBuffers::default();
    for (name, router, biomes, columns) in &cases {
        let y_sections = dimension_y_sections(router, 0, 16);
        for &col in columns {
            let grid = column_grid(router, biomes, col, &y_sections, &mut buffers).unwrap();
            let size = grid.volume.size();
            let rows: Vec<(i32, i32)> = if size.y == 1 {
                [-17, 0, 31].map(|quart_y| (0, quart_y)).to_vec()
            } else {
                (0..size.y)
                    .map(|row| (row, grid.volume.block_y(row) >> 2))
                    .collect()
            };
            for z in 0..size.z {
                for x in 0..size.x {
                    for &(row, quart_y) in &rows {
                        let quart = QuartPos::new(
                            grid.volume.block_x(x) >> 2,
                            quart_y,
                            grid.volume.block_z(z) >> 2,
                        );
                        assert_eq!(
                            biomes.source_biome_at(router, &mut point, quart),
                            Ok(grid.get(x, row, z)),
                            "{name}, column {col:?}, quart {quart:?}"
                        );
                    }
                }
            }
        }
    }

    let quart = QuartPos::new(-40, 12, 7);
    assert_eq!(
        ColumnBiomes::Fixed(9).source_biome_at(&overworld, &mut point, quart),
        Ok(9)
    );
    let unsourced = column_biome_palettes(
        &overworld,
        &ColumnBiomes::None,
        None,
        ColumnPos::new(-10, 1),
        &[3],
        &mut FiddleCache::default(),
        &mut buffers,
    )
    .unwrap()
    .0[0]
        .0
        .get(0, 0, 0);
    assert_eq!(
        ColumnBiomes::None
            .source_biome_at(&overworld, &mut point, quart)
            .ok(),
        unsourced,
        "a dimension with no source reads the biome of its column grid"
    );
}
