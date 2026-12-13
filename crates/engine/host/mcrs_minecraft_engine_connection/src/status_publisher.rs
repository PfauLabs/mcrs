use bevy_app::App;
use bevy_ecs::change_detection::{DetectChanges, ResMut};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use mcrs_minecraft_network_server::{StatusFrames, StatusPlayers};
use std::time::{Duration, Instant};
use tracing::warn;

#[derive(Resource)]
pub struct StatusPublisher {
    frames: StatusFrames,
    players: StatusPlayers,
}

impl StatusPublisher {
    pub fn publish(&mut self, players: StatusPlayers) {
        self.players = players;
    }
}

#[derive(Resource)]
pub(crate) struct StatusClock {
    built_at: Instant,
}

const STATUS_PERIOD: Duration = Duration::from_secs(5);

pub(crate) fn insert_status(app: &mut App, frames: StatusFrames) {
    app.insert_resource(StatusPublisher {
        frames,
        players: StatusPlayers::default(),
    });
    app.insert_resource(StatusClock {
        built_at: Instant::now(),
    });
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn status_due(publisher: Res<StatusPublisher>, clock: Res<StatusClock>) -> bool {
    publisher.is_changed() || clock.built_at.elapsed() >= STATUS_PERIOD
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        mcrs::missed_set_if_neq,
        reason = "the status period counts wall-clock time for the server list, and each refresh stores a new instant"
    )
)]
pub(crate) fn refresh_status(publisher: Res<StatusPublisher>, mut clock: ResMut<StatusClock>) {
    clock.built_at = Instant::now();
    if let Err(error) = publisher.frames.publish(&publisher.players) {
        warn!("the status response was not rebuilt: {error:#}");
    }
}
