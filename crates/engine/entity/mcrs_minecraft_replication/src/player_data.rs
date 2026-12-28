use crate::attribute_state::AttributeState;
use crate::entry_bytes::EntryBytes;
use crate::mob_signal::MobSignal;
use crate::player_entries::PlayerEntries;
use crate::pose::Pose;
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugTypes;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerData {
    Spawn(PlayerSpawn),
    Pose(Pose),
    Attribute(AttributeState),
    Entries(PlayerEntries),
    Reported(PlayerEntryReport),
    Swing {
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
        recipients: Recipients,
    },
    Signal(MobSignal),
    SpawnProfile(Option<PlayerProfile>),
    DebugReceiver(DebugReceiver),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugReceiver {
    pub types: DebugTypes,
    pub operator: OperatorStatus,
}

impl DebugReceiver {
    #[must_use]
    pub fn receives(&self, kind: DebugType) -> bool {
        self.operator == OperatorStatus::Operator && self.types.contains(kind)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorStatus {
    Operator,
    NotOperator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerSpawn {
    pub viewer: ViewerId,
    pub uuid: Uuid,
    pub pose: Pose,
    pub spawn_profile: Option<PlayerProfile>,
    pub attributes: Vec<AttributeState>,
    pub entries: PlayerEntries,
    pub held: EntryBytes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerEntryReport {
    pub changed: EntryBytes,
    pub held: EntryBytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerProfile {
    pub username: String,
    pub properties: ProfileProperties,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Recipients {
    #[default]
    Observers,
    SelfAndObservers,
}
