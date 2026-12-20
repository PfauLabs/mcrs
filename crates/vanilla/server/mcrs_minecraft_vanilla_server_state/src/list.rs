use bevy_app::SubApp;
use bevy_ecs::prelude::*;
use mcrs_command_graph::{BuildError, NodeId};
use mcrs_minecraft_command_context::{CommandResult, CommandTargets, PlayerEntry};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_engine_login::login::JoinLimits;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, join_names};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Branch {
    Names,
    Uuids,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
) -> Result<(), BuildError> {
    let list = registrar
        .literal(NodeId::ROOT, "list")
        .runs(Branch::Names)
        .id()?;
    registrar.literal(list, "uuids").runs(Branch::Uuids).id()?;
    Ok(())
}

pub(crate) fn copy_join_limits(host: &World, _: &DimensionBuild<'_>, sub_app: &mut SubApp) {
    if let Some(limits) = host.get_resource::<JoinLimits>() {
        sub_app.insert_resource(*limits);
    }
}

fn name_and_uuid(player: &PlayerEntry) -> Text {
    Text::translate(
        "commands.list.nameAndId",
        vec![
            player.name.clone().into_text(),
            player.uuid.hyphenated().to_string().into_text(),
        ],
    )
}

fn name_list<'a>(
    players: impl ExactSizeIterator<Item = &'a PlayerEntry>,
    branch: Branch,
) -> Text {
    let entry = match branch {
        Branch::Names => PlayerEntry::display_name,
        Branch::Uuids => name_and_uuid,
    };
    join_names(players.map(entry))
}

pub(crate) fn run(
    In(call): In<Call<Branch, ()>>,
    targets: Res<CommandTargets>,
    limits: Option<Res<JoinLimits>>,
    mut output: CommandOutput,
) -> CommandResult {
    let count = i32::try_from(targets.players.iter().len()).unwrap_or(i32::MAX);
    let limit = limits
        .map_or(JoinLimits::default(), |limits| *limits)
        .max_players;
    let limit = i32::try_from(limit).unwrap_or(i32::MAX);
    output.success(
        &call.invocation,
        Text::translate_args(
            "commands.list.players",
            vec![
                TranslateArg::from(count),
                TranslateArg::from(limit),
                TranslateArg::Text(name_list(targets.players.iter(), call.branch)),
            ],
        ),
        Feedback::Source,
    );
    Ok(count)
}
