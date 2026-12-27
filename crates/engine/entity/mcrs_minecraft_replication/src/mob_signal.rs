use bytes::Bytes;
use glam::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_protocol::{Result, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundEntityEvent, ClientboundSetEntityMotion,
    ClientboundSwingAnimation, ClientboundTakeItemEntity, ClientboundTeleportEntity,
};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_field::SwingAnimationKind;

use crate::encode::record;
use crate::player_data::Recipients;
use crate::wire_id::wire_id;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum MobSignal {
    Hurt {
        damage_type: u32,
    },
    Died,
    Removed,
    Drown,
    Taken {
        collector: EntityId,
        amount: i32,
    },
    Swing {
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    },
    Motion {
        velocity: DVec3,
    },
    Teleported {
        position: DVec3,
        velocity: DVec3,
        look: Look,
        on_ground: bool,
    },
}

impl MobSignal {
    #[must_use]
    pub const fn recipients(self) -> Recipients {
        match self {
            Self::Hurt { .. } | Self::Drown => Recipients::SelfAndObservers,
            Self::Died
            | Self::Removed
            | Self::Taken { .. }
            | Self::Swing { .. }
            | Self::Motion { .. }
            | Self::Teleported { .. } => Recipients::Observers,
        }
    }

    #[must_use]
    pub const fn precedes_removal(self) -> bool {
        !matches!(self, Self::Swing { .. })
    }

    pub fn encode(self, subject: EntityId) -> Result<Option<Bytes>> {
        let entity_id = wire_id(subject);
        let event = |entity_status| {
            record(&ClientboundEntityEvent {
                entity_id: entity_id.0,
                entity_status,
            })
        };
        let packet = match self {
            Self::Hurt { damage_type } => {
                let Ok(damage_type) = i32::try_from(damage_type) else {
                    tracing::warn!("the damage type {damage_type} of a hit has no id on the wire");
                    return Ok(None);
                };
                record(&ClientboundDamageEvent {
                    entity_id,
                    damage_type: VarInt(damage_type),
                    cause_entity_id: VarInt(0),
                    direct_entity_id: VarInt(0),
                    source_position: None,
                })?
            }
            Self::Died => event(ClientboundEntityEvent::DIED)?,
            Self::Removed => event(ClientboundEntityEvent::REMOVED)?,
            Self::Drown => event(ClientboundEntityEvent::DROWN)?,
            Self::Taken { collector, amount } => record(&ClientboundTakeItemEntity {
                item_id: entity_id,
                player_id: wire_id(collector),
                amount: VarInt(amount),
            })?,
            Self::Swing {
                hand,
                animation,
                duration,
            } => record(&ClientboundSwingAnimation {
                entity_id,
                hand,
                animation,
                duration: VarInt(duration),
            })?,
            Self::Motion { velocity } => record(&ClientboundSetEntityMotion {
                entity_id,
                velocity: LpVec3(velocity),
            })?,
            Self::Teleported {
                position,
                velocity,
                look,
                on_ground,
            } => record(&ClientboundTeleportEntity {
                entity_id,
                position,
                velocity,
                look,
                relatives: RelativeFlags::empty(),
                on_ground,
            })?,
        };
        Ok(Some(packet))
    }
}
