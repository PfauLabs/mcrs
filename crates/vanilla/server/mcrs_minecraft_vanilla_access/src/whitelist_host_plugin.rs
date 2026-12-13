use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, Entity, On, Query, Res, ResMut};
use mcrs_minecraft_engine_access::{EditWhitelist, EnforceWhitelist, Whitelist};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_login::{LoginState, client_protocol, disconnect};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::ConnectionState;

use crate::check_access_lists::not_whitelisted_reason;

pub(crate) struct WhitelistHostPlugin;

impl Plugin for WhitelistHostPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Whitelist>();
        app.add_observer(apply_whitelist_edit);
        app.add_observer(enforce_whitelist);
    }
}

fn apply_whitelist_edit(
    edit: On<EditWhitelist>,
    mut whitelist: ResMut<Whitelist>,
    mut commands: Commands,
) {
    if whitelist.apply(edit.event()) {
        whitelist.write_file();
    }
    if !matches!(*edit, EditWhitelist::Add(_)) && whitelist.enforces() {
        commands.trigger(EnforceWhitelist);
    }
}

fn enforce_whitelist(
    _: On<EnforceWhitelist>,
    whitelist: Res<Whitelist>,
    mut connections: Query<(
        Entity,
        &mut ServerSideConnection,
        &ConnectionState,
        &GameProfile,
        Option<&LoginState>,
    )>,
    mut commands: Commands,
) {
    for (connection, mut con, &state, profile, login) in &mut connections {
        if whitelist.contains(&profile.id) {
            continue;
        }
        tracing::info!(name = %profile.username, "disconnected: not whitelisted");
        disconnect(
            &mut con,
            client_protocol(state, login),
            not_whitelisted_reason(),
        );
        commands.entity(connection).remove::<ServerSideConnection>();
    }
}
