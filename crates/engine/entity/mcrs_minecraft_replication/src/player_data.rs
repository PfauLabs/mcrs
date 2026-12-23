use crate::attribute_state::AttributeState;
use crate::listing::Listing;
use crate::mob_signal::MobSignal;
use crate::player_entries::PlayerEntries;
use crate::pose::Pose;
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerData {
    Spawn(PlayerSpawn),
    Pose(Pose),
    GameMode(GameMode),
    Attribute(AttributeState),
    Entries(PlayerEntries),
    Swing {
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
        recipients: Recipients,
    },
    Signal(MobSignal),
    Listing(Listing),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerSpawn {
    pub viewer: ViewerId,
    pub uuid: Uuid,
    pub username: String,
    pub properties: Vec<Property>,
    pub pose: Pose,
    pub game_mode: GameMode,
    pub listing: Listing,
    pub attributes: Vec<AttributeState>,
    pub entries: PlayerEntries,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Recipients {
    #[default]
    Observers,
    SelfAndObservers,
}
