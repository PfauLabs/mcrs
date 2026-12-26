use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_protocol::game::ClientboundStartConfiguration;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundRespawn;

use crate::container_close::container_close;
use crate::leave_world::leave_world;
use crate::open_screen::open_screen;
use crate::slot_packets::container_set_content;
use crate::slot_packets::container_set_slot;
use crate::slot_packets::set_cursor_item;
use crate::slot_packets::set_player_inventory;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryClientPlugin;

impl Plugin for InventoryClientPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(open_screen)
            .add_observer(container_set_content)
            .add_observer(container_set_slot)
            .add_observer(set_cursor_item)
            .add_observer(set_player_inventory)
            .add_observer(leave_world::<ClientboundRespawn>)
            .add_observer(leave_world::<ClientboundStartConfiguration>)
            .add_observer(container_close);
    }
}
