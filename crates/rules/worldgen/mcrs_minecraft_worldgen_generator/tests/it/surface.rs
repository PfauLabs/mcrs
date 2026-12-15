use crate::bare_fill::fill_bare;
use crate::fault::{Checked, OrFault};
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_worldgen_generator_fixtures::surface::corpus_over;
use mcrs_minecraft_worldgen_generator_fixtures::surface::fill_context;
use mcrs_minecraft_worldgen_generator_fixtures::surface::overworld_biome_registry;
use mcrs_minecraft_worldgen_generator_fixtures::surface::overworld_material_router;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_density::program::Workspace;

use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker};

use mcrs_minecraft_worldgen_terrain::{ModernCarverBlockIds, TerrainCarving};

use mcrs_minecraft_worldgen_seed_map::MultiNoiseBiomeTable;

use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::SurfaceStates;

use mcrs_minecraft_worldgen_seed_map::{multi_noise_grid, multi_noise_palettes};
use mcrs_minecraft_worldgen_terrain::{SurfaceIds, apply_material_surface, spans_dimension};

use mcrs_minecraft_biome::overworld_preset::overworld_parameter_list;

use mcrs_minecraft_biome::parameter_list::Preset;

use mcrs_minecraft_biome::zoom::FiddleCache;

use mcrs_minecraft_chunk::VoxelId;

use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;

use mcrs_minecraft_worldgen_carver::mask::CarvingMask;

use mcrs_minecraft_worldgen_density_router::NoiseTerrain;

use mcrs_minecraft_worldgen_surface::compile::MaterialProgram;

use mcrs_minecraft_worldgen_surface::MaterialBuffers;

use std::collections::HashMap;

const AIR: VoxelId = VoxelId(0);

pub(super) fn biome_ids() -> Checked<HashMap<String, u16>> {
    let mut ids = HashMap::new();
    for biome in overworld_parameter_list().values() {
        let next = u16::try_from(ids.len())?;
        ids.entry(biome.to_string()).or_insert(next);
    }
    Ok(ids)
}

fn table_over(ids: &HashMap<String, u16>) -> Checked<MultiNoiseBiomeTable> {
    let table = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        mcrs_minecraft_registry_fixtures::biomes_of(&corpus_over(ids))
            .or_fault("the corpus holds the biomes")?,
    )
    .ok()
    .or_fault("the overworld preset resolves")?;
    Ok(table)
}

fn surface_ids(ids: &HashMap<String, u16>) -> SurfaceIds {
    mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::surface_ids_over(&corpus_over(ids))
}

fn surface_states() -> SurfaceStates {
    SurfaceStates::new(&mcrs_minecraft_registry_fixtures::blocks().0)
}

