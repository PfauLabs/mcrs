use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, On, Res, ResMut};
use mcrs_minecraft_engine_access::{BanList, EditBans, EnforceBans};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_text::Text;

use crate::check_access_lists::OnlinePlayers;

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

fn enforce_bans(_: On<EnforceBans>, bans: Res<BanList>, mut players: OnlinePlayers) {
    let reason = Text::translate("multiplayer.disconnect.banned", Vec::new());
    players.disconnect_where(DisconnectCause::Banned, &reason, |profile| {
        bans.active(&profile.id).is_some()
    });
}
