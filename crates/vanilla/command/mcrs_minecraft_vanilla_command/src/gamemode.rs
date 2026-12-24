use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::GameModeArgument;
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector};
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Worlds,
};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, SelfSource, VanillaContext, VanillaNodesExt,
    parsed_targets_or_self,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetGameMode {
    pub player: PlayerSession,
    pub mode: GameMode,
}

struct Order<'a> {
    mode: GameMode,
    target: Option<Selector<'a>>,
}

impl Input for Order<'_> {
    type At<'a> = Order<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("gamemode", |gamemode| {
        let mut gamemode = gamemode.requires(CommandLevel::Gamemasters);
        gamemode
            .arg("gamemode", GameModeArgument)
            .in_any_world()
            .runs_with(change_mode, |(mode,), _| Order { mode, target: None })
            .arg("target", EntityArgument::PLAYERS)
            .in_any_world()
            .runs_with(change_mode, |(mode, target), _| Order {
                mode,
                target: Some(target),
            });
    });
}

fn mode_text(mode: GameMode) -> Text {
    Text::translate(mode.translation_key(), vec![])
}

fn change_mode(
    call: Call<Order>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut modes: ResMut<EffectQueue<SetGameMode>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let Order { mode, target } = call.input;
    found.with(|targets| {
        parsed_targets_or_self(
            &context,
            &call.invocation.source,
            target.as_ref(),
            "argument.entity.notfound.player",
            SelfSource::Player,
            DeadPlayers::Skip,
            targets,
        )?;
        let mut changed: i32 = 0;
        for target in targets.players() {
            if target.mode == mode {
                continue;
            }
            changed = changed.saturating_add(1);
            output.effect(
                &mut modes,
                SetGameMode {
                    player: target.session,
                    mode,
                },
            );
            if Some(target.session) == call.invocation.source.player {
                output.success(
                    call.invocation,
                    Text::translate("commands.gamemode.success.self", vec![mode_text(mode)]),
                    Feedback::SourceAndOperators,
                );
            } else {
                output.tell(
                    target.session,
                    &Text::translate("gameMode.changed", vec![mode_text(mode)]),
                );
                output.success(
                    call.invocation,
                    Text::translate(
                        "commands.gamemode.success.other",
                        vec![target.display_name(), mode_text(mode)],
                    ),
                    Feedback::SourceAndOperators,
                );
            }
        }
        Ok(changed)
    })
}

pub(crate) fn apply(worlds: &mut Worlds, SetGameMode { player, mode }: SetGameMode) {
    if let Err(error) = worlds.set_game_mode(player, mode) {
        tracing::error!(?player, "a game mode change did not apply: {error}");
    }
}
