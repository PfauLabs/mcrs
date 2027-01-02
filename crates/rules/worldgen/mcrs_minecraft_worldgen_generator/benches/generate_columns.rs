#![expect(
    clippy::unwrap_used,
    reason = "a benchmark has no caller to return an error to"
)]
use criterion::{Criterion, criterion_group, criterion_main};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::FillWorker;
use mcrs_minecraft_worldgen_terrain::generate_column;
use mcrs_voxel::BlockPos;
use mcrs_voxel::LocalPos;
use std::hint::black_box;

use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;

fn layout() -> ColumnLayout {
    ColumnLayout::new(-4, 24).unwrap()
}

fn checksum(label: &str, terrain: &mcrs_minecraft_worldgen_density_router::NoiseTerrain) {
    let y = layout();
    let mut checksum = 0u64;
    for i in 0..4 {
        let results = generate_column(
            i,
            -i,
            y,
            terrain,
            &mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::plains_biomes(),
            &mut ColumnBlocks::new(y),
            &mut FillWorker::default(),
        )
        .unwrap();
        for (blocks, _) in results.iter().flatten() {
            for y in 0..16 {
                for z in 0..16 {
                    for x in 0..16 {
                        let id = blocks.get_local(LocalPos::from(BlockPos::new(x, y, z)));
                        checksum = checksum
                            .wrapping_mul(1099511628211)
                            .wrapping_add(u64::from(id.0));
                    }
                }
            }
        }
    }
    println!("[{label}] checksum={checksum:#x}");
}

fn bench_settings(c: &mut Criterion, label: &str) {
    let terrain = build_settings_router(label, 845).unwrap();
    checksum(label, &terrain);

    let y = layout();
    let mut group = c.benchmark_group("generate_column");
    group.sample_size(10);
    group.bench_function(label, |b| {
        let mut i = 0i32;
        b.iter(|| {
            let (cx, cz) = (i % 8, i / 8);
            i = (i + 1) % 64;
            black_box(generate_column(
                cx,
                cz,
                y,
                &terrain,
                &mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::plains_biomes(),
                &mut ColumnBlocks::new(y),
                &mut FillWorker::default(),
            ))
            .unwrap()
        });
    });
    group.finish();
}

fn bench_beta(c: &mut Criterion) {
    bench_settings(c, "beta");
}

fn bench_overworld(c: &mut Criterion) {
    bench_settings(c, "overworld");
}

criterion_group!(benches, bench_beta, bench_overworld);
criterion_main!(benches);
