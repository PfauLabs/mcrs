use bevy_ecs::bundle::Bundle;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::{
    ListedGameMode, PlayerFileState, SentAbilities, TeleportSync,
};
use mcrs_minecraft_engine_session::{Owner, PlayerSession, PlayerViewDistance, SentChunkView};
use mcrs_minecraft_engine_shared::{PlayerFlying, PlayerOpLevel};
use mcrs_minecraft_game_mode::{AbilitySpeeds, GameMode, PlayerGameMode};

use crate::minecraft_entity::EntityBundle;
use crate::op_level::AnnouncedOpLevel;

#[derive(Bundle)]
pub(crate) struct PlayerBundle {
    entity: EntityBundle,
    owner: Owner,
    marker: Player,
    chunk_view: SentChunkView,
    teleport_state: TeleportSync,
    view_distance: PlayerViewDistance,
    game_mode: PlayerGameMode,
    listed_game_mode: ListedGameMode,
    ability_speeds: AbilitySpeeds,
    sent_abilities: SentAbilities,
    flying: PlayerFlying,
    op_level: PlayerOpLevel,
    announced_op_level: AnnouncedOpLevel,
    file_state: PlayerFileState,
}

impl PlayerBundle {
    pub(crate) fn new(
        entity: EntityBundle,
        session: PlayerSession,
        game_mode: GameMode,
        op_level: PlayerOpLevel,
    ) -> Self {
        Self {
            entity,
            owner: Owner(session),
            marker: Player,
            chunk_view: SentChunkView::default(),
            teleport_state: TeleportSync::default(),
            view_distance: PlayerViewDistance::default(),
            game_mode: PlayerGameMode(game_mode),
            listed_game_mode: ListedGameMode(game_mode),
            ability_speeds: AbilitySpeeds::default(),
            sent_abilities: SentAbilities::default(),
            flying: PlayerFlying::default(),
            op_level,
            announced_op_level: AnnouncedOpLevel(op_level),
            file_state: PlayerFileState::default(),
        }
    }
}
