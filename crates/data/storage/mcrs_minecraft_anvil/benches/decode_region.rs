use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use mcrs_minecraft_anvil::{PaletteLookup, Properties, parse_chunk};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_fixtures::fixture;

#[path = "../tests/it/region_chunks.rs"]
mod region_chunks;

struct Names;

impl Names {
    fn id(name: &str, properties: Properties<'_>) -> u32 {
        let mut id = name.len() as u32;
        for (key, value) in properties.iter() {
            id = id
                .wrapping_mul(31)
                .wrapping_add((key.len() + value.len()) as u32);
        }
        id
    }
}

impl PaletteLookup<VoxelId> for Names {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<VoxelId> {
        Some(VoxelId(Self::id(name, properties) as u16))
    }
}

impl PaletteLookup<u8> for Names {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<u8> {
        Some(Self::id(name, properties) as u8)
    }
}

#[expect(
    clippy::expect_used,
    reason = "the workspace fixture must parse; a broken fixture invalidates every measurement"
)]
fn bench_decode(c: &mut Criterion) {
    let chunks: Result<Vec<_>, _> = region_chunks::region_chunks().collect();
    let chunks = chunks.expect("the workspace fixture must encode");

    let mut group = c.benchmark_group("anvil_decode");
    group.throughput(Throughput::Elements(
        (region_chunks::CHUNKS * region_chunks::SECTIONS_PER_CHUNK * 4096) as u64,
    ));
    group.sample_size(20);

    group.bench_function("parse_region", |b| {
        b.iter(|| {
            for nbt in &chunks {
                black_box(
                    parse_chunk(nbt, &mut Names, &mut Names, |_| true).expect("fixture parses"),
                );
            }
        });
    });

    let full = fixture("vanilla_chunk").file("chunk_full.nbt").bytes();
    group.throughput(Throughput::Elements(1));
    group.bench_function("parse_full_chunk", |b| {
        b.iter(|| {
            parse_chunk(black_box(&full), &mut Names, &mut Names, |_| true)
                .expect("the full chunk parses")
        });
    });

    group.finish();
}

criterion_group!(benches, bench_decode);
criterion_main!(benches);
