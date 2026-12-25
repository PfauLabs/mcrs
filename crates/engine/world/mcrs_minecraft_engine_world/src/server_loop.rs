use bevy_app::prelude::*;
use bevy_app::{App, Plugin, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use bevy_asset::AssetPlugin;
use bevy_ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy_ecs::world::World;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::time::{Duration, Instant};

use crate::stage_hosts::StagePools;
use crate::world_placement::WorldPlacement;
use mcrs_minecraft_engine_tick::{LoopStats, TickPace};

pub struct VoxelServerPlugin {
    pub tick_rate: NonZeroU32,
    pub owns_task_pools: bool,
    pub asset_path: Option<String>,
    pub worlds: WorldPlacement,
    pub compute_threads: Option<NonZeroUsize>,
    pub background_threads: Option<NonZeroUsize>,
    pub stage_threads: Option<NonZeroUsize>,
    pub store_threads: Option<NonZeroUsize>,
}

impl Plugin for VoxelServerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.worlds);
        if self.worlds == WorldPlacement::Pool {
            app.insert_resource(StagePools::new(self.stage_threads, self.store_threads));
        }
        let compute_threads = match (self.compute_threads, self.worlds) {
            _ if !self.owns_task_pools => None,
            (Some(threads), _) => Some(threads.get()),
            (None, WorldPlacement::Inline) => Some(1),
            (None, _) => std::thread::available_parallelism()
                .ok()
                .map(NonZeroUsize::get),
        };
        let mut task_pool_options = TaskPoolOptions::default();
        if self.owns_task_pools {
            let background_threads = self.background_threads.map_or_else(
                || {
                    std::thread::available_parallelism()
                        .map_or(1, NonZeroUsize::get)
                        .saturating_sub(1)
                        .max(1)
                },
                NonZeroUsize::get,
            );
            task_pool_options.async_compute = TaskPoolThreadAssignmentPolicy {
                min_threads: background_threads,
                max_threads: background_threads,
                ..TaskPoolOptions::default().async_compute
            };
        }
        if let Some(threads) = compute_threads {
            task_pool_options.compute = TaskPoolThreadAssignmentPolicy {
                min_threads: threads,
                max_threads: threads,
                ..TaskPoolOptions::default().compute
            };
        }
        app.add_plugins(TaskPoolPlugin { task_pool_options });

        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });

        if !app.is_plugin_added::<TimePlugin>() {
            app.add_plugins(TimePlugin);
        }
        app.insert_resource(Time::<Fixed>::from_hz(f64::from(self.tick_rate.get())));
        app.insert_resource(TickPace::new(self.tick_rate.get()));
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        let mut assets = AssetPlugin {
            watch_for_changes_override: Some(false),
            ..AssetPlugin::default()
        };
        if let Some(path) = &self.asset_path {
            assets.file_path = path.clone();
        }
        app.add_plugins(assets);
    }

    fn cleanup(&self, app: &mut App) {
        if app.world().get_resource::<WorldPlacement>() == Some(&WorldPlacement::Inline) {
            run_schedules_on_one_thread(app.world_mut());
        }
    }
}

const MAX_BACKLOG: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Deadline {
    at: Instant,
    skipped_ticks: u64,
}

impl Deadline {
    fn on_time(at: Instant) -> Self {
        Self {
            at,
            skipped_ticks: 0,
        }
    }
}

fn next_deadline(previous: Instant, tick: Duration, at_once: bool, now: Instant) -> Deadline {
    if at_once {
        return Deadline::on_time(now);
    }
    let Some(next) = previous.checked_add(tick) else {
        return Deadline::on_time(now);
    };
    let behind = now.saturating_duration_since(next);
    if behind > MAX_BACKLOG {
        tracing::warn!(
            behind_ms = behind.as_millis() as u64,
            "the server cannot keep up; it skips the ticks it is behind"
        );
        let skipped = behind.as_nanos().checked_div(tick.as_nanos()).unwrap_or(0);
        return Deadline {
            at: now,
            skipped_ticks: u64::try_from(skipped).unwrap_or(u64::MAX),
        };
    }
    Deadline::on_time(next)
}

pub fn run_schedules_on_one_thread(world: &mut World) {
    let Some(mut schedules) = world.get_resource_mut::<Schedules>() else {
        return;
    };
    for (_, schedule) in schedules.iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
}

struct SendableApp(App);

// SAFETY: `App` is `!Send` only because of its boxed runner closure. `spawn_server_thread`
// replaces the runner with one that captures nothing before it wraps the `App`.
unsafe impl Send for SendableApp {}

impl SendableApp {
    fn into_inner(self) -> App {
        self.0
    }
}

pub fn spawn_server_thread(
    app: App,
    run: impl FnOnce(App) + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    let mut app = app;
    app.set_runner(|_| AppExit::Success);
    let app = SendableApp(app);
    std::thread::Builder::new()
        .name("voxel-server".to_string())
        .spawn(move || run(app.into_inner()))
}

pub fn run_server_loop(
    mut app: App,
    tick_rate: NonZeroU32,
    mut between_ticks: impl FnMut(&mut App),
    mut until: impl FnMut(&mut App, Instant),
) -> AppExit {
    let tick = Duration::from_nanos(1_000_000_000 / NonZeroU64::from(tick_rate));
    app.finish();
    app.cleanup();
    if let Some(exit) = app.should_exit() {
        return exit;
    }
    let mut next = Instant::now();
    loop {
        let start = Instant::now();
        if let Some(mut pace) = app.world_mut().get_resource_mut::<TickPace>() {
            pace.begin_tick();
        }
        app.update();
        let updated = start.elapsed();
        between_ticks(&mut app);
        let elapsed = start.elapsed();
        tracing::trace!(target: "mcrs_tick", micros = elapsed.as_micros() as u64);
        if let Some(exit) = app.should_exit() {
            return exit;
        }
        let nanos = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
        let (at_once, target) =
            app.world_mut()
                .get_resource_mut::<TickPace>()
                .map_or((false, tick), |mut pace| {
                    (
                        pace.end_tick(nanos),
                        Duration::from_nanos(pace.state().target_nanos()),
                    )
                });
        let deadline = next_deadline(next, target, at_once, Instant::now());
        next = deadline.at;
        if let Some(mut stats) = app.world_mut().get_resource_mut::<LoopStats>() {
            stats.update.observe(updated.as_secs_f64());
            stats
                .after_update
                .observe(elapsed.saturating_sub(updated).as_secs_f64());
            stats.count_skipped(deadline.skipped_ticks);
        }
        until(&mut app, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(50);

    #[test]
    fn a_late_wake_does_not_move_the_ticks_after_it() {
        let start = Instant::now();
        let first = next_deadline(start, TICK, false, start + Duration::from_millis(57)).at;
        assert_eq!(first, start + TICK);
        let second = next_deadline(first, TICK, false, first + Duration::from_millis(7)).at;
        assert_eq!(
            second,
            start + 2 * TICK,
            "the schedule stays on 50 ms steps"
        );
    }

    #[test]
    fn a_backlog_up_to_two_seconds_is_caught_up_and_a_longer_one_is_dropped() {
        let start = Instant::now();
        let late = start + Duration::from_millis(1500);
        assert_eq!(
            next_deadline(start, TICK, false, late),
            Deadline::on_time(start + TICK)
        );
        let stalled = start + Duration::from_secs(3);
        assert_eq!(
            next_deadline(start, TICK, false, stalled),
            Deadline {
                at: stalled,
                skipped_ticks: 59
            }
        );
        assert_eq!(
            next_deadline(start, TICK, true, late),
            Deadline::on_time(late)
        );
    }
}
