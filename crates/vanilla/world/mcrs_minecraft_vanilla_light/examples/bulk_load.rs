//! Measures what a bulk world load costs the light engine, batch by batch.

use anyhow::Context;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy_app::{App, Last, TaskPoolPlugin};
use bevy_ecs::schedule::ScheduleLabel;
use mcrs_engine_link::Placement;
use mcrs_minecraft_chunk::{ChunkBlocks, PalettedContainer, SectionStates, VoxelId};
use mcrs_minecraft_light_engine::block::{LightProperties, LightRegistry};
use mcrs_minecraft_light_engine::epoch::LightUpdate;
use mcrs_minecraft_light_engine::level::LightBounds;
use mcrs_minecraft_light_engine::queue::{LightQueue, Priority};
use mcrs_minecraft_light_engine::region::Influence;
use mcrs_minecraft_light_engine::world::{Edit, LightWorld};
use mcrs_minecraft_vanilla_light::{COLUMNS_PER_ROUND, LightBudget, LightLink, LightPlugin};
use mcrs_voxel::{BlockStateId, ColumnPos, SectionPos};
use rayon::prelude::*;

fn filled(block: VoxelId) -> anyhow::Result<SectionStates> {
    let state = BlockStateId::checked(block.0, 2).context("no such block in the example table")?;
    Ok(PalettedContainer::Homogeneous(state))
}
const AIR: VoxelId = VoxelId(0);
const STONE: VoxelId = VoxelId(1);

fn registry() -> Arc<LightRegistry> {
    Arc::new(LightRegistry::new(vec![
        LightProperties::AIR,
        LightProperties::SOLID,
    ]))
}

fn arg<T: std::str::FromStr>(n: usize) -> Option<T> {
    std::env::args().nth(n).and_then(|a| a.parse().ok())
}

/// Loads the edits through the light stage of an app, as a server does.
fn load_through_app(edits: Vec<Edit>, bounds: LightBounds) {
    let mut app = App::new();
    app.add_plugins(TaskPoolPlugin::default())
        .insert_resource(LightLink::open(
            LightWorld::new(registry(), bounds),
            Placement::Thread,
        ))
        .add_plugins(LightPlugin {
            publish: Last.intern(),
        });
    let limit = COLUMNS_PER_ROUND;
    {
        let mut light = app.world_mut().resource_mut::<LightLink>();
        for edit in edits {
            light.push(edit);
        }
    }
    let mut tick = 0usize;
    let mut worst = Duration::ZERO;
    let mut worst_at = 0usize;
    let mut first = Duration::ZERO;
    let started = Instant::now();
    loop {
        let ran = Instant::now();
        app.update();
        let took = ran.elapsed();
        tick += 1;
        if tick == 1 {
            first = took;
        }
        if took > worst {
            worst = took;
            worst_at = tick;
        }
        if app.world().resource::<LightLink>().is_idle() {
            break;
        }
        std::thread::yield_now();
    }
    println!(
        "app.update() with the light stage at {limit} columns per round: settled after \
         {tick} updates, {:?} wall, first update {first:?}, worst update {worst:?} \
         (update {worst_at})",
        started.elapsed()
    );
}

/// The lighting work of the edits and the ticks that admitted them. The work of a column cannot
/// reach the queue before the tick that admits it, so each projection carries these ticks.
struct Intake {
    work: Vec<(ColumnPos, Influence)>,
    ticks: usize,
    origin_tick: usize,
}

impl Intake {
    fn run(world: &mut LightWorld, edits: Vec<Edit>, sections_per_column: usize) -> Self {
        let per_tick: usize = std::env::var("LIGHT_INTAKE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if per_tick == 0 {
            let applied = Instant::now();
            let work = world.apply_edits(edits);
            println!(
                "apply_edits (block writes + sky floor scans): {:?} for {} influences\n",
                applied.elapsed(),
                work.len()
            );
            return Self {
                work,
                ticks: 0,
                origin_tick: 0,
            };
        }

        let per_intake = per_tick * sections_per_column;
        let origin_tick = edits
            .iter()
            .position(|edit| edit.column() == ColumnPos::new(0, 0))
            .map_or(0, |index| index / per_intake + 1);
        let mut rest = edits;
        let mut work = Vec::new();
        let mut intake_wall = Duration::ZERO;
        let mut worst_intake = Duration::ZERO;
        let mut ticks = 0usize;
        while !rest.is_empty() {
            let tail = rest.split_off(per_intake.min(rest.len()));
            let applied = Instant::now();
            work.extend(world.apply_edits(rest));
            intake_wall += applied.elapsed();
            worst_intake = worst_intake.max(applied.elapsed());
            ticks += 1;
            rest = tail;
        }
        println!(
            "apply_edits at {per_tick} columns per tick: {ticks} ticks, {intake_wall:?} \
             total, {:?} mean, {worst_intake:?} worst single call, for {} influences\n",
            intake_wall / ticks as u32,
            work.len()
        );
        Self {
            work,
            ticks,
            origin_tick,
        }
    }
}

