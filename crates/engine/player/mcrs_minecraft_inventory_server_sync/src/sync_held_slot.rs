use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::Changed;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetHeldSlot;
use mcrs_minecraft_wire::VarInt;

use crate::sent_selected::SentSelected;
use mcrs_minecraft_inventory_player::HOTBAR;
use mcrs_minecraft_inventory_server::InventoryInput;
use mcrs_minecraft_player_holders::HeldSlotResend;

pub(crate) fn held_slot_packet(
    session: PlayerSession,
    selected: &Selected,
) -> OutboundPlayerPacket {
    to(
        session,
        PacketPayload::SetHeldSlot(ClientboundSetHeldSlot {
            slot: VarInt(i32::from(selected.0)),
        }),
    )
}

pub(crate) fn note_client_selection(
    mut inputs: MessageReader<InventoryInput>,
    mut players: Query<&mut SentSelected>,
) {
    for input in inputs.read() {
        let &InventoryInput::SelectSlot { player, slot } = input else {
            continue;
        };
        if let Ok(slot) = u8::try_from(slot)
            && HOTBAR.contains(&u16::from(slot))
            && let Ok(mut sent) = players.get_mut(player)
        {
            sent.set_if_neq(SentSelected(slot));
        }
    }
}

pub(crate) fn sync_held_slot(
    mut players: Query<(&Owner, &Selected, &mut SentSelected), Changed<Selected>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    for (&Owner(session), selected, mut sent) in &mut players {
        if !sent.set_if_neq(SentSelected(selected.0)) {
            continue;
        }
        packets.write(held_slot_packet(session, selected));
    }
}

pub(crate) fn resend_held_slot(
    mut resends: MessageReader<HeldSlotResend>,
    mut players: Query<(&Owner, &Selected, &mut SentSelected)>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    for resend in resends.read() {
        let Ok((&Owner(session), selected, mut sent)) = players.get_mut(resend.player) else {
            continue;
        };
        sent.set_if_neq(SentSelected(selected.0));
        packets.write(held_slot_packet(session, selected));
    }
}
