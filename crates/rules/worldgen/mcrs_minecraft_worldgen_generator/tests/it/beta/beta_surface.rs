use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source;
use mcrs_minecraft_worldgen_terrain::FillWorker;

use mcrs_voxel::LocalPos;

use mcrs_minecraft_chunk::VoxelId;

use mcrs_voxel::BlockPos;

use mcrs_minecraft_worldgen_staging::ColumnBlocks;

use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;

use mcrs_minecraft_worldgen_terrain::generate_column;

type GeneratedSections = Vec<
    Option<(
        mcrs_minecraft_chunk::voxel_palette::BlockPalette,
        mcrs_minecraft_chunk::voxel_palette::BiomePalette,
    )>,
>;

#[test]
fn beta_terrain_height_matches_back2beta_oracle() {
    let corpus = super::beta_surface_capture::load_corpus().expect("valid corpus JSON");

    let corpus_terrain_top_y = |pre_cave: &[u8]| -> Option<i32> {
        (0..128i32).rev().find(|&y| {
            let b = pre_cave[y as usize];
            b != 0 && b != 9
        })
    };

    let stone_id = VoxelId::from(
        mcrs_minecraft_registry_fixtures::corpus()
            .default_state("minecraft:stone")
            .unwrap()
            .number(),
    );

    let rust_stone_top_y = |sections: &GeneratedSections, lx: i32, lz: i32| -> Option<i32> {
        let layout = ColumnLayout::new(0, 8).expect("a column extent");
        for sy in (0..8i32).rev() {
            let si = sy as usize;
            if let Some(Some((blocks, _))) = sections.get(si) {
                let base_y = sy * 16;
                for local_y in (0..16i32).rev() {
                    if blocks.get_local(LocalPos::from(BlockPos::new(lx, local_y, lz))) == stone_id
                    {
                        return Some(base_y + local_y);
                    }
                }
            }
        }
        let _ = layout;
        None
    };

    let worst_offenders: &[(i32, i32)] = &[
        (24, -16),
        (15, -16),
        (22, -16),
        (23, -16),
        (23, -15),
        (24, -13),
    ];

    let router = build_beta_router().unwrap();
    let (biome_source, _) = build_beta_biome_source().unwrap();
    let layout = ColumnLayout::new(0, 8).expect("a column extent");

    let corpus_map: std::collections::HashMap<(i32, i32), &[u8]> = corpus
        .columns
        .iter()
        .map(|c| ((c.wx, c.wz), c.pre_cave.as_slice()))
        .collect();

    let mut chunk_cache: std::collections::HashMap<(i32, i32), GeneratedSections> =
        std::collections::HashMap::new();

    let mut failures: Vec<String> = Vec::new();
    let mut table_rows: Vec<String> = Vec::new();

    for &(wx, wz) in worst_offenders {
        let cx = wx >> 4;
        let cz = wz >> 4;
        let lx = wx - cx * 16;
        let lz = wz - cz * 16;

        let sections = chunk_cache.entry((cx, cz)).or_insert_with(|| {
            generate_column(
                cx,
                cz,
                layout,
                &router,
                &mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::column_biomes(
                    &biome_source,
                ),
                &mut ColumnBlocks::new(layout),
                &mut FillWorker::default(),
            )
            .expect("the column samples its biomes")
        });

        let rust_top = rust_stone_top_y(sections, lx, lz);
        let corpus_top = corpus_map
            .get(&(wx, wz))
            .and_then(|pc| corpus_terrain_top_y(pc));

        let rust_y = rust_top.unwrap_or(-1);
        let corpus_y = corpus_top.unwrap_or(-1);
        let delta = rust_y - corpus_y;

        table_rows.push(format!(
            "  ({wx:+5},{wz:+5})  corpus_top={corpus_y:3}  rust_top={rust_y:3}  delta={delta:+4}"
        ));

        if rust_top != corpus_top {
            failures.push(format!(
                "column ({wx},{wz}) rust_stone_top={rust_top:?} != corpus_terrain_top={corpus_top:?}"
            ));
        }
    }

    println!("\n=== Terrain-top Y diagnostic (seed 12345) ===");
    println!("  {:^11}   corpus_top   rust_top   delta", "(wx,wz)");
    for row in &table_rows {
        println!("{row}");
    }

    assert!(
        failures.is_empty(),
        "\nbeta_terrain_height_matches_back2beta_oracle FAILED:\n\
         The worst-offender stone-top Ys do not match the corpus.\n\
         Per-column results:\n{}\n",
        failures.join("\n")
    );
}
