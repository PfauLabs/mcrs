use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, On, Res, ResMut};
use mcrs_minecraft_engine_access::{EditWhitelist, EnforceWhitelist, Whitelist};

use mcrs_minecraft_engine_bus::DisconnectCause;

use crate::check_access_lists::{Connections, kick_where, not_whitelisted_reason};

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
    mut connections: Connections,
    mut commands: Commands,
) {
    kick_where(
        connections.reborrow(),
        commands.reborrow(),
        DisconnectCause::NotWhitelisted,
        &not_whitelisted_reason(),
        |profile| !whitelist.contains(&profile.id),
    );
}
