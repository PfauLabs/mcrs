use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_terrain::SourceWindow;
use mcrs_minecraft_worldgen_terrain::{
    ColumnCarving, GenerationPlanner, PlanBuffers, PlanCarving, PlanInputs,
};
use mcrs_voxel::LocalPos;
use std::collections::BTreeMap;

use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::ColumnPos;

use super::beta_surface_capture::ColumnFixture;
use super::beta_surface_capture::beta_id_for;
use super::beta_surface_capture::load_corpus;
use super::beta_surface_capture::named_state;
use crate::fault::Checked;
use crate::fault::OrFault;
use mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
use mcrs_minecraft_worldgen_seed_map::extent;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::CarverBiomeTable;
use mcrs_minecraft_worldgen_terrain::{BetaCaveBlockIds, apply_beta_carvers};

fn modern_id_for_beta(beta_id: u8) -> Checked<BlockStateId> {
    let name = match beta_id {
        1 => "minecraft:stone",
        2 => "minecraft:grass_block",
        3 => "minecraft:dirt",
        7 => "minecraft:bedrock",
        9 => "minecraft:water",
        12 => "minecraft:sand",
        13 => "minecraft:gravel",
        24 => "minecraft:sandstone",
        79 => "minecraft:ice",
        _ => "minecraft:air",
    };
    named_state(name)
}

fn window_of(
    router: &NoiseRouter,
    world_seed: i64,
    table: &CarverBiomeTable,
    chunk_x: i32,
    chunk_z: i32,
) -> SourceWindow {
    let inputs = PlanInputs {
        router,
        world_seed,
        height: extent(router),
        carving: PlanCarving::Windows(table),
        structures: None,
    };
    match GenerationPlanner::default()
        .plan_now(
            &inputs,
            ColumnPos::new(chunk_x, chunk_z),
            &mut PlanBuffers::default(),
        )
        .map(|plan| plan.carving)
    {
        Some(ColumnCarving::Window(window)) => window,
        _ => SourceWindow::default(),
    }
}

fn carve(
    column: &mut ColumnBlocks,
    chunk_x: i32,
    chunk_z: i32,
    world_seed: i64,
    router: &NoiseRouter,
    table: &CarverBiomeTable,
) {
    apply_beta_carvers(
        column,
        chunk_x,
        chunk_z,
        world_seed,
        table,
        &window_of(router, world_seed, table, chunk_x, chunk_z),
        extent(router),
        &BetaCaveBlockIds::resolve(mcrs_minecraft_registry_fixtures::corpus()),
    );
}

mod exhaustive {
    use super::*;
    type ColumnMismatches = Vec<(i32, u8, u8)>;

    fn write_pre_cave(
        sections: &mut [Option<(BlockPalette, BiomePalette)>],
        layout: ColumnLayout,
        fix_col: &ColumnFixture,
        local_x: i32,
        local_z: i32,
    ) -> Checked {
        for (si, sy) in layout.section_ys().enumerate() {
            let base_y = sy * 16;
            let Some(Some((palette, _))) = sections.get_mut(si) else {
                continue;
            };
            for local_y in 0..16i32 {
                let world_y = base_y + local_y;
                if world_y < 128 {
                    let beta_id = *fix_col
                        .pre_cave
                        .get(world_y as usize)
                        .or_fault(format!("fixture column has no Y {world_y}"))?;
                    palette.set_local(
                        LocalPos::from(BlockPos::new(local_x, local_y, local_z)),
                        modern_id_for_beta(beta_id)?.number().into(),
                    );
                }
            }
        }
        Ok(())
    }