/// The sections of the columns in `radius`, with one layer of stone.
fn flat_world(radius: i32, bounds: LightBounds) -> anyhow::Result<Vec<Edit>> {
    let air = ChunkBlocks::new(filled(AIR)?);
    let stone = ChunkBlocks::new(filled(STONE)?);

    let mut edits = Vec::new();
    for x in -radius..=radius {
        for z in -radius..=radius {
            for y in bounds.min_section_y..=bounds.max_section_y {
                let blocks = if y == 0 { stone.clone() } else { air.clone() };
                edits.push(Edit::LoadSection {
                    entity: 0,
                    pos: SectionPos::new(x, y, z),
                    blocks,
                });
            }
        }
    }
    Ok(edits)
}

fn queued(work: Vec<(ColumnPos, Influence)>) -> LightQueue {
    let mut queue = LightQueue::default();
    // `by_distance` mirrors what the send queue wants: nearest first. Without it
    // every column carries DEFAULT_PRIORITY and the BTreeSet degenerates to
    // ColumnPos order, i.e. x-major raster across the whole world.
    let by_distance = std::env::var("LIGHT_PRIORITY").as_deref() == Ok("distance");
    for (column, influence) in work {
        if by_distance {
            let d = column.distance_squared(ColumnPos::new(0, 0));
            queue.push_with_priority(
                column,
                influence,
                d.clamp(0, i32::from(Priority::MAX)) as Priority,
            );
        } else {
            queue.push(column, influence);
        }
    }
    println!(
        "queue order: {}\n",
        if by_distance {
            "by distance to the player"
        } else {
            "DEFAULT_PRIORITY for everything (the pre-fix ordering)"
        }
    );
    queue
}

/// The wall time of one stage.
#[derive(Default)]
struct Wall {
    total: Duration,
    worst: Duration,
}

impl Wall {
    fn add(&mut self, time: Duration) {
        self.total += time;
        self.worst = self.worst.max(time);
    }
}

/// What the epochs cost until the queue was empty.
struct Drained {
    batch: usize,
    tick: usize,
    total: Duration,
    worst: Duration,
    worst_tick: Duration,
    worst_cells: usize,
    drain: Wall,
    prepare: Wall,
    publish: Wall,
    origin_batch: Option<usize>,
}

impl Drained {
    /// Runs the epochs in the budget until the queue is empty.
    fn run(
        world: &mut LightWorld,
        queue: &mut LightQueue,
        budget: u64,
        in_flight: usize,
        sections_per_column: usize,
    ) -> Self {
        println!(
            "{:>4}  {:>5}  {:>9}  {:>12}  {:>7}  {:>10}",
            "tick", "batch", "influx", "area_cells", "cols", "job"
        );

        let started = Instant::now();
        let mut tick = 0usize;
        let mut batch = 0usize;
        let mut origin_batch: Option<usize> = None;
        let mut worst = Duration::ZERO;
        let mut worst_tick = Duration::ZERO;
        let mut worst_cells = 0usize;
        let mut drain = Wall::default();
        let mut prepare = Wall::default();
        let mut publish = Wall::default();
        while !queue.is_empty() {
            tick += 1;

            // Exactly what `dispatch_epoch` does: fill the concurrency window with
            // batches that avoid each other's fields, then let them run together.
            let drained = Instant::now();
            let taken = queue.drain_batches(budget, &[], in_flight);
            drain.add(drained.elapsed());
            let mut jobs = Vec::new();
            for taken in taken {
                batch += 1;
                let origin_here = taken.iter().any(|i| {
                    ColumnPos::from(i.core.min).x == 0 && ColumnPos::from(i.core.min).z == 0
                });
                if origin_here && origin_batch.is_none() {
                    origin_batch = Some(batch);
                }
                let influences = taken.len();
                let prepared = Instant::now();
                let job = world.prepare_batch(taken);
                prepare.add(prepared.elapsed());
                let Some(job) = job else {
                    continue;
                };
                jobs.push((batch, influences, job));
            }
            if jobs.is_empty() {
                break;
            }

            let dispatched = Instant::now();
            let updates: Vec<(usize, usize, Duration, LightUpdate)> = jobs
                .into_par_iter()
                .map(|(index, influences, job)| {
                    let ran = Instant::now();
                    let update = job.run();
                    (index, influences, ran.elapsed(), update)
                })
                .collect();
            let tick_wall = dispatched.elapsed();
            worst_tick = worst_tick.max(tick_wall);

            let mut publish_tick = Duration::ZERO;
            for (index, influences, job_wall, update) in updates {
                let stats = update.stats;
                worst = worst.max(job_wall);
                worst_cells = worst_cells.max(stats.area_cells);
                if index <= 12 || index % 25 == 0 {
                    println!(
                        "{tick:>4}  {index:>5}  {influences:>9}  {:>12}  {:>7}  {:>10?}",
                        stats.area_cells,
                        influences / sections_per_column,
                        job_wall
                    );
                }
                let published = Instant::now();
                world.apply(update);
                publish_tick += published.elapsed();
            }
            publish.add(publish_tick);
        }

        Self {
            batch,
            tick,
            total: started.elapsed(),
            worst,
            worst_tick,
            worst_cells,
            drain,
            prepare,
            publish,
            origin_batch,
        }
    }

