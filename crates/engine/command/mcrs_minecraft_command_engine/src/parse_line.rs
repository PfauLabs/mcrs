use crate::player_source::{PlayerLevels, player_source};
use bevy_ecs::prelude::{InMut, Local, Res, ResMut};
use mcrs_command::{Chain, ParseScratch};
use mcrs_minecraft_command_context::{CommandContext, CommandSet, CommandTree, Handler};
use mcrs_minecraft_command_effects::CommandOutbox;
use mcrs_minecraft_engine_bus::system_message;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;

pub(crate) enum ParseSource {
    Player,
    Given(SourceState),
}

pub(crate) struct LineToParse {
    pub(crate) player: PlayerSession,
    pub(crate) line: String,
    pub(crate) source: ParseSource,
    pub(crate) chain: Chain<Handler>,
}

pub(crate) fn parse_line<S: CommandSet>(
    input: InMut<LineToParse>,
    context: CommandContext<S>,
    tree: Res<CommandTree<S>>,
    levels: PlayerLevels,
    mut outbox: ResMut<CommandOutbox>,
    mut scratch: Local<ParseScratch<S::Error>>,
) -> Option<SourceState> {
    let LineToParse {
        player,
        line,
        source,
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
    chain.copy_from(graph, &parse);
    Some(state)
}
