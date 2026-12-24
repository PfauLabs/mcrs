use crate::command_queue::LinePacket;
use crate::player_source::{PlayerLevels, player_source};
use bevy_ecs::prelude::{InMut, Local, Res, ResMut};
use mcrs_command::{Chain, ParseScratch};
use mcrs_minecraft_command::{signatures_match, signed_argument_names};
use mcrs_minecraft_command_context::{CommandContext, CommandSet, CommandTree, Handler};
use mcrs_minecraft_command_effects::CommandOutbox;
use mcrs_minecraft_engine_bus::{WallClock, system_message};
use mcrs_minecraft_engine_channel::{PlayerRun, SourceState};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{Color, IntoText, Text};

pub(crate) enum ParseSource {
    Player(LinePacket),
    Given(SourceState),
}

pub(crate) struct LineToParse {
    pub(crate) player: PlayerSession,
    pub(crate) line: String,
    pub(crate) source: ParseSource,
    pub(crate) chain: Chain<Handler>,
}

pub(crate) struct ParsedLine {
    pub(crate) source: SourceState,
    pub(crate) player_run: Option<PlayerRun>,
}

pub(crate) fn parse_line<S: CommandSet>(
    input: InMut<LineToParse>,
    context: CommandContext<S>,
    tree: Res<CommandTree<S>>,
    levels: PlayerLevels,
    clock: Res<WallClock>,
    mut outbox: ResMut<CommandOutbox>,
    mut scratch: Local<ParseScratch<S::Error>>,
) -> Option<ParsedLine> {
    let LineToParse {
        player,
        line,
        source,
        chain,
    } = input.0;
    let state = match source {
        ParseSource::Player(_) => player_source(context.targets(), &levels, *player)?.state,
        ParseSource::Given(state) => state.clone(),
    };
    let graph = tree.graph();
    let mut command_source = context.source(&state).ok()?;
    let parse = scratch.parse(graph, line, 0, &mut command_source);
    let player_run = match source {
        ParseSource::Player(LinePacket::Signed(entries)) => {
            let signed_part = || parse.contexts_before_root_redirect();
            let entries_match = signatures_match(entries, || {
                let nodes = signed_part().flat_map(|context| context.nodes());
                signed_argument_names(graph, nodes.map(|(node, _)| node))
            });
            if !entries_match {
                let refusal = Text::translate("chat.disabled.invalid_command_signature", vec![])
                    .color(Color::RED);
                outbox.packets.extend(system_message(*player, &refusal));
                return None;
            }
            Some(PlayerRun {
                timestamp: clock.unix_millis,
                stages: signed_part().count(),
            })
        }
        ParseSource::Player(LinePacket::Command) | ParseSource::Given(_) => None,
    };
    if let Err(error) = parse.command(graph) {
        let (message, context) = mcrs_minecraft_command::error_feedback(line, &error);
        for message in core::iter::once(message).chain(context) {
            outbox.packets.extend(system_message(*player, &message));
        }
        return None;
    }
    chain.copy_from(graph, &parse);
    Some(ParsedLine {
        source: state,
        player_run,
    })
}
