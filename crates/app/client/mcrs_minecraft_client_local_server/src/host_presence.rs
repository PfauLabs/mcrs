use bevy::prelude::*;
use mcrs_minecraft_engine_shared::{GameProfile, WorldHost};
use mcrs_minecraft_vanilla_chat::{JoinAnnouncement, LeaveAnnouncement};

pub(crate) struct HostPresencePlugin;

impl Plugin for HostPresencePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(hide_host_join)
            .add_observer(hide_host_leave);
    }
}

fn hide_host_join(
    mut join: On<JoinAnnouncement>,
    host: Res<WorldHost>,
    profiles: Query<&GameProfile>,
) {
    if is_host(profiles.get(join.entity).ok(), &host) {
        join.message = None;
    }
}

fn hide_host_leave(
    mut leave: On<LeaveAnnouncement>,
    host: Res<WorldHost>,
    profiles: Query<&GameProfile>,
) {
    if is_host(profiles.get(leave.entity).ok(), &host) {
        leave.message = None;
    }
}

fn is_host(profile: Option<&GameProfile>, host: &WorldHost) -> bool {
    profile.is_some_and(|profile| profile.id == host.id)
}
