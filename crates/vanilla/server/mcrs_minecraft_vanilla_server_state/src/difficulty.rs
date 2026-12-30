use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input};
use mcrs_minecraft_core::{Difficulty, DifficultyEdit, WorldDifficulty};
use mcrs_minecraft_engine_shared::ServerEdit;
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
