use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_command_reader::StringValue;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::PlayerNameArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, CommandTargets};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Worlds,
};
use mcrs_minecraft_engine_channel::edit_ops;
use mcrs_minecraft_engine_shared::{EditOps, OpList, OpListEntry};
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

struct OpChange<'a> {
    action: Action,
    name: StringValue<'a>,
}

#[derive(Clone, Copy)]
enum Action {
    Op,
    Deop,
}

impl Input for OpChange<'_> {
    type At<'a> = OpChange<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("op", |op| {
        op.requires(CommandLevel::Admins)
            .arg("targets", PlayerNameArgument::Online)
            .runs_with(run, |(name,), _| OpChange {
                action: Action::Op,
                name,
            });
    });
    app.add_command("deop", |deop| {
        deop.requires(CommandLevel::Admins)
            .arg("targets", PlayerNameArgument::Online)
            .runs_with(run, |(name,), _| OpChange {
                action: Action::Deop,
                name,
            });
    });
}

pub(crate) fn apply(worlds: &mut Worlds, edit: EditOps) {
    edit_ops(worlds.world_mut(), edit);
}

fn profile(targets: &CommandTargets, ops: &OpList, name: &str) -> OpListEntry {
    let online = targets.players.named(name);
    if let Some(player) = online {
        return OpListEntry::owner(player.uuid, player.name.clone());
    }
    match ops.find_by_name(name) {
        Some(entry) => entry.clone(),
        None => OpListEntry::owner(offline_player_uuid(name), name.to_owned()),
    }
}

fn run(
    call: Call<OpChange>,
    ops: Option<Res<OpList>>,
    targets: Res<CommandTargets>,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EditOps>>,
) -> CommandResult {
    let none = OpList::default();
    let ops = ops.as_deref().unwrap_or(&none);
    let OpChange { action, name } = call.input;
    let name = name.as_unescaped().ok_or_else(CommandFailure::failed)?;
    let entry = profile(&targets, ops, name);
    let listed = ops.get(&entry.uuid).is_some();
    let (success, edit) = match action {
        Action::Op if listed => {
            return Err(CommandFailure::translate("commands.op.failed", vec![]));
        }
        Action::Op => ("commands.op.success", EditOps::Add(entry.clone())),
        Action::Deop if !listed => {
            return Err(CommandFailure::translate("commands.deop.failed", vec![]));
        }
        Action::Deop => ("commands.deop.success", EditOps::Remove(entry.uuid)),
    };
    output.success(
        call.invocation,
        Text::translate(success, vec![entry.name.into_text()]),
        Feedback::SourceAndOperators,
    );
    output.effect(&mut edits, edit);
    Ok(1)
}
