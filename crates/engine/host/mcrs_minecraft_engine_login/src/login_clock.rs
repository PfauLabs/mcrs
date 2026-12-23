use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::prelude::{On, Query};
use bevy_ecs::system::{Commands, Res};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_protocol::ConnectionState;
use std::time::Duration;

const MAX_TICKS_BEFORE_LOGIN: u64 = 600;
const TICK_MILLIS: u64 = 50;

pub(crate) fn elapsed(clock: BirthClock) -> Duration {
    Duration::from_millis(clock.0.saturating_mul(TICK_MILLIS))
}

#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct LoginStarted(u64);

impl LoginStarted {
    pub(crate) fn timed_out(self, clock: BirthClock) -> bool {
        clock.0.saturating_sub(self.0) > MAX_TICKS_BEFORE_LOGIN
    }
}

pub(crate) fn start_login_clock(
    trigger: On<Add<ConnectionState>>,
    states: Query<&ConnectionState>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    let connection = trigger.event().entity;
    if states.get(connection) == Ok(&ConnectionState::Login) {
        commands
            .entity(connection)
            .try_insert(LoginStarted(clock.0));
    }
}
