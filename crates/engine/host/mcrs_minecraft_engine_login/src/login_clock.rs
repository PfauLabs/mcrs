use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::prelude::{On, Query};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res, ResMut};
use mcrs_minecraft_protocol::ConnectionState;
use std::time::Duration;

const MAX_TICKS_BEFORE_LOGIN: u64 = 600;

#[derive(Resource, Default, Debug, Clone, Copy)]
pub(crate) struct ServerTicks(u64);

impl ServerTicks {
    pub(crate) fn elapsed(self) -> Duration {
        Duration::from_millis(self.0.saturating_mul(50))
    }

    fn advance(&mut self) {
        self.0 = self.0.saturating_add(1);
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct LoginStarted(u64);

impl LoginStarted {
    pub(crate) fn timed_out(self, ticks: ServerTicks) -> bool {
        ticks.0.saturating_sub(self.0) > MAX_TICKS_BEFORE_LOGIN
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "counts every server tick, and the login timeout measures its age against this count"
    )
)]
pub(crate) fn advance_server_ticks(mut ticks: ResMut<ServerTicks>) {
    ticks.advance();
}

pub(crate) fn start_login_clock(
    trigger: On<Add<ConnectionState>>,
    states: Query<&ConnectionState>,
    ticks: Res<ServerTicks>,
    mut commands: Commands,
) {
    let connection = trigger.event().entity;
    if states.get(connection) == Ok(&ConnectionState::Login) {
        commands.entity(connection).insert(LoginStarted(ticks.0));
    }
}
