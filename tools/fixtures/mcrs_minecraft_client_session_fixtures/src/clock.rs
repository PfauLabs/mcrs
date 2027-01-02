use bevy::app::App;
use bevy::ecs::entity::Entity;
use mcrs_minecraft_environment::{ClockTime, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundSetTime, ClockUpdate};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_wire::{VarInt, VarLong};

use crate::receive;

pub fn set_time(
    app: &mut App,
    connection: Entity,
    game_time: i64,
    clocks: &[(i32, i64, f32, f32)],
) -> anyhow::Result<()> {
    let clocks = clocks
        .iter()
        .map(|&(clock, total_ticks, partial_tick, rate)| ClockUpdate {
            clock: VarInt(clock),
            total_ticks: VarLong(total_ticks),
            partial_tick,
            rate,
        })
        .collect();
    receive(app, connection, &ClientboundSetTime { game_time, clocks })
}

#[must_use]
pub fn clock_time(app: &App, clock: Id<WorldClock>) -> Option<ClockTime> {
    app.world().resource::<WorldClocks>().get(clock).copied()
}
