use bevy_ecs::world::World;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::CommandTargets;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{DefaultOpLevel, OpList, PlayerOpLevel};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};

pub(crate) struct PlayerSource {
    pub(crate) state: SourceState,
    pub(crate) mode: GameMode,
}

pub(crate) fn player_level(world: &World, player: PlayerSession) -> Option<CommandLevel> {
    let entry = world
        .get_resource::<CommandTargets>()?
        .players
        .get(player)?;
    let level = match entry.entity {
        Some(entity) => *world.get_entity(entity).ok()?.get::<PlayerOpLevel>()?,
        None => {
            let default = *world.get_resource::<DefaultOpLevel>()?;
            world
                .get_resource::<OpList>()?
                .level_of(&entry.uuid, default)
        }
    };
    Some(CommandLevel::from(level.clamped()))
}

pub(crate) fn player_source(world: &World, player: PlayerSession) -> Option<PlayerSource> {
    let targets = world.get_resource::<CommandTargets>()?;
    let entry = targets.players.get(player)?;
    let dimension = targets.dimensions.get(entry.dimension)?.label;
    let entity = world.get_entity(entry.entity?).ok()?;
    let level = player_level(world, player)?;
    Some(PlayerSource {
        state: SourceState::of_player(player, dimension, level, &entry.transform),
        mode: entity.get::<PlayerGameMode>()?.0,
    })
}
