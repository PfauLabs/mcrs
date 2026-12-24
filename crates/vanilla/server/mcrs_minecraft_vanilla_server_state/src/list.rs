use bevy_app::{App, SubApp};
use bevy_ecs::prelude::*;
use mcrs_minecraft_command_context::{CommandResult, CommandTargets, PlayerEntry};
use mcrs_minecraft_command_effects::{CommandOutput, Feedback, Input, NodeCall as Call};
use mcrs_minecraft_engine_login::login::JoinLimits;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{VanillaNodesExt, join_names};

#[derive(Clone, Copy)]
enum Listing {
    Names,
    Uuids,
}

impl Input for Listing {
    type At<'a> = Listing;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("list", |list| {
        let mut list = list.runs_with(run, |(), _| Listing::Names);
        list.literal("uuids").runs_with(run, |(), _| Listing::Uuids);
    });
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
    listing: Listing,
) -> Text {
    let entry = match listing {
        Listing::Names => PlayerEntry::display_name,
        Listing::Uuids => name_and_uuid,
    };
    join_names(players.map(entry))
}

fn run(
    call: Call<Listing>,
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
        call.invocation,
        Text::translate_args(
            "commands.list.players",
            vec![
                TranslateArg::from(count),
                TranslateArg::from(limit),
                TranslateArg::Text(name_list(targets.players.iter(), call.input)),
            ],
        ),
        Feedback::Source,
    );
    Ok(count)
}
