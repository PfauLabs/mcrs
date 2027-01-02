use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{On, ResMut};
use mcrs_minecraft_engine_access::{EditWhitelist, Whitelist};

pub(crate) struct WhitelistHostPlugin;

impl Plugin for WhitelistHostPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(apply_whitelist_edit);
    }
}

fn apply_whitelist_edit(edit: On<EditWhitelist>, mut whitelist: ResMut<Whitelist>) {
    if whitelist.apply(edit.event()) {
        whitelist.write_file();
    }
}