pub(super) fn surfaced_column(
    terrain: &NoiseTerrain,
    material: &MaterialProgram,
    ids: &HashMap<String, u16>,
    section_x: i32,
    section_z: i32,
    y_sections: &[i32],
    bypass_shortcuts: bool,
) -> Checked<ColumnBlocks> {
    surfaced_column_with(
        terrain,
        material,
        ids,
        (section_x, section_z),
        y_sections,
        bypass_shortcuts,
        Carved::No,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Carved {
    No,
    Lattice,
}

fn surfaced_column_with(
    terrain: &NoiseTerrain,
    material: &MaterialProgram,
    ids: &HashMap<String, u16>,
    (section_x, section_z): (i32, i32),
    y_sections: &[i32],
    bypass_shortcuts: bool,
    carved: Carved,
) -> Checked<ColumnBlocks> {
    let table = table_over(ids)?;
    let first_section = *y_sections.first().or_fault("a column has a section")?;

    let mut column = ColumnBlocks::new(y_sections);
    let mut cells = AquiferCells::default();
    let mut fluid_ws = Workspace::new();
    let mut filled = fill_bare(
        &mut column,
        ColumnPos::new(section_x, section_z),
        y_sections,
        terrain,
        &mut cells,
        None,
        &mut fluid_ws,
    );
    let biomes = multi_noise_palettes(
        &terrain.router,
        &table,
        None,
        ColumnPos::new(section_x, section_z),
        y_sections,
        &mut FiddleCache::default(),
        &mut BiomeBuffers::default(),
    );

    let mut mask = CarvingMask::new(-63, 319 - 7);
    if carved == Carved::Lattice {
        for x in 0..16 {
            for z in 0..16 {
                for y in -63..=312 {
                    if (x * 31 + y * 17 + z * 13_i32).rem_euclid(5) == 0 {
                        mask.carve(x, y, z);
                    }
                }
            }
        }
    }
    let carver_ids = ModernCarverBlockIds::resolve(mcrs_minecraft_registry_fixtures::corpus(), []);
    let mut carve_ws = Workspace::new();
    let mut carving = TerrainCarving::new(
        &mask,
        &carver_ids,
        &mut filled.fluid,
        terrain,
        &mut carve_ws,
        section_x,
        section_z,
    );

    let mut scratch = MaterialBuffers::default();
    scratch.bypass_shortcuts(bypass_shortcuts);
    apply_material_surface(
        &mut column,
        section_x,
        section_z,
        &mut filled.tops,
        &biomes,
        first_section,
        &terrain.router,
        material,
        &surface_ids(ids),
        &surface_states(),
        &mut scratch,
        (carved == Carved::Lattice).then_some(&mut carving),
    );
    Ok(column)
}

#[test]
fn only_a_whole_column_is_surfaced() {
    let (min_y, height) = (-64, 384);
    let spans = |sections: &[i32]| spans_dimension(sections, min_y, height);
    let whole: Vec<i32> = (-4..20).collect();

    assert!(spans(&whole));
    assert!(!spans(&whole[..12]));
    assert!(!spans(&whole[12..]));
    assert!(!spans(&[]));

    let mut holed = whole.clone();
    holed.remove(6);
    holed.push(20);
    assert!(!spans(&holed));
}

#[test]
fn bypassing_every_shortcut_writes_the_same_blocks_under_carving() -> Checked {
    let ids = biome_ids()?;
    let (terrain, material) = overworld_material_router(845, &ids);
    let y_sections: Vec<i32> = (-4..20).collect();
    let mut carved_changes = 0;
    for index in 0..24_i32 {
        let section_x = (index * 7_919).rem_euclid(4_001) - 2_000;
        let section_z = (index * 6_271).rem_euclid(4_001) - 2_000;
        let column = |bypass, carved| {
            surfaced_column_with(
                &terrain,
                &material,
                &ids,
                (section_x, section_z),
                &y_sections,
                bypass,
                carved,
            )
        };
        let memoised = column(false, Carved::Lattice)?;
        let bypassed = column(true, Carved::Lattice)?;
        let uncarved = column(false, Carved::No)?;
        for (section, section_y) in y_sections.iter().enumerate() {
            let cells = memoised.section_cells(section).iter();
            let others = bypassed.section_cells(section).iter();
            let plain = uncarved.section_cells(section).iter();
            for (at, ((left, right), plain)) in cells.zip(others).zip(plain).enumerate() {
                assert_eq!(
                    *left, *right,
                    "section {section_y} block {at} of {section_x},{section_z} differs under carving"
                );
                carved_changes += usize::from(*left != *plain);
            }
        }
    }
    assert!(carved_changes > 0, "the carving lattice changed no block");
    Ok(())
}

struct CarvedTops {
    mask: CarvingMask,
    grass_tops: Vec<(i32, i32, i32)>,
    water_tops: Vec<(i32, i32, i32)>,
}

fn carve_tops(plain: &ColumnBlocks, grass: VoxelId, dirt: VoxelId, fluid: VoxelId) -> CarvedTops {
    let top_of = |column: &ColumnBlocks, x: i32, z: i32| {
        (-64..320)
            .rev()
            .find(|&y| column.get(x, y, z).is_some_and(|state| state != AIR))
    };

    let mut mask = CarvingMask::new(-63, 319 - 7);
    let mut grass_tops = Vec::new();
    let mut water_tops = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            let Some(top) = top_of(plain, x, z) else {
                continue;
            };
            match plain.get(x, top, z) {
                Some(state) if state == grass && plain.get(x, top - 1, z) == Some(dirt) => {
                    grass_tops.push((x, top, z));
                    mask.carve(x, top, z);
                }
                Some(state) if state == fluid => {
                    water_tops.push((x, top, z));
                    mask.carve(x, top, z);
                }
                _ => {}
            }
        }
    }
    CarvedTops {
        mask,
        grass_tops,
        water_tops,
    }
}