    fn post_cave_mismatches(
        sections: &[Option<(BlockPalette, BiomePalette)>],
        layout: ColumnLayout,
        fix_col: &ColumnFixture,
        local_x: i32,
        local_z: i32,
    ) -> Checked<ColumnMismatches> {
        let mut col_mismatches = ColumnMismatches::new();
        for (si, sy) in layout.section_ys().enumerate() {
            let Some(Some((palette, _))) = sections.get(si) else {
                continue;
            };
            let base_y = sy * 16;
            for local_y in 0..16i32 {
                let world_y = base_y + local_y;
                if world_y < 128 {
                    let state =
                        palette.get_local(LocalPos::from(BlockPos::new(local_x, local_y, local_z)));
                    let got = beta_id_for(
                        mcrs_minecraft_registry_fixtures::corpus_state_of(state)
                            .or_fault("section holds a voxel outside the corpus")?,
                    )?;
                    let want = *fix_col
                        .post_cave
                        .get(world_y as usize)
                        .or_fault(format!("fixture column has no Y {world_y}"))?;
                    if got != want {
                        col_mismatches.push((world_y, got, want));
                    }
                }
            }
        }
        Ok(col_mismatches)
    }

    #[test]
    fn beta_cave_parity_gate() -> Checked {
        let corpus = load_corpus()?;
        let router = build_beta_router().unwrap();
        let (source, _) = build_beta_biome_source().unwrap();
        let table =
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::beta_carver_table(&source);

        let world_seed: i64 = 12345;
        let layout = ColumnLayout::new(0, 8).expect("a column extent");

        let mut chunks: BTreeMap<(i32, i32), Vec<&ColumnFixture>> = BTreeMap::new();
        for col in &corpus.columns {
            let cx = col.wx >> 4;
            let cz = col.wz >> 4;
            chunks.entry((cx, cz)).or_default().push(col);
        }

        let mut total_columns: u64 = 0;
        let mut mismatches: Vec<(i32, i32, ColumnMismatches)> = Vec::new();

        for ((cx, cz), fixture_cols) in &chunks {
            let block_x = cx * 16;
            let block_z = cz * 16;

            let mut sections: Vec<Option<(BlockPalette, BiomePalette)>> =
                (0..(layout.sections().get() as usize))
                    .map(|_| Some((BlockPalette::default(), BiomePalette::default())))
                    .collect();

            for fix_col in fixture_cols {
                let (local_x, local_z) = (fix_col.wx - block_x, fix_col.wz - block_z);
                write_pre_cave(&mut sections, layout, fix_col, local_x, local_z)?;
            }

            let mut column = ColumnBlocks::new(layout);
            column.unpack(&sections);
            carve(&mut column, *cx, *cz, world_seed, &router.router, &table);
            let biomes: Vec<BiomePalette> = sections
                .iter()
                .flatten()
                .map(|(_, biomes)| biomes.clone())
                .collect();
            let sections = column.into_sections(&biomes);

            for fix_col in fixture_cols {
                total_columns += 1;
                let local_x = fix_col.wx - block_x;
                let local_z = fix_col.wz - block_z;

                let col_mismatches =
                    post_cave_mismatches(&sections, layout, fix_col, local_x, local_z)?;
                if !col_mismatches.is_empty() {
                    mismatches.push((fix_col.wx, fix_col.wz, col_mismatches));
                }
            }
        }

        if !mismatches.is_empty() {
            let first_10: Vec<String> = mismatches
                .iter()
                .take(10)
                .map(|(wx, wz, diffs)| {
                    let first_diff = diffs
                        .first()
                        .map(|(y, got, want)| format!("Y={y} got={got} want={want}"))
                        .unwrap_or_default();
                    format!(
                        "  ({:+5},{:+5}): {} block mismatches [{}]",
                        wx,
                        wz,
                        diffs.len(),
                        first_diff
                    )
                })
                .collect();

            panic!(
                "\nBETA CAVE PARITY GATE FAILED\n\
             Columns: {} total, {} mismatched\n\
             First offenders:\n{}\n",
                total_columns,
                mismatches.len(),
                first_10.join("\n"),
            );
        }

        assert_eq!(
            mismatches.len(),
            0,
            "cave parity: {} mismatches / {} columns",
            mismatches.len(),
            total_columns
        );
        Ok(())
    }
}
