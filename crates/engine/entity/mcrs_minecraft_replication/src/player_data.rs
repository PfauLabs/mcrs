use bytes::Bytes;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item::component::SwingAnimationKind;
use mcrs_minecraft_protocol_field::Hand;

use crate::attribute_state::AttributeState;
use crate::mob_signal::MobSignal;
use crate::player_entries::PlayerEntries;
use crate::player_spawn::PlayerSpawn;
use crate::pose::Pose;
use crate::swing_recipients::SwingRecipients;

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerData {
    Spawn(PlayerSpawn),
    Pose(Pose),
    GameMode(GameMode),
    Joined(Bytes),
    Left(Bytes),
    Attribute(AttributeState),
    Entries(PlayerEntries),
    Swing {
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
        recipients: SwingRecipients,
    },
    Signal(MobSignal),
    Hide,
    Show,
}
