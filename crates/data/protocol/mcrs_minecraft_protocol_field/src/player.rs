use crate::GlobalPos;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::OptGameMode;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_wire::{Decode, Encode};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct PlayerSpawnInfo {
    pub dimension_type_id: Id<DimensionType>,
    pub dimension: ResourceKeyBuf<Dimension>,
    pub game_mode: GameMode,
    pub prev_game_mode: OptGameMode,
    pub is_flat: bool,
    pub last_depth_location: Option<GlobalPos>,
    pub portal_cooldown: VarInt,
    pub sea_level: VarInt,
}

impl PlayerSpawnInfo {
    pub fn new(
        dimension_type_id: Id<DimensionType>,
        dimension: ResourceKeyBuf<Dimension>,
        game_mode: GameMode,
    ) -> Self {
        Self {
            dimension_type_id,
            dimension,
            game_mode,
            prev_game_mode: OptGameMode::default(),
            is_flat: true,
            last_depth_location: None,
            portal_cooldown: VarInt(0),
            sea_level: VarInt(63),
        }
    }
}

#[derive(Clone, Debug, Copy, PartialEq, Encode, Decode)]
pub enum PlayerAction {
    StartDestroyBlock,
    ChangeDestroyDirection,
    AbortDestroyBlock,
    StopDestroyBlock,
    DropAllItems,
    DropItem,
    ReleaseUseItem,
    CancelUseItem,
    SwapItemWithOffhand,
    Stab,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Encode, Decode)]
pub enum HumanoidArm {
    Left,
    Right,
}

#[derive(Copy, Clone, Debug, Encode, Decode)]
pub struct CommandArgumentSignature<'a> {
    pub argument_name: Bounded<&'a str, 16>,
    pub signature: &'a [u8; 256],
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ChatSession<'a> {
    pub session_id: Uuid,
    pub expires_at: i64,
    pub public_key: Bounded<&'a [u8], 512>,
    pub key_signature: Bounded<&'a [u8], 4096>,
}

#[derive(Copy, Clone, Debug, Encode, Decode)]
pub struct MessageSignature {
    pub offset: VarInt,
    pub acknowledged: [u8; 3],
    pub checksum: u8,
}

impl MessageSignature {
    #[must_use]
    pub fn has_no_signed_message(&self) -> bool {
        self.offset.0 == 0 && self.acknowledged == [0; 3] && self.checksum <= 1
    }
}
