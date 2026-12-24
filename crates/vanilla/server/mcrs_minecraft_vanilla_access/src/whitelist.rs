use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_command_reader::{StringArgument, StringValue};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, CommandTargets};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Worlds,
};
use mcrs_minecraft_engine_access::{EditWhitelist, Whitelist, WhitelistEntry};
use mcrs_minecraft_engine_channel::edit_whitelist;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

#[derive(Clone, Copy)]
enum Switch {
    On,
    Off,
    Reload,
}

impl Input for Switch {
    type At<'a> = Switch;
}

struct MemberChange<'a> {
    action: Action,
    name: StringValue<'a>,
}

#[derive(Clone, Copy)]
enum Action {
    Add,
    Remove,
}

impl Input for MemberChange<'_> {
    type At<'a> = MemberChange<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("whitelist", |whitelist| {
        let mut whitelist = whitelist.requires(CommandLevel::Admins);
        whitelist.literal("list").runs(list);
        whitelist
            .literal("on")
            .runs_with(switch, |(), _| Switch::On);
        whitelist
            .literal("off")
            .runs_with(switch, |(), _| Switch::Off);
        whitelist
            .literal("reload")
            .runs_with(switch, |(), _| Switch::Reload);
        whitelist
            .literal("add")
            .arg("targets", StringArgument::Word)
            .runs_with(change_member, |(name,), _| MemberChange {
                action: Action::Add,
                name,
            });
        whitelist
            .literal("remove")
            .arg("targets", StringArgument::Word)
            .runs_with(change_member, |(name,), _| MemberChange {
                action: Action::Remove,
                name,
            });
    });
}

pub(crate) fn apply(worlds: &mut Worlds, edit: EditWhitelist) {
    edit_whitelist(worlds.world_mut(), edit);
}

fn profile(targets: &CommandTargets, name: &str) -> WhitelistEntry {
    let online = targets.players.named(name);
    match online {
        Some(player) => WhitelistEntry {
            uuid: player.uuid,
            name: player.name.clone(),
        },
        None => WhitelistEntry::offline(name),
    }
}

fn change_member(
    call: Call<MemberChange>,
    whitelist: Res<Whitelist>,
    targets: Res<CommandTargets>,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EditWhitelist>>,
) -> CommandResult {
    let MemberChange { action, name } = call.input;
    let name = name.as_unescaped().ok_or_else(CommandFailure::failed)?;
    let entry = profile(&targets, name);
    let listed = whitelist.contains(&entry.uuid);
    let (success, edit) = match action {
        Action::Add if listed => {
            return Err(CommandFailure::translate(
                "commands.whitelist.add.failed",
                vec![],
            ));
        }
        Action::Add => (
            "commands.whitelist.add.success",
            EditWhitelist::Add(entry.clone()),
        ),
        Action::Remove if !listed => {
            return Err(CommandFailure::translate(
                "commands.whitelist.remove.failed",
                vec![],
            ));
        }
        Action::Remove => (
            "commands.whitelist.remove.success",
            EditWhitelist::Remove(entry.uuid),
        ),
    };
    output.success(
        call.invocation,
        Text::translate(success, vec![entry.name.into_text()]),
        Feedback::SourceAndOperators,
    );
    output.effect(&mut edits, edit);
    Ok(1)
}

fn switch(
    call: Call<Switch>,
    whitelist: Res<Whitelist>,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EditWhitelist>>,
) -> CommandResult {
    let (success, edit) = match call.input {
        Switch::On if whitelist.is_enabled() => {
            return Err(CommandFailure::translate(
                "commands.whitelist.alreadyOn",
                vec![],
            ));
        }
        Switch::On => (
            "commands.whitelist.enabled",
            EditWhitelist::SetEnabled(true),
        ),
        Switch::Off if !whitelist.is_enabled() => {
            return Err(CommandFailure::translate(
                "commands.whitelist.alreadyOff",
                vec![],
            ));
        }
        Switch::Off => (
            "commands.whitelist.disabled",
            EditWhitelist::SetEnabled(false),
        ),
        Switch::Reload => ("commands.whitelist.reloaded", EditWhitelist::Reload),
    };
    output.success(
        call.invocation,
        Text::translate(success, vec![]),
        Feedback::SourceAndOperators,
    );
    output.effect(&mut edits, edit);
    Ok(1)
}

fn list(call: Call, whitelist: Res<Whitelist>, mut output: CommandOutput) -> CommandResult {
    let names = whitelist.names();
    if names.is_empty() {
        output.success(
            call.invocation,
            Text::translate("commands.whitelist.none", vec![]),
            Feedback::Source,
        );
        return Ok(0);
    }

    let count = names.len() as i32;
    output.success(
        call.invocation,
        Text::translate_args(
            "commands.whitelist.list",
            vec![count.into(), names.join(", ").into()],
        ),
        Feedback::Source,
    );
    Ok(count)
}
