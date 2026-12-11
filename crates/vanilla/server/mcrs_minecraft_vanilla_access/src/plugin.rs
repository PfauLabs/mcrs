use bevy_app::{App, Plugin};
use core::fmt::Display;
use mcrs_minecraft_command_effects::AppCommandsExt;
use mcrs_minecraft_engine_access::{BanList, Whitelist};

use crate::ban_list_host_plugin::BanListHostPlugin;
use crate::check_access_lists::check_access_lists;
use crate::whitelist_host_plugin::WhitelistHostPlugin;
use crate::{ban, op, whitelist};

#[derive(Default)]
pub struct AccessPlugin {
    pub whitelist: Whitelist,
    pub banlist: BanList,
}

impl Plugin for AccessPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.whitelist.clone());
        app.insert_resource(self.banlist.clone());
        app.add_plugins((WhitelistHostPlugin, BanListHostPlugin));
        app.add_observer(check_access_lists);
    }
}

pub struct AccessCommandsPlugin;

impl Plugin for AccessCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Whitelist>();
        app.init_resource::<BanList>();
        app.add_command_effect(whitelist::apply)
            .add_command_effect(ban::apply)
            .add_command_effect(op::apply);
        report("ban", app.add_command(ban::build, ban::run));
        report("op", app.add_command(op::build, op::run));
        report(
            "whitelist",
            app.add_command(whitelist::build, whitelist::run),
        );
    }
}

fn report<T, E: Display>(name: &str, result: Result<T, E>) {
    if let Err(error) = result {
        tracing::error!("{name}: {error}");
    }
}
