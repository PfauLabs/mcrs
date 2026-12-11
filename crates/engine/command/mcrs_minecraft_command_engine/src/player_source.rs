use bevy_ecs::prelude::{Query, With};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::CommandTargets;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};

pub(crate) type PlayerLevels<'w, 's> =
    Query<'w, 's, (&'static PlayerOpLevel, &'static PlayerGameMode), With<Player>>;

pub(crate) struct PlayerSource {
    pub(crate) state: SourceState,
    pub(crate) mode: GameMode,
}

pub(crate) fn player_source(
    targets: &CommandTargets,
    levels: &PlayerLevels,
    player: PlayerSession,
) -> Option<PlayerSource> {
    let entry = targets.players.get(player)?;
    let dimension = targets.dimensions.get(entry.dimension)?.label;
    let (&op_level, mode) = levels.get(entry.entity?).ok()?;
    let level = CommandLevel::from(op_level.clamped());
    Some(PlayerSource {
        state: SourceState::of_player(player, dimension, level, &entry.transform),
        mode: mode.0,
    })
}
