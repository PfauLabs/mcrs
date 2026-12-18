use bevy_ecs::message::Message;
use bevy_ecs::prelude::Resource;
use bytes::{BufMut, Bytes, BytesMut};
use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundRemoveEntities,
};
use mcrs_minecraft_protocol_field::{ByteAngle, LpVec3};
use uuid::Uuid;

pub const LIGHTNING_LIFETIME_TICKS: u32 = 10;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct LightningSpawned {
    pub entity_id: i32,
    pub position: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveLightningBolt {
    pub entity_id: i32,
    pub remaining_ticks: u32,
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveLightningBolts(pub Vec<ActiveLightningBolt>);

impl ActiveLightningBolts {
    pub fn track(&mut self, entity_id: i32, lifetime_ticks: u32) {
        self.0.push(ActiveLightningBolt {
            entity_id,
            remaining_ticks: lifetime_ticks.max(1),
        });
    }

    pub fn tick_expired(&mut self) -> Vec<i32> {
        let mut expired = Vec::new();
        self.0.retain_mut(|bolt| {
            bolt.remaining_ticks = bolt.remaining_ticks.saturating_sub(1);
            if bolt.remaining_ticks == 0 {
                expired.push(bolt.entity_id);
                false
            } else {
                true
            }
        });
        expired
    }
}

pub fn encode_lightning_bolt(entity_id: i32, uuid: Uuid, position: DVec3) -> Option<Bytes> {
    let packet = ClientboundAddEntity {
        id: VarInt(entity_id),
        uuid,
        kind: EntityType::LightningBolt,
        pos: position,
        movement: LpVec3(DVec3::ZERO),
        pitch: ByteAngle(0),
        yaw: ByteAngle(0),
        head_yaw: ByteAngle(0),
        data: VarInt(0),
    };
    let mut buffer = BytesMut::new().writer();
    if let Err(error) = packet.encode_with_id(&mut buffer) {
        tracing::warn!("lightning bolt packet did not encode: {error}");
        return None;
    }
    Some(buffer.into_inner().freeze())
}

pub fn encode_remove_entities(entity_ids: &[i32]) -> Option<Bytes> {
    if entity_ids.is_empty() {
        return None;
    }
    let packet = ClientboundRemoveEntities {
        entity_ids: entity_ids.iter().copied().map(VarInt).collect(),
    };
    let mut buffer = BytesMut::new().writer();
    if let Err(error) = packet.encode_with_id(&mut buffer) {
        tracing::warn!("remove entities packet did not encode: {error}");
        return None;
    }
    Some(buffer.into_inner().freeze())
}
