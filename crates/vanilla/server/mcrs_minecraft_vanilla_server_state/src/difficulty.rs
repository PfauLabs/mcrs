use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_command_graph::{BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback,
};
use mcrs_minecraft_core::{Difficulty, DifficultyEdit};
use mcrs_minecraft_engine_channel::edit_server;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{
    GameProfile, PlayerOpLevel, ServerEdit, WorldDifficulty, WorldHost,
};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChangeDifficulty, ServerboundLockDifficulty,
};
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Option<Difficulty>>,
) -> Result<(), BuildError> {
    let difficulty = registrar
        .literal(NodeId::ROOT, "difficulty")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .runs(None)
        .in_any_world()
        .id()?;
    for value in Difficulty::ALL {
        registrar
            .literal(difficulty, value.name())
            .runs(Some(value))
            .in_any_world()
            .id()?;
    }
    Ok(())
}

pub(crate) fn run(
    In(call): In<Call<Option<Difficulty>, ()>>,
    world_difficulty: Option<Res<WorldDifficulty>>,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let Some(&WorldDifficulty(current)) = world_difficulty.as_deref() else {
        return Err(CommandFailure::failed());
    };
    let Some(requested) = call.branch else {
        output.success(
            &call.invocation,
            Text::translate(
                "commands.difficulty.query",
                vec![display_name(current.difficulty())],
            ),
            Feedback::Source,
        );
        return Ok(current.difficulty().id());
    };
    let resolved = current.resolve(requested);
    if resolved == current.difficulty() {
        return Err(CommandFailure::translate(
            "commands.difficulty.failure",
            vec![TranslateArg::Text(display_name(resolved))],
        ));
    }
    output.effect(
        &mut changes,
        ServerEdit::Difficulty(DifficultyEdit::Set(requested)),
    );
    output.success(
        &call.invocation,
        Text::translate("commands.difficulty.success", vec![display_name(resolved)]),
        Feedback::SourceAndOperators,
    );
    Ok(0)
}

fn display_name(difficulty: Difficulty) -> Text {
    Text::translate(difficulty.translation_key(), vec![])
}

#[derive(Clone)]
pub(crate) struct DifficultyRequestsPlugin;

impl Plugin for DifficultyRequestsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(request_difficulty)
            .add_observer(request_lock);
    }
}

fn may_set_difficulty(
    op_level: PlayerOpLevel,
    profile: &GameProfile,
    owner: Option<&WorldHost>,
) -> bool {
    op_level.clamped() >= PlayerOpLevel::GAMEMASTERS
        || owner.is_some_and(|owner| owner.0 == profile.id)
}

fn request_difficulty(
    event: On<Received<ServerboundChangeDifficulty>>,
    players: Query<(&PlayerOpLevel, &GameProfile), With<Owner>>,
    owner: Option<Res<WorldHost>>,
    mut commands: Commands,
) {
    let Some(difficulty) = event
        .packet()
        .and_then(|packet| Difficulty::from_id(packet.difficulty.0))
    else {
        return;
    };
    let Ok((&op_level, profile)) = players.get(event.entity) else {
        return;
    };
    if !may_set_difficulty(op_level, profile, owner.as_deref()) {
        tracing::warn!(
            "player {} tried to change the difficulty to {difficulty} without permission",
            profile.username
        );
        return;
    }
    let edit = ServerEdit::Difficulty(DifficultyEdit::Request(difficulty));
    commands.queue(move |world: &mut World| edit_server(world, edit));
}

fn request_lock(
    event: On<Received<ServerboundLockDifficulty>>,
    players: Query<(&PlayerOpLevel, &GameProfile), With<Owner>>,
    owner: Option<Res<WorldHost>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((&op_level, profile)) = players.get(event.entity) else {
        return;
    };
    if may_set_difficulty(op_level, profile, owner.as_deref()) {
        let edit = ServerEdit::Difficulty(DifficultyEdit::Lock(packet.locked));
        commands.queue(move |world: &mut World| edit_server(world, edit));
    }
}
