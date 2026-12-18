use crate::select::{DeadPlayers, SelectionBuffers, select};
use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::IntegerArgument;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::EntityArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, ExperienceOrder, Feedback, Worlds,
};
use mcrs_minecraft_engine_player_state::xp_needed_for_next_level;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateExperience {
    pub player: PlayerSession,
    pub order: ExperienceOrder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    AddPoints,
    AddLevels,
    SetPoints,
    SetLevels,
    QueryPoints,
    QueryLevels,
}

#[derive(Clone, Copy)]
pub(crate) struct ExperienceCommand {
    add_targets: ArgumentHandle<EntityArgument>,
    add_amount: ArgumentHandle<IntegerArgument>,
    set_targets: ArgumentHandle<EntityArgument>,
    set_amount: ArgumentHandle<IntegerArgument>,
    query_target: ArgumentHandle<EntityArgument>,
}

fn register_root(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Action>,
    name: &'static str,
) -> Result<ExperienceCommand, BuildError> {
    let root = registrar
        .literal(NodeId::ROOT, name)
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;

    let add = registrar.literal(root, "add").id()?;
    let add_targets = registrar
        .arg(add, "targets", EntityArgument::PLAYERS)
        .id()?;
    let add_amount = registrar
        .arg(add_targets.node(), "amount", IntegerArgument::ANY)
        .runs(Action::AddPoints)
        .in_any_world()
        .id()?;
    registrar
        .literal(add_amount.node(), "points")
        .runs(Action::AddPoints)
        .in_any_world()
        .id()?;
    registrar
        .literal(add_amount.node(), "levels")
        .runs(Action::AddLevels)
        .in_any_world()
        .id()?;

    let set = registrar.literal(root, "set").id()?;
    let set_targets = registrar
        .arg(set, "targets", EntityArgument::PLAYERS)
        .id()?;
    let set_amount = registrar
        .arg(
            set_targets.node(),
            "amount",
            IntegerArgument {
                min: 0,
                max: i32::MAX,
            },
        )
        .runs(Action::SetPoints)
        .in_any_world()
        .id()?;
    registrar
        .literal(set_amount.node(), "points")
        .runs(Action::SetPoints)
        .in_any_world()
        .id()?;
    registrar
        .literal(set_amount.node(), "levels")
        .runs(Action::SetLevels)
        .in_any_world()
        .id()?;

    let query = registrar.literal(root, "query").id()?;
    let query_target = registrar
        .arg(query, "targets", EntityArgument::ONE_PLAYER)
        .id()?;
    registrar
        .literal(query_target.node(), "points")
        .runs(Action::QueryPoints)
        .in_any_world()
        .id()?;
    registrar
        .literal(query_target.node(), "levels")
        .runs(Action::QueryLevels)
        .in_any_world()
        .id()?;

    Ok(ExperienceCommand {
        add_targets,
        add_amount,
        set_targets,
        set_amount,
        query_target,
    })
}

pub(crate) fn build_experience(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Action>,
) -> Result<ExperienceCommand, BuildError> {
    register_root(registrar, "experience")
}

pub(crate) fn build_xp(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Action>,
) -> Result<ExperienceCommand, BuildError> {
    register_root(registrar, "xp")
}

pub(crate) fn run(
    In(call): In<Call<Action, ExperienceCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut updates: ResMut<EffectQueue<UpdateExperience>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    let action = call.branch;
    found.with(|targets| match action {
        Action::AddPoints | Action::AddLevels => {
            select(
                &context,
                &call.invocation,
                command.add_targets,
                DeadPlayers::Skip,
                targets,
            )?;
            let amount = context.arg(&call.invocation, command.add_amount)?;
            let order = if action == Action::AddLevels {
                ExperienceOrder::AddLevels(amount)
            } else {
                ExperienceOrder::AddPoints(amount)
            };
            let count = targets.players().count() as i32;
            let mut single_name = None;
            for target in targets.players() {
                single_name.get_or_insert_with(|| target.name.clone());
                output.effect(
                    &mut updates,
                    UpdateExperience {
                        player: target.session,
                        order,
                    },
                );
            }
            let key = match (action, count == 1) {
                (Action::AddLevels, true) => "commands.experience.add.levels.success.single",
                (Action::AddLevels, false) => "commands.experience.add.levels.success.multiple",
                (_, true) => "commands.experience.add.points.success.single",
                (_, false) => "commands.experience.add.points.success.multiple",
            };
            let second = if count == 1 {
                single_name.unwrap_or_default().into_text()
            } else {
                count.to_string().into_text()
            };
            output.success(
                &call.invocation,
                Text::translate(key, vec![amount.to_string().into_text(), second]),
                Feedback::SourceAndOperators,
            );
            Ok(count)
        }
        Action::SetPoints | Action::SetLevels => {
            select(
                &context,
                &call.invocation,
                command.set_targets,
                DeadPlayers::Skip,
                targets,
            )?;
            let amount = context.arg(&call.invocation, command.set_amount)?;
            let mut changed = 0_i32;
            let mut single_name = None;
            for target in targets.players() {
                if action == Action::SetPoints
                    && amount > xp_needed_for_next_level(target.experience_level)
                {
                    continue;
                }
                changed = changed.saturating_add(1);
                single_name.get_or_insert_with(|| target.name.clone());
                let order = if action == Action::SetLevels {
                    ExperienceOrder::SetLevels(amount)
                } else {
                    ExperienceOrder::SetPoints(amount)
                };
                output.effect(
                    &mut updates,
                    UpdateExperience {
                        player: target.session,
                        order,
                    },
                );
            }
            if changed == 0 {
                return Err(CommandFailure::translate(
                    "commands.experience.set.points.invalid",
                    vec![],
                ));
            }
            let key = match (action, changed == 1) {
                (Action::SetLevels, true) => "commands.experience.set.levels.success.single",
                (Action::SetLevels, false) => "commands.experience.set.levels.success.multiple",
                (_, true) => "commands.experience.set.points.success.single",
                (_, false) => "commands.experience.set.points.success.multiple",
            };
            let second = if changed == 1 {
                single_name.unwrap_or_default().into_text()
            } else {
                changed.to_string().into_text()
            };
            output.success(
                &call.invocation,
                Text::translate(key, vec![amount.to_string().into_text(), second]),
                Feedback::SourceAndOperators,
            );
            Ok(changed)
        }
        Action::QueryPoints | Action::QueryLevels => {
            select(
                &context,
                &call.invocation,
                command.query_target,
                DeadPlayers::Select,
                targets,
            )?;
            let Some(target) = targets.players().next() else {
                return Err(CommandFailure::failed());
            };
            let (value, key) = if action == Action::QueryLevels {
                (target.experience_level, "commands.experience.query.levels")
            } else {
                (target.experience_points, "commands.experience.query.points")
            };
            output.success(
                &call.invocation,
                Text::translate(
                    key,
                    vec![
                        target.name.clone().into_text(),
                        value.to_string().into_text(),
                    ],
                ),
                Feedback::Source,
            );
            Ok(value)
        }
    })
}

pub(crate) fn apply(worlds: &mut Worlds, UpdateExperience { player, order }: UpdateExperience) {
    if let Err(error) = worlds.update_experience(player, order) {
        tracing::error!(?player, "an experience change did not apply: {error}");
    }
}
