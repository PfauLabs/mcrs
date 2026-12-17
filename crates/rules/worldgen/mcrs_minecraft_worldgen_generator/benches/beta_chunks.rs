#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a benchmark has no caller to return an error to"
)]

use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
use mcrs_minecraft_worldgen_seed_map::{BetaBiomes, ColumnBiomes};
use mcrs_minecraft_worldgen_terrain::DensityBuffers;
use mcrs_minecraft_worldgen_terrain::FillCache;
use std::sync::{Arc, Barrier};
use std::time::Instant;

use mcrs_minecraft_biome::source::{BiomeSource, build_beta_lookup_table};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_carver::config::CarverConfig;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_seed_map::extent;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{
    BetaCaveBlockIds, apply_beta_carvers, apply_beta_surface, beta_surface_rng,
};
use mcrs_minecraft_worldgen_terrain::{CarverBiomeTable, SourceWindow};
use mcrs_minecraft_worldgen_terrain::{
    ColumnCarving, GenerationPlanner, PlanBuffers, PlanCarving, PlanInputs,
};
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;

fn build_beta_biome_source() -> BiomeSource {
    let mut names: Vec<String> = (0..11)
        .map(|i| format!("minecraft:land_biome_{i}"))
        .collect();
    names.sort();
    BiomeSource::Beta {
        land_biomes: std::array::from_fn(|i| {
            let name = format!("minecraft:land_biome_{i}");
            let number = names
                .iter()
                .position(|held| *held == name)
                .expect("a land biome");
            Id::checked(number as u16, names.len()).expect("an id of the eleven")
        }),
        lookup: Arc::new(build_beta_lookup_table()),
    }
}

