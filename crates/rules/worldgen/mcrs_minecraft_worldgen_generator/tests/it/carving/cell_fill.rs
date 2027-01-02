use crate::bare_fill::fill_bare;
use crate::fault::Checked;
use crate::fault::OrFault;
use glam::{IVec3, UVec3};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen::beard::{Beard, BeardBuffers};
use mcrs_minecraft_worldgen_aquifer::aquifer::point_barrier;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::FINAL_DENSITY;
use mcrs_minecraft_worldgen_seed_map::ClimateSampleError;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{NO_TOP, column_fluid_field, cover_fill_group};

use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router as build_router;
use mcrs_minecraft_worldgen_generator_fixtures::ladder::structure_dimension;

#[test]
fn cell_elimination_matches_the_block_by_block_fill() {
    let terrain = build_router("overworld", 845).unwrap();
    let layout = ColumnLayout::new(-4, 24).expect("a column extent");
    let (section_x, section_z) = (3, -7);
    let mut column = ColumnBlocks::new(layout);
    let mut cells = AquiferCells::default();
    let mut fluid_ws = Workspace::new();
    let filled = fill_bare(
        &mut column,
        ColumnPos::new(section_x, section_z),
        layout,
        &terrain,
        &mut cells,
        None,
        &mut fluid_ws,
    )
    .expect("a bare column has no biomes to sample");

    let stone = terrain.router.default_block_state;
    let mut ws = Workspace::new();
    let mut cells = AquiferCells::default();
    let mut oracle_fluid_ws = Workspace::new();
    let mut oracle = column_fluid_field(
        &terrain,
        &mut cells,
        &mut oracle_fluid_ws,
        section_x * 16,
        section_z * 16,
        &mut AquiferMemory::default(),
    );
    let mut barrier_ws = Workspace::new();
    let mut barrier = point_barrier(&terrain, &mut barrier_ws);
    let mut checked = 0usize;

    for section_y in layout.section_ys() {
        let volume = SampleGrid::dense(
            UVec3::splat(16),
            IVec3::new(section_x * 16, section_y * 16, section_z * 16),
        );
        let mut density = vec![0.0f32; volume.point_count()];
        terrain
            .router
            .fill_roots(&mut ws, &volume, &[FINAL_DENSITY], &mut density);
        for z in 0..16 {
            for x in 0..16 {
                for y in 0..16 {
                    let at = IVec3::new(volume.block_x(x), volume.block_y(y), volume.block_z(z));
                    let d = f64::from(density[volume.index_unchecked(x, y, z)]);
                    let expected = oracle
                        .substance(at.x, at.y, at.z, d, &mut barrier)
                        .unwrap_or(stone);
                    let got = column.get(x, at.y, z).expect("the section exists");
                    assert_eq!(
                        got, expected,
                        "block at {at} differs from the block-by-block fill"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 24 * 16 * 16 * 16);

    let bottom = layout.min_section_y() * 16;
    let top = layout.max_section_y() * 16 + 15;
    let mut settled = 0usize;
    for z in 0..16 {
        for x in 0..16 {
            let expected = (bottom..=top)
                .rev()
                .find(|&y| matches!(column.get(x, y, z), Some(id) if id != VoxelId(0)))
                .unwrap_or(NO_TOP);
            assert_eq!(
                filled.tops[(z * 16 + x) as usize],
                expected,
                "strip ({x}, {z})"
            );
            settled += usize::from(expected != NO_TOP);
        }
    }
    assert_eq!(
        settled, 256,
        "every strip of an overworld column holds blocks"
    );
}

fn beard_at(beard: &Beard, at: IVec3) -> Checked<f32> {
    let mut out = Vec::new();
    beard.fill(
        &SampleGrid::point(at),
        &mut out,
        &mut BeardBuffers::default(),
    );
    out.pop().or_fault("a grid of one point has one sample")
}

#[test]
fn a_bearded_column_matches_the_block_by_block_fill_of_the_summed_density() -> Checked {
    bearded_columns_match_the_block_by_block_fill_of_the_summed_density(0)
}

fn bearded_columns_match_the_block_by_block_fill_of_the_summed_density(radius: i32) -> Checked {
    let dim = structure_dimension("minecraft:village_plains", "minecraft:plains");
    let index = &*dim.ctx.structures;
    let terrain = &*dim.ctx.terrain.terrain;
    let layout = dim.ctx.terrain.layout;
    let stone = terrain.router.default_block_state;
    let (mut checked, mut raised, mut carved) = (0usize, 0usize, 0usize);

    for (dx, dz) in (-radius..=radius).flat_map(|dx| (-radius..=radius).map(move |dz| (dx, dz))) {
        let col = ColumnPos::new(dim.centre.x + dx, dim.centre.z + dz);
        let beard = index
            .beard_from(
                col,
                index.starts_reaching(col).iter().map(|(_, start)| start),
            )
            .or_fault(format!("{col:?} beside the village carries no beard"))?;
        let fill = |beard: Option<&Beard>| {
            let mut column = ColumnBlocks::new(layout);
            let mut cells = AquiferCells::default();
            fill_bare(
                &mut column,
                col,
                layout,
                terrain,
                &mut cells,
                beard,
                &mut Workspace::new(),
            )?;
            Ok::<_, ClimateSampleError>(column)
        };
        let bearded = fill(Some(&beard))?;
        let bare = fill(None)?;

        let mut ws = Workspace::new();
        let mut cells = AquiferCells::default();
        let mut oracle_fluid_ws = Workspace::new();
        let mut oracle = column_fluid_field(
            terrain,
            &mut cells,
            &mut oracle_fluid_ws,
            col.x * 16,
            col.z * 16,
            &mut AquiferMemory::default(),
        );
        let mut barrier_ws = Workspace::new();
        let mut barrier = point_barrier(terrain, &mut barrier_ws);
        for section_y in layout.section_ys() {
            let volume = SampleGrid::dense(
                UVec3::splat(16),
                IVec3::new(col.x * 16, section_y * 16, col.z * 16),
            );
            let mut density = vec![0.0f32; volume.point_count()];
            terrain
                .router
                .fill_roots(&mut ws, &volume, &[FINAL_DENSITY], &mut density);
            for z in 0..16 {
                for x in 0..16 {
                    for y in 0..16 {
                        let at =
                            IVec3::new(volume.block_x(x), volume.block_y(y), volume.block_z(z));
                        let summed = *density
                            .get(volume.index_unchecked(x, y, z))
                            .or_fault("the density holds the cell")?
                            + beard_at(&beard, at)?;
                        let expected = oracle
                            .substance(at.x, at.y, at.z, f64::from(summed), &mut barrier)
                            .unwrap_or(stone);
                        let got = bearded.get(x, at.y, z).or_fault("the section exists")?;
                        assert_eq!(
                            got, expected,
                            "block at {at} differs from the block-by-block fill of the summed density"
                        );
                        let without = bare.get(x, at.y, z).or_fault("the section exists")?;
                        raised += usize::from(without == VoxelId(0) && got == stone);
                        carved += usize::from(without == stone && got != stone);
                        checked += 1;
                    }
                }
            }
        }
    }
    let columns = ((2 * radius + 1) * (2 * radius + 1)) as usize;
    assert_eq!(
        checked,
        columns * (layout.sections().get() as usize) * 16 * 16 * 16
    );
    assert!(
        raised > 0,
        "the beard raised no air to stone around the village"
    );
    assert!(carved > 0, "the beard carved no stone around the village");
    Ok(())
}

#[test]
fn a_fill_group_sharing_its_aquifer_cells_fills_each_column_as_alone() {
    let terrain = build_router("overworld", 845).unwrap();
    let layout = ColumnLayout::new(-4, 24).expect("a column extent");
    let group: Vec<ColumnPos> = (-8..-4)
        .flat_map(|z| (0..4).map(move |x| ColumnPos::new(x, z)))
        .collect();
    let blocks = |col: ColumnPos, cells: &mut AquiferCells| {
        let mut column = ColumnBlocks::new(layout);
        fill_bare(
            &mut column,
            col,
            layout,
            &terrain,
            cells,
            None,
            &mut Workspace::new(),
        )
        .expect("a bare column has no biomes to sample");
        let mut states = Vec::new();
        for y in -64..320 {
            for z in 0..16 {
                states.extend((0..16).map(|x| column.get(x, y, z)));
            }
        }
        states
    };

    let mut shared = AquiferCells::default();
    cover_fill_group(&terrain, group.iter().copied(), &mut shared)
        .expect("the group lies in the block coordinate range");
    for &col in &group {
        let grouped = blocks(col, &mut shared);
        let alone = blocks(col, &mut AquiferCells::default());
        assert!(
            grouped == alone,
            "column {col:?} differs when its group shares the aquifer cells"
        );
    }
}

#[test]
fn a_fill_group_past_the_block_coordinate_range_is_declined() {
    let terrain = build_router("overworld", 845).unwrap();
    for (column, covered) in [
        (
            ColumnPos::new(i32::MAX / 16 + 1, 0),
            Err(ClimateSampleError::OutOfRange),
        ),
        (
            ColumnPos::new(0, i32::MIN / 16 - 1),
            Err(ClimateSampleError::OutOfRange),
        ),
    ] {
        let mut cells = AquiferCells::default();
        assert_eq!(
            cover_fill_group(&terrain, [column], &mut cells),
            covered,
            "{column:?}"
        );
    }
}
