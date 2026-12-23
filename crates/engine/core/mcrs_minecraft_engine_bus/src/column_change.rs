use bevy_ecs::message::Message;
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
