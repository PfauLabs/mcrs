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
    current: Option<Res<WorldDifficulty>>,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let Some(&WorldDifficulty(current)) = current.as_deref() else {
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
    let edit = DifficultyEdit::Set(requested);
    let Some(next) = current.apply(edit).filter(|&next| next != current) else {
        return Err(CommandFailure::translate(
            "commands.difficulty.failure",
            vec![TranslateArg::Text(display_name(current.difficulty()))],
        ));
    };
    output.effect(&mut changes, ServerEdit::Difficulty(edit));
    output.success(
        &call.invocation,
        Text::translate(
            "commands.difficulty.success",
            vec![display_name(next.difficulty())],
        ),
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

type Requesters<'w, 's> =
    Query<'w, 's, (&'static PlayerOpLevel, &'static GameProfile), With<Owner>>;

fn request_difficulty(
    event: On<Received<ServerboundChangeDifficulty>>,
    players: Requesters,
    owner: Option<Res<WorldHost>>,
    commands: Commands,
) {
    if let Some(difficulty) = event
        .packet()
        .and_then(|packet| Difficulty::from_id(packet.difficulty.0))
    {
        queue_request(
            event.entity,
            DifficultyEdit::Request(difficulty),
            &players,
            owner.as_deref(),
            commands,
        );
    }
}

fn request_lock(
    event: On<Received<ServerboundLockDifficulty>>,
    players: Requesters,
    owner: Option<Res<WorldHost>>,
    commands: Commands,
) {
    if let Some(packet) = event.packet() {
        let edit = if packet.locked {
            DifficultyEdit::Lock
        } else {
            DifficultyEdit::Unlock
        };
        queue_request(event.entity, edit, &players, owner.as_deref(), commands);
    }
}

fn queue_request(
    player: Entity,
    edit: DifficultyEdit,
    players: &Requesters,
    owner: Option<&WorldHost>,
    mut commands: Commands,
) {
    let Ok((&op_level, profile)) = players.get(player) else {
        return;
    };
    let permitted = op_level.clamped() >= PlayerOpLevel::GAMEMASTERS
        || owner.is_some_and(|owner| owner.id == profile.id);
    if permitted {
        let edit = ServerEdit::Difficulty(edit);
        commands.queue(move |world: &mut World| edit_server(world, edit));
    } else if let DifficultyEdit::Request(difficulty) = edit {
        tracing::warn!(
            "player {} tried to change the difficulty to {difficulty} without permission",
            profile.username
        );
    }
}