    fn report(self, in_flight: usize, intake_ticks: usize, origin_tick: usize) {
        let Self {
            batch,
            tick,
            total,
            worst,
            worst_tick,
            worst_cells,
            drain,
            prepare,
            publish,
            origin_batch,
        } = self;
        println!(
            "\n{batch} batches over {tick} ticks, {total:?} total, worst job {worst:?}, \
         worst tick {worst_tick:?}, largest field {worst_cells} cells"
        );
        println!(
            "queue drain on the main thread: {:?} total, {:?} mean per tick, {:?} worst tick",
            drain.total,
            drain.total / tick as u32,
            drain.worst
        );
        println!(
            "prepare_batch on the main thread: {:?} total over {batch} batches, {:?} mean, {:?} worst",
            prepare.total,
            prepare.total / batch as u32,
            prepare.worst
        );
        println!(
            "publish on the main thread: {:?} total, {:?} mean per tick, {:?} worst tick",
            publish.total,
            publish.total / tick as u32,
            publish.worst
        );
        println!(
            "a 20 tps server publishes at most {in_flight} epochs per tick: {:.1}s of wall clock at \
         best ({intake_ticks} intake ticks, {tick} drain ticks)",
            (intake_ticks + tick) as f64 * 0.05
        );
        match origin_batch {
            Some(n) => println!(
                "the player's own column (0,0) was admitted by intake tick {origin_tick} and \
             lit in batch {n}/{batch} => it waits {:.1}s at 20 tps",
                (origin_tick + n.div_ceil(in_flight)) as f64 * 0.05
            ),
            None => println!("the player's own column (0,0) was never lit"),
        }
    }
}

fn main() -> anyhow::Result<()> {
    let radius: i32 = arg(1).unwrap_or(16);
    let defaults = LightBudget::default();
    let budget: u64 = arg(2).unwrap_or(defaults.cells_per_epoch);
    let in_flight: usize = arg(3).unwrap_or(defaults.epochs_in_flight);

    let bounds = LightBounds::new(-4, 19);
    let sections_per_column = (bounds.max_section_y - bounds.min_section_y + 1) as usize;
    let mut world = LightWorld::new(registry(), bounds);

    let edits = flat_world(radius, bounds)?;
    let columns = edits.len() / sections_per_column;
    let side = radius * 2 + 1;
    println!(
        "loading {columns} columns ({side}x{side}), {} sections, budget {budget} cells per epoch, \
         {in_flight} epochs in flight",
        edits.len()
    );

    if std::env::var("LIGHT_APP").is_ok() {
        load_through_app(edits, bounds);
        return Ok(());
    }

    let intake = Intake::run(&mut world, edits, sections_per_column);
    let mut queue = queued(intake.work);

    Drained::run(
        &mut world,
        &mut queue,
        budget,
        in_flight,
        sections_per_column,
    )
    .report(in_flight, intake.ticks, intake.origin_tick);
    Ok(())
}
