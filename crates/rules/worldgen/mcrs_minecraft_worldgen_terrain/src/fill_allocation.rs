use mcrs_minecraft_volume::ColumnLayout;
use std::sync::LazyLock;

use crate::{FillBuffers, FillCache, FillWorker};
use mcrs_minecraft_worldgen_corpus_fixtures::support::{build_beta_router, build_settings_router};
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_test_alloc::{CountingAllocator, allocations};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

static OVERWORLD: LazyLock<NoiseTerrain> =
    LazyLock::new(|| build_settings_router("overworld", 845).unwrap());
static BETA: LazyLock<NoiseTerrain> = LazyLock::new(|| build_beta_router().unwrap());

const CACHE_COLUMNS: usize = 32;
const WARM_RADIUS: i32 = 16;
const MEASURED_COLUMNS: [(i32, i32); 4] = [(17, 3), (18, 3), (-19, 5), (3, 20)];

fn fill(
    worker: &mut FillWorker,
    column: &mut ColumnBlocks,
    terrain: &NoiseTerrain,
    layout: ColumnLayout,
    (x, z): (i32, i32),
) {
    let FillWorker { buffers, cache } = worker;
    let FillBuffers {
        density,
        fluid,
        cells,
        ..
    } = buffers;
    let filled =
        cache.fill_column_blocks(column, x, z, layout, terrain, cells, None, density, fluid);
    std::hint::black_box(&filled.tops);
}

fn assert_warm_fills_allocate_nothing(terrain: &NoiseTerrain, layout: ColumnLayout) {
    let mut worker = FillWorker {
        buffers: FillBuffers::default(),
        cache: FillCache::with_capacity(CACHE_COLUMNS),
    };
    let mut column = ColumnBlocks::new(layout);
    for x in -WARM_RADIUS..WARM_RADIUS {
        for z in -WARM_RADIUS..WARM_RADIUS {
            fill(&mut worker, &mut column, terrain, layout, (x, z));
        }
    }
    for at in MEASURED_COLUMNS {
        let before = allocations();
        fill(&mut worker, &mut column, terrain, layout, at);
        assert_eq!(allocations() - before, 0, "column {at:?} allocated");
    }
}

#[test]
fn a_warm_overworld_fill_allocates_nothing_per_column() {
    let layout = ColumnLayout::new(-4, 24).expect("the overworld extent");
    assert_warm_fills_allocate_nothing(&OVERWORLD, layout);
}

#[test]
fn a_warm_beta_fill_allocates_nothing_per_column() {
    let layout = ColumnLayout::new(0, 8).expect("eight sections");
    assert_warm_fills_allocate_nothing(&BETA, layout);
}
