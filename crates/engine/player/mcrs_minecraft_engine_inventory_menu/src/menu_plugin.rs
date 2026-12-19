use bevy_app::App;
use bevy_app::Plugin;

use crate::EntryPressed;
use crate::HolderMenus;
use crate::close_on_holder_removal::close_on_holder_removal;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HolderMenus>()
            .add_message::<EntryPressed>()
            .add_observer(close_on_holder_removal);
    }
}
