use anyhow::Context;
use mcrs_minecraft_chunk::voxel_palette::BlockPalette;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::FillWorker;
use mcrs_minecraft_worldgen_terrain::generate_column;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use std::collections::BTreeMap;
use std::io::Write;

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;

fn dump_section(blocks: &BlockPalette, ids: &mut Vec<u8>, legend: &mut BTreeMap<u32, String>) {
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                let id = blocks.get_local(LocalPos::from(BlockPos::new(x, y, z)));
                ids.extend_from_slice(&u32::from(id.0).to_le_bytes());
                legend.entry(u32::from(id.0)).or_insert_with(|| {
                    corpus()
                        .owner(
                            BlockStateId::checked(id.0, corpus().state_count())
                                .unwrap_or(BlockStateId::AIR),
                        )
                        .map_or_else(String::new, |block| block.identifier.to_string())
                });
            }
        }
    }
}

fn main() -> anyhow::Result<()> {
    let prefix = std::env::args().nth(1).context("output prefix")?;
    let layout = ColumnLayout::new(-4, 24).context("a column extent")?;

    let (ox, oz) = match std::env::args().nth(2) {
        Some(origin) => {
            let (x, z) = origin.split_once(',').context("cx,cz")?;
            (x.parse::<i32>()?, z.parse::<i32>()?)
        }
        None => (0, 0),
    };

    for label in ["overworld", "beta"] {
        let terrain = build_settings_router(label, 845)?;
        let mut ids = Vec::new();
        let mut legend = BTreeMap::new();
        for i in 0..64i32 {
            let results = generate_column(
                ox + i % 8,
                oz + i / 8,
                layout,
                &terrain,
                &mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::plains_biomes(),
                &mut ColumnBlocks::new(layout),
                &mut FillWorker::default(),
            )
            .context("the column samples its biomes")?;
            for (blocks, _) in results.iter().flatten() {
                dump_section(blocks, &mut ids, &mut legend);
            }
        }
        std::fs::write(format!("{prefix}.{label}.bin"), &ids)?;
        let mut f = std::fs::File::create(format!("{prefix}.{label}.legend"))?;
        for (id, name) in legend {
            writeln!(f, "{id}\t{name}")?;
        }
        eprintln!("{label}: {} positions", ids.len() / 4);
    }
    Ok(())
}
