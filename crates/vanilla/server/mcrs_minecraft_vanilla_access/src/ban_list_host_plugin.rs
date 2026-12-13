use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, Entity, On, Query, Res, ResMut};
use mcrs_minecraft_engine_access::{BanList, EditBans, EnforceBans};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_login::{LoginState, client_protocol, disconnect};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::ConnectionState;
use mcrs_minecraft_text::Text;

pub(crate) struct BanListHostPlugin;

impl Plugin for BanListHostPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BanList>();
        app.add_observer(apply_ban_edit);
        app.add_observer(enforce_bans);
    }
}

fn apply_ban_edit(edit: On<EditBans>, mut bans: ResMut<BanList>, mut commands: Commands) {
    if bans.apply(edit.event()) {
        bans.write_file();
        if matches!(*edit, EditBans::Add(_)) {
            commands.trigger(EnforceBans);
        }
    }
}

fn enforce_bans(
    _: On<EnforceBans>,
    bans: Res<BanList>,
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
        if bans.active(&profile.id).is_none() {
            continue;
        }
        tracing::info!(name = %profile.username, "disconnected: banned");
        disconnect(
            &mut con,
            client_protocol(state, login),
            Text::translate("multiplayer.disconnect.banned", Vec::new()),
        );
        commands.entity(connection).remove::<ServerSideConnection>();
    }
}