#[test]
fn a_carved_top_bares_dirt_that_is_surfaced_again_and_water_is_never_carved() -> Checked {
    let ids = biome_ids()?;
    let (terrain, material) = overworld_material_router(2, &ids);
    let y_sections: Vec<i32> = (-4..20).collect();
    let (mut regrown, mut kept_water) = (0, 0);
    for (section_x, section_z) in [(3, -7), (40, 0), (-12, 5), (0, 0)] {
        let plain = surfaced_column(
            &terrain,
            &material,
            &ids,
            section_x,
            section_z,
            &y_sections,
            false,
        )?;

        let state = |name| VoxelId::from(corpus().default_state(name).unwrap().number());
        let (grass, dirt) = (state("minecraft:grass_block"), state("minecraft:dirt"));
        let fluid = terrain.router.default_fluid_state;
        let CarvedTops {
            mask,
            grass_tops,
            water_tops,
        } = carve_tops(&plain, grass, dirt, fluid);

        let table = table_over(&ids)?;
        let mut column = ColumnBlocks::new(&y_sections);
        let mut cells = AquiferCells::default();
        let mut fluid_ws = Workspace::new();
        let mut filled = fill_bare(
            &mut column,
            ColumnPos::new(section_x, section_z),
            &y_sections,
            &terrain,
            &mut cells,
            None,
            &mut fluid_ws,
        );
        let biomes = multi_noise_palettes(
            &terrain.router,
            &table,
            None,
            ColumnPos::new(section_x, section_z),
            &y_sections,
            &mut FiddleCache::default(),
            &mut BiomeBuffers::default(),
        );
        let carver_ids =
            ModernCarverBlockIds::resolve(mcrs_minecraft_registry_fixtures::corpus(), []);
        apply_material_surface(
            &mut column,
            section_x,
            section_z,
            &mut filled.tops,
            &biomes,
            y_sections[0],
            &terrain.router,
            &material,
            &surface_ids(&ids),
            &surface_states(),
            &mut MaterialBuffers::default(),
            Some(&mut TerrainCarving::new(
                &mask,
                &carver_ids,
                &mut filled.fluid,
                &terrain,
                &mut Workspace::new(),
                section_x,
                section_z,
            )),
        );

        for &(x, top, z) in &grass_tops {
            let opened = column.get(x, top, z).unwrap();
            assert_ne!(
                opened, grass,
                "the carved top at {x},{top},{z} still stands"
            );
            if opened == AIR {
                assert_eq!(
                    column.get(x, top - 1, z),
                    Some(grass),
                    "the dirt bared at {x},{},{z} was not surfaced again",
                    top - 1
                );
                regrown += 1;
            }
        }
        for &(x, y, z) in &water_tops {
            assert_eq!(
                column.get(x, y, z),
                Some(fluid),
                "water carved at {x},{y},{z}"
            );
            kept_water += 1;
        }
    }
    assert!(regrown > 0, "no carved top opened to air");
    assert!(kept_water > 0, "no carved water was left standing");
    Ok(())
}

#[test]
fn bypassing_every_shortcut_writes_the_same_blocks() -> Checked {
    let ids = biome_ids()?;
    let (terrain, material) = overworld_material_router(2, &ids);
    let sulfur = VoxelId::from(corpus().default_state("minecraft:sulfur").unwrap().number());
    let cinnabar = VoxelId::from(
        corpus()
            .default_state("minecraft:cinnabar")
            .unwrap()
            .number(),
    );
    let mut banded = 0;
    let mut multi_biome = 0;

    for (section_x, section_z, y_sections) in [
        (3, -7, (2..6).collect::<Vec<i32>>()),
        (-22, 38, (-4..0).collect()),
        (3, -7, (-4..20).collect()),
        (-22, 38, (-4..20).collect()),
    ] {
        if grid_biomes(&terrain, &ids, section_x, section_z, &y_sections)? > 1 {
            multi_biome += 1;
        }
        let memoised = surfaced_column(
            &terrain,
            &material,
            &ids,
            section_x,
            section_z,
            &y_sections,
            false,
        )?;
        let bypassed = surfaced_column(
            &terrain,
            &material,
            &ids,
            section_x,
            section_z,
            &y_sections,
            true,
        )?;

        for (index, &section_y) in y_sections.iter().enumerate() {
            let (left, right) = (memoised.section_cells(index), bypassed.section_cells(index));
            for (at, (left, right)) in left.iter().zip(right).enumerate() {
                let (left, right) = (*left, *right);
                assert_eq!(
                    left, right,
                    "section {section_y} block {at} of {section_x},{section_z} differs with the shortcuts bypassed"
                );
                if left == sulfur || left == cinnabar {
                    banded += 1;
                }
            }
        }
    }
    assert!(
        banded > 0,
        "no sulfur cave band was painted, so the 3D noise cache went untested"
    );
    assert!(
        multi_biome > 0,
        "every column held one biome, so folding a biome set over a strip went untested"
    );
    Ok(())
}

