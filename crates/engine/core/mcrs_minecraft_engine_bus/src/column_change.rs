use bevy_ecs::message::Message;
use bevy_math::DVec3;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::outbound::PacketPayload;

#[derive(Message, Clone, Debug)]
pub struct ColumnChange {
    pub column: ColumnPos,
    pub payload: PacketPayload,
    pub audience: ColumnAudience,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnAudience {
    Everyone,
    Holders {
        except: Option<PlayerSession>,
        near: Option<BlockPos>,
    },
    Newcomers,
}

impl ColumnAudience {
    #[must_use]
    pub fn reaches(self, holder: PlayerSession, position: impl FnOnce() -> Option<DVec3>) -> bool {
        match self {
            Self::Everyone => true,
            Self::Holders { except, near } => {
                except != Some(holder)
                    && near.is_none_or(|pos| position().is_some_and(|at| hears_event(pos, at)))
            }
            Self::Newcomers => false,
        }
    }

    #[must_use]
    pub fn is_logged(self) -> bool {
        match self {
            Self::Everyone | Self::Newcomers => true,
            Self::Holders { .. } => false,
        }
    }
}

const EVENT_RANGE_SQUARED: f64 = 64.0 * 64.0;

fn hears_event(pos: BlockPos, position: DVec3) -> bool {
    let corner = DVec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    corner.distance_squared(position) < EVENT_RANGE_SQUARED
}