fn window_of(
    terrain: &NoiseTerrain,
    world_seed: i64,
    table: &CarverBiomeTable,
    chunk_x: i32,
    chunk_z: i32,
) -> SourceWindow {
    let inputs = PlanInputs {
        router: &terrain.router,
        world_seed,
        height: extent(&terrain.router),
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

fn beta_biomes(source: &BiomeSource) -> BetaBiomes {
    let BiomeSource::Beta {
        land_biomes,
        lookup,
    } = source
    else {
        panic!("a Beta source");
    };
    BetaBiomes::new(land_biomes, lookup).unwrap()
}

fn beta_carvers(source: &BiomeSource) -> CarverBiomeTable {
    CarverBiomeTable::beta(&beta_biomes(source), |_| {
        Arc::from([CarverConfig::BetaCave])
    })
}

#[derive(Default, Clone, Copy)]
struct Stages {
    terrain: f64,
    surface: f64,
    caves: f64,
    pack: f64,
}

impl Stages {
    fn add(&mut self, other: Stages) {
        self.terrain += other.terrain;
        self.surface += other.surface;
        self.caves += other.caves;
        self.pack += other.pack;
    }
}

fn generate_chunk(
    column: &mut ColumnBlocks,
    layout: ColumnLayout,
    (chunk_x, chunk_z): (i32, i32),
    terrain: &NoiseTerrain,
    biome_source: &BiomeSource,
    carvers: &CarverBiomeTable,
) -> (f64, Stages) {
    let world_seed = terrain.router.world_seed as i64;
    let BiomeSource::Beta { lookup: land, .. } = biome_source else {
        panic!("the benchmark builds a Beta biome source");
    };
    let mut stages = Stages::default();
    let started = Instant::now();

    let t = Instant::now();
    let mut cells = AquiferCells::default();
    let mut fluid_ws = Workspace::new();
    let biome_palette = FillCache::default()
        .fill_column_dense_any(
            column,
            chunk_x,
            chunk_z,
            layout,
            terrain,
            &mut cells,
            &ColumnBiomes::Beta(beta_biomes(biome_source)),
            None,
            None,
            &mut DensityBuffers::default(),
            &mut fluid_ws,
            &mut BiomeBuffers::default(),
        )
        .expect("the column samples its biomes")
        .biomes;
    stages.terrain = t.elapsed().as_secs_f64() * 1000.0;

    let t = Instant::now();
    let mut rng = beta_surface_rng(chunk_x, chunk_z);
    apply_beta_surface(
        column,
        ColumnPos::new(chunk_x, chunk_z),
        terrain,
        land,
        corpus(),
        &mut rng,
        &mut Workspace::new(),
    );
    stages.surface = t.elapsed().as_secs_f64() * 1000.0;

    let window = window_of(terrain, world_seed, carvers, chunk_x, chunk_z);
    let t = Instant::now();
    apply_beta_carvers(
        column,
        chunk_x,
        chunk_z,
        world_seed,
        carvers,
        &window,
        extent(&terrain.router),
        &BetaCaveBlockIds::resolve(corpus()),
    );
    stages.caves = t.elapsed().as_secs_f64() * 1000.0;

    let t = Instant::now();
    let sections: Vec<_> = column.into_sections(&biome_palette);
    stages.pack = t.elapsed().as_secs_f64() * 1000.0;

    std::hint::black_box(&sections);
    (started.elapsed().as_secs_f64() * 1000.0, stages)
}

fn generate_range(
    seed: u64,
    side: i32,
    from: i32,
    to: i32,
    layout: ColumnLayout,
    start: Option<&Barrier>,
) -> (Vec<f64>, Stages, f64) {
    let terrain = build_settings_router("beta", seed).unwrap();
    let biome_source = build_beta_biome_source();
    let carvers = beta_carvers(&biome_source);
    let mut times = Vec::with_capacity((to - from).max(0) as usize * side.max(0) as usize);
    let mut stages = Stages::default();
    let mut column = ColumnBlocks::new(layout);
    if let Some(start) = start {
        start.wait();
    }
    let loop_start = Instant::now();
    for cx in from..to {
        for cz in 0..side {
            let (ms, s) = generate_chunk(
                &mut column,
                layout,
                (cx, cz),
                &terrain,
                &biome_source,
                &carvers,
            );
            times.push(ms);
            stages.add(s);
        }
    }
    (times, stages, loop_start.elapsed().as_secs_f64() * 1000.0)
}

fn report_content(layout: ColumnLayout, seed: u64) {
    let terrain = build_settings_router("beta", seed).unwrap();
    let biome_source = build_beta_biome_source();
    let mut column = ColumnBlocks::new(layout);
    let mut cells = AquiferCells::default();
    let mut fluid_ws = Workspace::new();
    let _ = FillCache::default()
        .fill_column_dense_any(
            &mut column,
            0,
            0,
            layout,
            &terrain,
            &mut cells,
            &ColumnBiomes::Beta(beta_biomes(&biome_source)),
            None,
            None,
            &mut DensityBuffers::default(),
            &mut fluid_ws,
            &mut BiomeBuffers::default(),
        )
        .expect("the column samples its biomes");
    let mut rng = beta_surface_rng(0, 0);
    apply_beta_surface(
        &mut column,
        ColumnPos::new(0, 0),
        &terrain,
        &build_beta_lookup_table(),
        corpus(),
        &mut rng,
        &mut Workspace::new(),
    );
    let world_seed = terrain.router.world_seed as i64;
    let carvers = beta_carvers(&biome_source);
    apply_beta_carvers(
        &mut column,
        0,
        0,
        world_seed,
        &carvers,
        &window_of(&terrain, world_seed, &carvers, 0, 0),
        extent(&terrain.router),
        &BetaCaveBlockIds::resolve(corpus()),
    );

    let mut non_air = 0u64;
    let mut per_section = Vec::new();
    for (section, section_y) in layout.section_ys().enumerate() {
        let mut count = 0u32;
        for cell in column.section_cells(section) {
            if *cell != mcrs_minecraft_chunk::VoxelId::default() {
                count += 1;
            }
        }
        non_air += u64::from(count);
        if count > 0 {
            per_section.push((section_y, count));
        }
    }
    println!("  non-empty sections: {per_section:?}");
    println!(
        "sections {:?}: {non_air} non-air blocks of {}",
        layout,
        layout.sections().get() as usize * 4096
    );
}

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    let side: i32 = args
        .first()
        .and_then(|a| a.parse().ok())
        .filter(|&v| v > 0)
        .unwrap_or(32);
    let threads: i32 = args
        .get(1)
        .and_then(|a| a.parse().ok())
        .filter(|&v| v > 0)
        .unwrap_or(1);
    let seed: u64 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(12345);

    if args.first().map(String::as_str) == Some("content") {
        let seed: u64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(12345);
        report_content(ColumnLayout::new(0, 8).expect("a column extent"), seed);
        report_content(
            ColumnLayout::new(-4, 24).expect("the overworld extent"),
            seed,
        );
        return;
    }

    let min_section: i32 = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(0);
    let section_count: u32 = args.get(4).and_then(|a| a.parse().ok()).unwrap_or(8);
    let layout = ColumnLayout::new(min_section, section_count).expect("a non-empty column extent");

    let _ = generate_range(seed, 4, -4, 0, layout, None);

    let mut times: Vec<f64> = Vec::new();
    let mut stages = Stages::default();
    let mut thread_walls: Vec<f64> = Vec::new();
    let start = Barrier::new(threads as usize);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let from = side * t / threads;
                let to = side * (t + 1) / threads;
                let start = &start;
                scope.spawn(move || generate_range(seed, side, from, to, layout, Some(start)))
            })
            .collect();
        for h in handles {
            let (t, s, thread_wall) = h.join().expect("worker");
            times.extend(t);
            stages.add(s);
            thread_walls.push(thread_wall);
        }
    });
    let wall = thread_walls.iter().copied().fold(0.0, f64::max);
    let mean_thread_wall = thread_walls.iter().sum::<f64>() / thread_walls.len() as f64;

    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = times.len();
    let sum: f64 = times.iter().sum();

    println!(
        "mcrs beta worldgen: {n} chunks, {threads} thread(s), seed {seed}, {} sections from {min_section}",
        layout.sections()
    );
    println!(
        "  wall        {wall:.1} ms (slowest worker; mean {mean_thread_wall:.1} ms, imbalance {:.1}%)",
        100.0 * (wall - mean_thread_wall) / wall,
    );
    println!("  throughput  {:.1} chunks/s", n as f64 / (wall / 1000.0));
    println!(
        "  per chunk   mean {:.3} ms | p50 {:.3} | p95 {:.3} | max {:.3}",
        sum / n as f64,
        times[n / 2],
        times[((n as f64 * 0.95) as usize).min(n - 1)],
        times[n - 1],
    );
    let per = |v: f64| v / n as f64;
    println!(
        "  stages      terrain {:.3} ms | surface {:.3} | caves {:.3} | pack {:.3}",
        per(stages.terrain),
        per(stages.surface),
        per(stages.caves),
        per(stages.pack),
    );
}