fn grid_biomes(
    terrain: &NoiseTerrain,
    ids: &HashMap<String, u16>,
    section_x: i32,
    section_z: i32,
    y_sections: &[i32],
) -> Checked<usize> {
    let table = table_over(ids)?;
    let grid = multi_noise_grid(
        &terrain.router,
        &table,
        None,
        ColumnPos::new(section_x, section_z),
        y_sections,
        &mut BiomeBuffers::default(),
    )
    .or_fault("the multi-noise fill widens a grid")?;
    let mut present = [false; 256];
    for id in &grid.ids {
        *present
            .get_mut(*id as usize)
            .or_fault("a grid biome id fits the table")? = true;
    }
    Ok(present.iter().filter(|seen| **seen).count())
}

fn a_fixed_biome_source_drives_that_biome_s_material_rules() -> Checked {
    use mcrs_minecraft_biome::source::BiomeSource;

    use mcrs_minecraft_worldgen_generator_fixtures::column_plans::plan_alone;
    use mcrs_minecraft_worldgen_terrain::fill_pooled;

    let generate = |biome: &str| -> Checked<(Vec<VoxelId>, Vec<u8>)> {
        let (registry, ids) = overworld_biome_registry();
        let (terrain, material) = overworld_material_router(2, &ids);
        let fixed = mcrs_minecraft_registry_fixtures::biome_id(&registry, biome)?;
        let ctx = fill_context(
            terrain,
            material,
            registry,
            BiomeSource::Fixed { biome: fixed },
        );

        let mut scratch = FillWorker::default();
        let mut group = FillGroup::default();
        let mut column = ColumnBlocks::new(&[]);
        let snapshot = fill_pooled(
            &ctx.terrain,
            ctx.structures.as_deref(),
            ColumnPos::new(3, -7),
            plan_alone(&ctx, ColumnPos::new(3, -7)),
            &mut group,
            &mut column,
            &mut scratch,
        )
        .or_fault("the dimension has a noise router")?;

        let mut states = Vec::new();
        let mut biomes = Vec::new();
        for payload in &snapshot.sections {
            let Some((palette, biome_palette)) = payload.as_ref() else {
                continue;
            };
            palette.0.for_each(|state| states.push(state));
            for cx in 0..16 {
                for cy in 0..16 {
                    for cz in 0..16 {
                        biomes.push(
                            biome_palette
                                .get_cell(cx, cy, cz)
                                .or_fault("the palette holds the cell")?,
                        );
                    }
                }
            }
        }
        Ok((states, biomes))
    };

    let badlands_id = {
        let (registry, _) = overworld_biome_registry();
        mcrs_minecraft_registry_fixtures::biome_id(&registry, "minecraft:badlands")?
            .narrow::<u8>()
            .ok()
            .or_fault("a biome id the palette can store")?
    };

    let (badlands_blocks, badlands_biomes) = generate("minecraft:badlands")?;
    assert!(
        !badlands_biomes.is_empty() && badlands_biomes.iter().all(|id| *id == badlands_id),
        "a fixed source must answer one biome at every cell"
    );

    let terracotta = VoxelId::from(
        corpus()
            .default_state("minecraft:terracotta")
            .or_fault("the corpus holds terracotta")?
            .number(),
    );
    let orange = VoxelId::from(
        corpus()
            .default_state("minecraft:orange_terracotta")
            .or_fault("the corpus holds orange_terracotta")?
            .number(),
    );
    assert!(
        badlands_blocks
            .iter()
            .any(|state| *state == terracotta || *state == orange),
        "the clay band rule never ran: no terracotta anywhere in the column"
    );

    let (plains_blocks, _) = generate("minecraft:plains")?;
    assert_ne!(
        badlands_blocks, plains_blocks,
        "the fixed biome did not reach the rule dispatch: two biomes gave one column"
    );
    Ok(())
}

fn surfaced_column_fixed(
    terrain: &NoiseTerrain,
    material: &MaterialProgram,
    ids: &HashMap<String, u16>,
    biome: &str,
    (section_x, section_z): (i32, i32),
    y_sections: &[i32],
    bypass_shortcuts: bool,
) -> Checked<ColumnBlocks> {
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;

    let first_section = *y_sections.first().or_fault("a column has a section")?;

    let mut column = ColumnBlocks::new(y_sections);
    let mut cells = AquiferCells::default();
    let mut fluid_ws = Workspace::new();
    let mut filled = fill_bare(
        &mut column,
        ColumnPos::new(section_x, section_z),
        y_sections,
        terrain,
        &mut cells,
        None,
        &mut fluid_ws,
    );

    let id = u8::try_from(*ids.get(biome).or_fault(format!("{biome} has a biome id"))?)
        .ok()
        .or_fault("a biome id the palette can store")?;
    let biomes = vec![BiomePalette::homogeneous(id); y_sections.len()];

    let mut scratch = MaterialBuffers::default();
    scratch.bypass_shortcuts(bypass_shortcuts);
    apply_material_surface(
        &mut column,
        section_x,
        section_z,
        &mut filled.tops,
        &biomes,
        first_section,
        &terrain.router,
        material,
        &surface_ids(ids),
        &surface_states(),
        &mut scratch,
        None,
    );
    Ok(column)
}

