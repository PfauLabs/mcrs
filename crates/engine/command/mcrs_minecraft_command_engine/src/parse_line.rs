use crate::command_queue::LinePacket;
use crate::player_source::{PlayerLevels, player_source};
use bevy_ecs::prelude::{InMut, Local, Res, ResMut};
use mcrs_command::{Chain, ParseResult, ParseScratch};
use mcrs_command_graph::{NodeId, NodeKind};
use mcrs_minecraft_command::WireArgument;
use mcrs_minecraft_command_context::{
    CommandContext, CommandSet, CommandTree, Handler, PlayerMessage, SetGraph,
};
use mcrs_minecraft_command_effects::CommandOutbox;
use mcrs_minecraft_engine_bus::{WallClock, system_message};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{Color, IntoText, Text};

pub(crate) enum ParseSource {
    Player,
    Given(SourceState),
}

pub(crate) struct LineToParse {
    pub(crate) player: PlayerSession,
    pub(crate) line: String,
    pub(crate) source: ParseSource,
    pub(crate) packet: LinePacket,
    pub(crate) chain: Chain<Handler>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlayerRun {
    pub(crate) message: PlayerMessage,
    pub(crate) stages: usize,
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
    clock: Option<Res<WallClock>>,
    mut outbox: ResMut<CommandOutbox>,
    mut scratch: Local<ParseScratch<S::Error>>,
) -> Option<ParsedLine> {
    let LineToParse {
        player,
        line,
        source,
        packet,
        chain,
    } = input.0;
    let state = match source {
        ParseSource::Player => player_source(context.targets(), &levels, *player)?.state,
        ParseSource::Given(state) => state.clone(),
    };
    let graph = tree.graph();
    let source = context.source(&state).ok()?;
    let parse = scratch.parse(graph, line, 0, &source);
    if let Err(error) = parse.command(graph) {
        let (message, context) = mcrs_minecraft_command::error_feedback(line, &error);
        for message in core::iter::once(message).chain(context) {
            outbox.packets.extend(system_message(*player, &message));
        }
        return None;
    }
    let player_run = match packet {
        LinePacket::Command => None,
        LinePacket::Signed(signed) => {
            let stages = stages_before_root_redirect(&parse);
            let entries = &signed.signed_arguments;
            let arguments = || signed_arguments_of::<S, _>(graph, &parse, stages);
            let entries_match = entries.is_empty()
                || (entries
                    .iter()
                    .all(|name| arguments().any(|argument| argument == name))
                    && arguments().all(|argument| entries.iter().any(|name| name == argument)));
            if !entries_match {
                let refusal = Text::translate("chat.disabled.invalid_command_signature", vec![])
                    .color(Color::RED);
                outbox.packets.extend(system_message(*player, &refusal));
                return None;
            }
            let Some(clock) = clock else {
                tracing::error!(
                    "the dimension has no wall clock; a signed command line is dropped"
                );
                return None;
            };
            Some(PlayerRun {
                message: PlayerMessage {
                    timestamp: clock.unix_millis,
                },
                stages,
            })
        }
    };
    chain.copy_from(graph, &parse);
    Some(ParsedLine {
        source: state,
        player_run,
    })
}

fn stages_before_root_redirect<E: Copy>(parse: &ParseResult<'_, '_, E>) -> usize {
    let mut contexts = parse.contexts().enumerate().skip(1);
    contexts
        .find(|(_, context)| context.root() == NodeId::ROOT)
        .map_or_else(|| parse.contexts().count(), |(stage, _)| stage)
}

fn signed_arguments_of<'g, S: CommandSet, E: Copy>(
    graph: &'g SetGraph<S>,
    parse: &'g ParseResult<'_, '_, E>,
    stages: usize,
) -> impl Iterator<Item = &'g str> {
    parse
        .contexts()
        .take(stages)
        .flat_map(|context| context.nodes())
        .filter_map(|(node, _)| match graph.node(node)?.kind() {
            NodeKind::Argument { name, argument } if argument.is_signed() => Some(&**name),
            _ => None,
        })
}
