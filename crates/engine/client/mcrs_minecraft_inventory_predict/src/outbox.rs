use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_inventory_client::StackNames;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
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
    CreativeSlot { slot: i16, stack: Option<ItemStack> },
}

pub(crate) fn with_length<'b>(
    stack: Option<&ItemStack>,
    names: &RegistryNames<'_>,
    bytes: &'b mut Vec<u8>,
) -> Option<WireStackWithLength<'b>> {
    WireStackWithLength::write(stack.map(ItemStack::as_template), names, bytes)
        .inspect_err(|error| tracing::warn!("a creative stack has no wire form: {error:?}"))
        .ok()
}

pub(crate) fn send_outbox(
    mut outbox: ResMut<Outbox>,
    names: StackNames,
    mut bytes: Local<Vec<u8>>,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
) {
    let Some(mut connection) = connection.and_then(|connection| connection.into_inner().writer())
    else {
        outbox.0.clear();
        return;
    };
    for outgoing in outbox.0.drain(..) {
        match outgoing {
            Outgoing::Click(packet) => connection.write_packet(&packet),
            Outgoing::Close(packet) => connection.write_packet(&packet),
            Outgoing::Action(packet) => connection.write_packet(&packet),
            Outgoing::CreativeSlot { slot, stack } => {
                let item = names
                    .names()
                    .and_then(|names| with_length(stack.as_ref(), &names, &mut bytes));
                if let Some(item) = item {
                    connection.write_packet(&ServerboundSetCreativeModeSlot { slot, item });
                }
            }
        }
    }
}
