use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_command_reader::{StringArgument, StringValue};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::PlayerNameArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, CommandTargets, SERVER_NAME};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Worlds,
};
use mcrs_minecraft_engine_access::{BanEntry, BanList, EditBans};
use mcrs_minecraft_engine_channel::edit_bans;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

const DEFAULT_REASON: &str = "multiplayer.disconnect.banned.reason.default";

struct Banishment<'a> {
    name: StringValue<'a>,
    reason: Option<StringValue<'a>>,
}

impl Input for Banishment<'_> {
    type At<'a> = Banishment<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("ban", |ban| {
        let mut ban = ban.requires(CommandLevel::Admins);
        let mut targets = ban
            .arg("targets", PlayerNameArgument::Online)
            .runs_with(banish, |(name,), _| Banishment { name, reason: None });
        targets
            .arg("reason", StringArgument::Greedy)
            .runs_with(banish, |(name, reason), _| Banishment {
                name,
                reason: Some(reason),
            });
    });
    app.add_command("pardon", |pardon| {
        pardon
            .requires(CommandLevel::Admins)
            .arg("targets", PlayerNameArgument::Banned)
            .runs_with(pardon_player, |(name,), _| name);
    });
    app.add_command("banlist", |banlist| {
        let mut banlist = banlist.requires(CommandLevel::Admins).runs(list);
        banlist.literal("players").runs(list);
    });
}

pub(crate) fn apply(worlds: &mut Worlds, edit: EditBans) {
    edit_bans(worlds.world_mut(), edit);
}

fn online_or_offline(targets: &CommandTargets, name: &str) -> (Uuid, String) {
    let online = targets.players.named(name);
    match online {
        Some(player) => (player.uuid, player.name.clone()),
        None => (offline_player_uuid(name), name.to_owned()),
    }
}

fn reason_text(reason: Option<&str>) -> Text {
    match reason {
        Some(reason) => reason.to_owned().into_text(),
        None => Text::translate(DEFAULT_REASON, vec![]),
    }
}

fn pardon_player(
    call: Call<StringValue>,
    bans: Res<BanList>,
    targets: Res<CommandTargets>,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EditBans>>,
) -> CommandResult {
    let name = call
        .input
        .as_unescaped()
        .ok_or_else(CommandFailure::failed)?;
    let id = if let Some(entry) = bans.find_by_name(name) {
        entry.uuid
    } else {
        let (id, _) = online_or_offline(&targets, name);
        id
    };
    let Some(entry) = bans.get(&id) else {
        return Err(CommandFailure::translate("commands.pardon.failed", vec![]));
    };
    output.success(
        call.invocation,
        Text::translate(
            "commands.pardon.success",
            vec![entry.name.clone().into_text()],
        ),
        Feedback::SourceAndOperators,
    );
    output.effect(&mut edits, EditBans::Pardon(id));
    Ok(1)
}

fn banish(
    call: Call<Banishment>,
    bans: Res<BanList>,
    targets: Res<CommandTargets>,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EditBans>>,
) -> CommandResult {
    let Banishment { name, reason } = call.input;
    let name = name.as_unescaped().ok_or_else(CommandFailure::failed)?;
    let reason = match reason {
        Some(reason) => Some(
            reason
                .as_unescaped()
                .ok_or_else(CommandFailure::failed)?
                .to_owned(),
        ),
        None => None,
    };
    let (id, name) = online_or_offline(&targets, name);
    if bans.active(&id).is_some() {
        return Err(CommandFailure::translate("commands.ban.failed", vec![]));
    }
    let source = output
        .source_name(&call.invocation.source)
        .unwrap_or(SERVER_NAME)
        .to_owned();
    output.success(
        call.invocation,
        Text::translate(
            "commands.ban.success",
            vec![name.clone().into_text(), reason_text(reason.as_deref())],
        ),
        Feedback::SourceAndOperators,
    );
    output.effect(
        &mut edits,
        EditBans::Add(BanEntry::new(id, name, source, reason)),
    );
    Ok(1)
}

fn list(call: Call, bans: Res<BanList>, mut output: CommandOutput) -> CommandResult {
    let count = bans.entries().count() as i32;
    if count == 0 {
        output.success(
            call.invocation,
            Text::translate("commands.banlist.none", vec![]),
            Feedback::Source,
        );
        return Ok(0);
    }
    output.success(
        call.invocation,
        Text::translate_args("commands.banlist.list", vec![count.into()]),
        Feedback::Source,
    );
    for entry in bans.entries() {
        output.success(
            call.invocation,
            Text::translate(
                "commands.banlist.entry",
                vec![
                    entry.name.clone().into_text(),
                    entry.source.clone().into_text(),
                    reason_text(entry.reason.as_deref()),
                ],
            ),
            Feedback::Source,
        );
    }
    Ok(count)
}
