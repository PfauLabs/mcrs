use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call,
};
use mcrs_minecraft_core::{Difficulty, DifficultyEdit, WorldDifficulty};
use mcrs_minecraft_engine_channel::edit_server;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, PlayerOpLevel, ServerEdit, WorldHost};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChangeDifficulty, ServerboundLockDifficulty,
};
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

struct Requested(Difficulty);

impl Input for Requested {
    type At<'a> = Requested;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("difficulty", |difficulty| {
        let mut difficulty = difficulty
            .requires(CommandLevel::Gamemasters)
            .in_any_world()
            .runs(query);
        for value in Difficulty::ALL {
            difficulty
                .literal(value.name())
                .in_any_world()
                .runs_with(set, move |(), _| Requested(value));
        }
    });
}

fn query(
    call: Call,
    current: Option<Res<WorldDifficulty>>,
    mut output: CommandOutput,
) -> CommandResult {
    let Some(&current) = current.as_deref() else {
        return Err(CommandFailure::failed());
    };
    output.success(
        call.invocation,
        Text::translate(
            "commands.difficulty.query",
            vec![display_name(current.difficulty())],
        ),
        Feedback::Source,
    );
    Ok(current.difficulty().id())
}

fn set(
    call: Call<Requested>,
    current: Option<Res<WorldDifficulty>>,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let Some(&current) = current.as_deref() else {
        return Err(CommandFailure::failed());
    };
    let Requested(requested) = call.input;
    let edit = DifficultyEdit::Set(requested);
    let Some(next) = current.apply(edit).filter(|&next| next != current) else {
        return Err(CommandFailure::translate(
            "commands.difficulty.failure",
            vec![TranslateArg::Text(display_name(current.difficulty()))],
        ));
    };
    output.effect(&mut changes, ServerEdit::Difficulty(edit));
    output.success(
        call.invocation,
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
    } else {
        tracing::debug!(player = %profile.username, ?edit, "a difficulty request without permission is ignored");
    }
}
