use bevy_app::App;
use bevy_ecs::prelude::Local;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument_vanilla::{
    EntityArgument, MessageArgument, MessageText, Selector,
};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{CommandOutput, Feedback, Input, NodeCall as Call};
use mcrs_minecraft_engine_bus::{DisconnectCause, disconnect};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, VanillaContext, VanillaNodesExt, message_content, select_players,
};

struct Removal<'a> {
    targets: Selector<'a>,
    reason: Option<MessageText<'a>>,
}

impl Input for Removal<'_> {
    type At<'a> = Removal<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("kick", |kick| {
        let mut kick = kick.requires(CommandLevel::Admins);
        let mut targets = kick
            .arg("targets", EntityArgument::PLAYERS)
            .in_any_world()
            .runs_with(run, |(targets,), _| Removal {
                targets,
                reason: None,
            });
        targets
            .arg("reason", MessageArgument)
            .in_any_world()
            .runs_with(run, |(targets, reason), _| Removal {
                targets,
                reason: Some(reason),
            });
    });
}

fn run(
    call: Call<Removal>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let Removal {
        targets: selector,
        reason,
    } = call.input;
    let invocation = call.invocation;
    let reason = match reason {
        Some(message) => message_content(&context, invocation, message, &mut found)?,
        None => Text::translate("multiplayer.disconnect.kicked", vec![]),
    };
    found.with(|targets| {
        select_players(
            &context,
            &invocation.source,
            &selector,
            DeadPlayers::Select,
            targets,
        )?;
        let kicked = i32::try_from(targets.len()).map_err(|_| CommandFailure::failed())?;
        for target in targets.players() {
            output.send(disconnect(
                target.session,
                DisconnectCause::Kicked,
                reason.clone(),
            ));
            output.success(
                invocation,
                Text::translate(
                    "commands.kick.success",
                    vec![target.display_name(), reason.clone()],
                ),
                Feedback::SourceAndOperators,
            );
        }
        Ok(kicked)
    })
}
