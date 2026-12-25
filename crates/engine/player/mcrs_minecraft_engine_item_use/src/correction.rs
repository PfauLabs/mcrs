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
use mcrs_minecraft_engine_slots::{Selected, SlotRef, SlotResend};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::LIVING_FLAGS;

use crate::active_use::ActiveUse;
use crate::hand_slot::hand_slot;

const HOTBAR_SLOTS: u16 = 9;
const OFF_HAND_BIT: u16 = 1 << HOTBAR_SLOTS;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MispredictedSlots {
    stopped: u16,
    used: u16,
}

impl MispredictedSlots {
    #[must_use]
    pub(crate) fn with_stopped(self, slot: u16) -> Self {
        Self {
            stopped: self.stopped | bit(slot),
            ..self
        }
    }

    #[must_use]
    pub(crate) fn with_used(self, slot: u16) -> Self {
        Self {
            used: self.used | bit(slot),
            ..self
        }
    }

    const fn to_correct(self, in_use: u16) -> u16 {
        self.stopped | self.used & !in_use
    }
}

fn bit(slot: u16) -> u16 {
    if slot == OFF_HAND {
        OFF_HAND_BIT
    } else {
        1_u16.checked_shl(u32::from(slot)).unwrap_or_default() & (OFF_HAND_BIT - 1)
    }
}

fn slots(bits: u16) -> impl Iterator<Item = u16> {
    (0..HOTBAR_SLOTS)
        .filter(move |slot| bits >> slot & 1 == 1)
        .chain((bits & OFF_HAND_BIT != 0).then_some(OFF_HAND))
}

type Corrected<'a> = (
    Entity,
    &'a Owner,
    &'a ActiveUse,
    Option<&'a Selected>,
    &'a mut MispredictedSlots,
);

pub(crate) fn correct_predictions(
    mut users: Populated<Corrected, Changed<MispredictedSlots>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    for (holder, &Owner(session), active, selected, mut mispredicted) in &mut users {
        let in_use = active
            .get()
            .map_or(0, |item| bit(hand_slot(selected, item.hand)));
        let wrong = mispredicted.to_correct(in_use);
        mispredicted.set_if_neq(MispredictedSlots::default());
        if wrong == 0 {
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
        for index in slots(wrong) {
            commands.trigger(SlotResend {
                slot: SlotRef { holder, index },
            });
        }
    }
}
