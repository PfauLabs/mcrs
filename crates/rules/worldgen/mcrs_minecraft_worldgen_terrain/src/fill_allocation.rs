use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::LazyLock;

use crate::{FillBuffers, FillCache, FillWorker};
use mcrs_minecraft_worldgen_corpus_fixtures::support::{build_beta_router, build_settings_router};
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct CountingAllocator;

fn count() {
    let _ = ALLOCATIONS.try_with(|allocations| allocations.set(allocations.get() + 1));
}

// SAFETY: each method forwards to `System` with the arguments it received.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller upholds the contract of `GlobalAlloc::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller upholds the contract of `GlobalAlloc::alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: the caller upholds the contract of `GlobalAlloc::realloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller upholds the contract of `GlobalAlloc::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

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
    y_sections: &[i32],
    (x, z): (i32, i32),
) {
    let FillWorker { buffers, cache } = worker;
    let FillBuffers {
        density,
        fluid,
        cells,
        ..
    } = buffers;
    let filled = cache.fill_column_blocks(
        column, x, z, y_sections, terrain, cells, None, density, fluid,
    );
    std::hint::black_box(&filled.tops);
}

fn assert_warm_fills_allocate_nothing(terrain: &NoiseTerrain, y_sections: &[i32]) {
    let mut worker = FillWorker {
        buffers: FillBuffers::default(),
        cache: FillCache::with_capacity(CACHE_COLUMNS),
    };
    let mut column = ColumnBlocks::new(&[]);
    for x in -WARM_RADIUS..WARM_RADIUS {
        for z in -WARM_RADIUS..WARM_RADIUS {
            fill(&mut worker, &mut column, terrain, y_sections, (x, z));
        }
    }
    for at in MEASURED_COLUMNS {
        ALLOCATIONS.with(|allocations| allocations.set(0));
        fill(&mut worker, &mut column, terrain, y_sections, at);
        let allocations = ALLOCATIONS.with(Cell::get);
        assert_eq!(allocations, 0, "column {at:?} allocated");
    }
}

#[test]
fn a_warm_overworld_fill_allocates_nothing_per_column() {
    let y_sections: Vec<i32> = (-4..20).collect();
    assert_warm_fills_allocate_nothing(&OVERWORLD, &y_sections);
}

#[test]
fn a_warm_beta_fill_allocates_nothing_per_column() {
    let y_sections: Vec<i32> = (0..8).collect();
    assert_warm_fills_allocate_nothing(&BETA, &y_sections);
}
