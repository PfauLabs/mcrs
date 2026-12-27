use bevy_app::App;
use bevy_app::Plugin;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_bus::disconnect;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_packet_events::Malformed;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_server::ApplyInventoryInput;
use mcrs_minecraft_inventory_server::ClaimedSlot;
use mcrs_minecraft_inventory_server::InventoryInput;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_player_holders::HandAction;
use mcrs_minecraft_player_holders::PickBlockRequest;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClick;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClose;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPickItemFromBlock;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCarriedItem;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryDecodePlugin;

impl Plugin for InventoryDecodePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<InventoryInput>()
            .add_observer(pick_item_from_block)
            .add_observer(set_carried_item)
            .add_observer(decode_click)
            .add_observer(decode_hand_action)
            .add_observer(close_container)
            .add_observer(set_creative_mode_slot);
    }
}

fn close_container(received: On<Received<ServerboundContainerClose>>, mut commands: Commands) {
    if received.packet().is_none() {
        return;
    }
    commands.queue(ApplyInventoryInput(InventoryInput::Close {
        player: received.entity,
    }));
}

fn decode_click(received: On<Received<ServerboundContainerClick>>, mut commands: Commands) {
    let Some(packet) = received.packet() else {
        return;
    };
    let changed = (packet.changed_slots.0.into_iter())
        .map(|(index, stack)| ClaimedSlot {
            index,
            view: SlotView::Hashed(stack.map(Box::new)),
        })
        .collect();
    commands.queue(ApplyInventoryInput(InventoryInput::Click {
        player: received.entity,
        container_id: packet.container_id.0,
        state_id: packet.state_seqno.0,
        click: packet.click,
        changed,
        carried: SlotView::Hashed(packet.carried_item.map(Box::new)),
    }));
}

fn decode_hand_action(
    received: On<Received<ServerboundPlayerAction>>,
    players: Query<(), With<UnloadedClient>>,
    mut commands: Commands,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    if players.contains(received.entity) {
        return;
    }
    let action = match packet.action {
        PlayerAction::DropItem => HandAction::DropOne,
        PlayerAction::DropAllItems => HandAction::DropStack,
        PlayerAction::SwapItemWithOffhand => HandAction::SwapHands,
        _ => return,
    };
    commands.queue(ApplyInventoryInput(InventoryInput::Hand {
        player: received.entity,
        action,
    }));
}

fn set_carried_item(
    received: On<Received<ServerboundSetCarriedItem>>,
    health: Query<&Health>,
    mut commands: Commands,
) {
    if health
        .get(received.entity)
        .is_ok_and(|health| !health.has_health())
    {
        return;
    }
    let Some(packet) = received.packet() else {
        return;
    };
    commands.queue(ApplyInventoryInput(InventoryInput::SelectSlot {
        player: received.entity,
        slot: packet.slot,
    }));
}

fn set_creative_mode_slot(
    received: On<Received<ServerboundSetCreativeModeSlot>>,
    table: Res<ItemTable>,
    registries: Res<CurrentRegistries>,
    health: Query<&Health>,
    owners: Query<&Owner>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    if health
        .get(received.entity)
        .is_ok_and(|health| !health.has_health())
    {
        return;
    }
    let Some(packet) = received.packet() else {
        return;
    };
    let unlimited = NbtBudget {
        bytes: u64::MAX,
        tags: u64::MAX,
    };
    let read = mcrs_minecraft_nbt::with_nbt_budget(unlimited, || {
        let names = RegistryNames::new(&registries, &table);
        let stack = packet.item.read(&names)?;
        Ok::<_, WireError>(stack.map(|stack| ItemStack::normalize(stack, &names)))
    });
    let Ok(Ok(stack)) = read else {
        if let Ok(&Owner(session)) = owners.get(received.entity) {
            packets.write(disconnect(
                session,
                DisconnectCause::MalformedPacket,
                Malformed::undecodable::<ServerboundSetCreativeModeSlot>().reason(),
            ));
        }
        return;
    };
    commands.queue(ApplyInventoryInput(InventoryInput::CreativeSet {
        player: received.entity,
        slot: packet.slot,
        stack,
    }));
}

fn pick_item_from_block(
    received: On<Received<ServerboundPickItemFromBlock>>,
    unloaded: Query<(), With<UnloadedClient>>,
    health: Query<&Health>,
    mut commands: Commands,
) {
    if unloaded.contains(received.entity)
        || health
            .get(received.entity)
            .is_ok_and(|health| !health.has_health())
    {
        return;
    }
    let Some(packet) = received.packet() else {
        return;
    };
    commands.trigger(PickBlockRequest {
        player: received.entity,
        pos: packet.pos,
        include_data: packet.include_data,
    });
}
