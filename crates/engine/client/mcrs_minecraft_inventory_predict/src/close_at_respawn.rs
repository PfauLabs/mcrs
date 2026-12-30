use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_inventory_client::RemoteMenu;
use mcrs_minecraft_inventory_client::shows_inventory_menu;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundRespawn;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClose;

use crate::outbox::Outbox;
use crate::outbox::Outgoing;

pub(crate) fn close_at_respawn(
    _: On<Received<ClientboundRespawn>>,
    menus: Single<&Menus, With<PlayerHolders>>,
    remotes: Query<&RemoteMenu>,
    mut outbox: ResMut<Outbox>,
) {
    if shows_inventory_menu(&menus) {
        return;
    }
    if let Some(remote) = menus.open().and_then(|open| remotes.get(open).ok()) {
        outbox.0.push(Outgoing::Close(ServerboundContainerClose {
            container_id: VarInt(remote.container_id()),
        }));
    }
}
