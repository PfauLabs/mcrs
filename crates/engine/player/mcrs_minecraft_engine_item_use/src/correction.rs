use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::{Selected, SlotRef, SlotResend};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::LIVING_FLAGS;

use crate::active_use::ActiveUse;
use crate::hand_slot::hand_slot;

#[derive(EntityEvent, Clone, Copy, Debug)]
pub(crate) struct Correction {
    #[event_target]
    pub(crate) entity: Entity,
    pub(crate) hand: Hand,
}

pub(crate) fn correct_prediction(
    correction: On<Correction>,
    users: Query<(&Owner, &ActiveUse, Option<&Selected>)>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    let Correction { entity, hand } = *correction.event();
    let Ok((&Owner(session), active, selected)) = users.get(entity) else {
        return;
    };
    let packet = ClientboundSetEntityData {
        entity_id: VarInt(player_network_id(session)),
        metadata: Metadata(vec![MetadataEntry {
            index: LIVING_FLAGS,
            value: MetaDataValue::Byte(active.living_flags().cast_signed()),
        }]),
    };
    send_own_entity_state(&mut packets, session, &packet, "living flags");
    commands.trigger(SlotResend {
        slot: SlotRef {
            holder: entity,
            index: hand_slot(selected, hand),
        },
    });
}