#[test]
fn fixed_badlands_clay_bands_match_the_descent() -> Checked {
    a_fixed_biome_source_drives_that_biome_s_material_rules()?;
    settled_badlands_runs_write_the_bands_the_descent_would(&[(3, -7)])
}

mod exhaustive {
    use crate::fault::Checked;

    #[test]
    fn a_settled_badlands_run_writes_the_bands_the_descent_would() -> Checked {
        super::settled_badlands_runs_write_the_bands_the_descent_would(&[(-22, 38)])
    }

    #[test]
    fn the_shortcuts_write_the_blocks_of_the_full_descent_across_seeds() -> Checked {
        super::shortcuts_write_the_blocks_of_the_full_descent(&[2, 845, 1_234_567], 128)
    }
}

fn shortcuts_write_the_blocks_of_the_full_descent(seeds: &[u64], columns: i32) -> Checked {
    let ids = biome_ids()?;
    let y_sections: Vec<i32> = (-4..20).collect();
    let mut seen = std::collections::BTreeSet::new();
    for &seed in seeds {
        let (terrain, material) = overworld_material_router(seed, &ids);
        for index in 0..columns {
            let section_x = (index * 7_919).rem_euclid(4_001) - 2_000;
            let section_z = (index * 6_271).rem_euclid(4_001) - 2_000;
            let memoised = surfaced_column(
                &terrain,
                &material,
                &ids,
                section_x,
                section_z,
                &y_sections,
                false,
            )?;
            let bypassed = surfaced_column(
                &terrain,
                &material,
                &ids,
                section_x,
                section_z,
                &y_sections,
                true,
            )?;
            for (section, &section_y) in y_sections.iter().enumerate() {
                let cells = memoised.section_cells(section).iter();
                for (at, (left, right)) in cells.zip(bypassed.section_cells(section)).enumerate() {
                    let (left, right) = (*left, *right);
                    assert_eq!(
                        left, right,
                        "seed {seed}: section {section_y} block {at} of {section_x},{section_z} \
                         differs with the shortcuts bypassed"
                    );
                    seen.insert(left);
                }
            }
        }
    }
    for name in [
        "minecraft:sulfur",
        "minecraft:calcite",
        "minecraft:packed_ice",
        "minecraft:snow_block",
        "minecraft:orange_terracotta",
        "minecraft:raw_iron_block",
        "minecraft:copper_ore",
    ] {
        let state = VoxelId::from(
            corpus()
                .default_state(name)
                .or_fault(format!("the corpus holds {name}"))?
                .number(),
        );
        assert!(
            seen.contains(&state),
            "no column wrote {name}, so the rules that place it went untested"
        );
    }
    Ok(())
}

fn settled_badlands_runs_write_the_bands_the_descent_would(columns: &[(i32, i32)]) -> Checked {
    let ids = biome_ids()?;
    let (terrain, material) = overworld_material_router(2, &ids);
    let y_sections: Vec<i32> = (-4..20).collect();
    let bands: Vec<VoxelId> = material.clay_bands().to_vec();
    assert!(!bands.is_empty());

    let mut banded = 0;
    for biome in [
        "minecraft:badlands",
        "minecraft:eroded_badlands",
        "minecraft:wooded_badlands",
    ] {
        for &(section_x, section_z) in columns {
            let settled = surfaced_column_fixed(
                &terrain,
                &material,
                &ids,
                biome,
                (section_x, section_z),
                &y_sections,
                false,
            )?;
            let walked = surfaced_column_fixed(
                &terrain,
                &material,
                &ids,
                biome,
                (section_x, section_z),
                &y_sections,
                true,
            )?;

            for index in 0..y_sections.len() {
                let (left, right) = (settled.section_cells(index), walked.section_cells(index));
                for (at, (left, right)) in left.iter().zip(right).enumerate() {
                    let (left, right) = (*left, *right);
                    assert_eq!(
                        left, right,
                        "{biome} block {at} of section {index} at {section_x},{section_z} \
                         differs between the settled run and the full descent"
                    );
                    if bands.contains(&left) {
                        banded += 1;
                    }
                }
            }
        }
    }
    assert!(
        banded > 0,
        "no clay band was written, so the settled bandlands path went untested"
    );
    Ok(())
}
