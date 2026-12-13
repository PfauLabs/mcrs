use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use mcrs_minecraft_client_connection::ClientConnection;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClick;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClose;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;

#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct Outbox(pub(crate) Vec<Outgoing>);

pub(crate) fn outbox_has_packets(outbox: Res<Outbox>) -> bool {
    !outbox.0.is_empty()
}

#[derive(Clone, Debug)]
pub(crate) enum Outgoing {
    Click(ServerboundContainerClick),
    Close(ServerboundContainerClose),
    Action(ServerboundPlayerAction),
    CreativeSlot(ServerboundSetCreativeModeSlot),
}

pub(crate) fn send_outbox(
    mut outbox: ResMut<Outbox>,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
) {
    let Some((mut connection, _)) = connection
        .map(Single::into_inner)
        .filter(|(_, state)| **state == ConnectionState::Game)
    else {
        outbox.0.clear();
        return;
    };
    for outgoing in outbox.0.drain(..) {
        match outgoing {
            Outgoing::Click(packet) => connection.write_packet(&packet),
            Outgoing::Close(packet) => connection.write_packet(&packet),
            Outgoing::Action(packet) => connection.write_packet(&packet),
            Outgoing::CreativeSlot(packet) => connection.write_packet(&packet),
        }
    }
}
