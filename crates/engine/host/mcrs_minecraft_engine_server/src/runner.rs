use bevy_app::{App, AppExit};
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bridge::run_pending_flush;
use mcrs_minecraft_engine_cells as cells;
use mcrs_minecraft_engine_edge::{self as edge, Answers, TickWake, deliver_answers};
use mcrs_minecraft_engine_tick::LoopStats;
use std::num::NonZeroU32;
use std::time::Instant;

pub const DEFAULT_TPS: NonZeroU32 = match NonZeroU32::new(20) {
    Some(tps) => tps,
    None => NonZeroU32::MIN,
};

pub fn run_server_loop(app: App) -> AppExit {
    run_server_loop_with(app, |_| {})
}

pub fn run_server_loop_with(app: App, after_tick: fn(&mut World)) -> AppExit {
    mcrs_minecraft_engine_world::run_server_loop(
        app,
        DEFAULT_TPS,
        |app| {
            between_ticks(app);
            after_tick(app.world_mut());
        },
        drain_until,
    )
}

pub fn between_ticks(app: &mut App) {
    take_dim_outputs(app.world_mut());
    drain_dim_despawn_queue(app);
    drain_dim_spawn_queue(app);
}

pub fn take_dim_outputs(world: &mut World) {
    let output = cells::take_dim_outputs(world);
    edge::receive_dim_outputs(world);
    edge::receive_dim_lifecycle(world);
    cells::apply_dim_edits(world, output);
}

pub fn drain_dim_spawn_queue(app: &mut App) {
    cells::drain_dim_spawn_queue(app);
    edge::receive_dim_lifecycle(app.world_mut());
}

pub fn drain_dim_despawn_queue(app: &mut App) {
    let closing = cells::drain_dim_despawn_queue(app);
    edge::disconnect_players(app.world_mut(), &closing);
}

pub fn drain_until(app: &mut App, deadline: Instant) {
    loop {
        let started = Instant::now();
        drain(app);
        if let Some(mut stats) = app.world_mut().get_resource_mut::<LoopStats>() {
            stats.between_ticks.observe(started.elapsed().as_secs_f64());
        }
        let woken = app
            .world_mut()
            .get_resource_or_init::<TickWake>()
            .wait(deadline);
        if !woken {
            return;
        }
    }
}

pub fn drain(app: &mut App) {
    let world = app.world_mut();
    deliver_answers(world, Answers::Ready);
    run_pending_flush(world);
}
