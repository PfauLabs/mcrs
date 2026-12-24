use alloc::vec;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::Changed;
use bevy_ecs::system::{Commands, Populated};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::{SlotRef, SlotResend};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::LIVING_FLAGS;

use crate::active_use::ActiveUse;

const HOTBAR_SLOTS: u16 = 9;
const OFF_HAND_BIT: u16 = 1 << HOTBAR_SLOTS;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MispredictedSlots(u16);

impl MispredictedSlots {
    #[must_use]
    pub(crate) fn with_slot(self, slot: u16) -> Self {
        let bit = if slot == OFF_HAND {
            OFF_HAND_BIT
        } else {
            1_u16.checked_shl(u32::from(slot)).unwrap_or_default() & (OFF_HAND_BIT - 1)
        };
        Self(self.0 | bit)
    }

    fn slots(self) -> impl Iterator<Item = u16> {
        (0..HOTBAR_SLOTS)
            .filter(move |slot| self.0 >> slot & 1 == 1)
            .chain((self.0 & OFF_HAND_BIT != 0).then_some(OFF_HAND))
    }
}

pub(crate) fn correct_predictions(
    mut users: Populated<
        (Entity, &Owner, &ActiveUse, &mut MispredictedSlots),
        Changed<MispredictedSlots>,
    >,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    for (holder, &Owner(session), active, mut mispredicted) in &mut users {
        let wrong = *mispredicted;
        if !mispredicted.set_if_neq(MispredictedSlots::default()) {
            continue;
        }
        let packet = ClientboundSetEntityData {
            entity_id: VarInt(player_network_id(session)),
            metadata: Metadata(vec![MetadataEntry {
                index: LIVING_FLAGS,
                value: MetaDataValue::Byte(active.living_flags().cast_signed()),
            }]),
        };
        send_own_entity_state(&mut packets, session, &packet, "living flags");
        for index in wrong.slots() {
            commands.trigger(SlotResend {
                slot: SlotRef { holder, index },
            });
        }
    }
}
