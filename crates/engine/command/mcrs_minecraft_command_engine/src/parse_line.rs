use crate::command_queue::LinePacket;
use crate::player_source::player_source;
use bevy_ecs::world::World;
use mcrs_command::Chain;
use mcrs_minecraft_command::{error_feedback, signatures_match, signed_argument_names};
use mcrs_minecraft_command_context::{CommandSet, Handler, Parser};
use mcrs_minecraft_command_effects::CommandMessages;
use mcrs_minecraft_engine_bus::{WallClock, system_message};
use mcrs_minecraft_engine_channel::{PlayerRun, SourceState};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{Color, Style, Text};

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
    world: &mut World,
    input: &mut LineToParse,
) -> Option<ParsedLine> {
    let LineToParse {
        player,
        line,
        source,
        chain,
    } = input;
    let state = match source {
        ParseSource::Player(_) => player_source(world, *player)?.state,
        ParseSource::Given(state) => state.clone(),
    };
    let parsed = Parser::<S>::scope(world, &state, |graph, world, scratch| {
        let parse = scratch.parse(graph, line, 0, world);
        let signed_part = || parse.contexts_before_root_redirect();
        let signed_stages = match source {
            ParseSource::Player(LinePacket::Signed(entries)) => {
                let entries_match = signatures_match(entries, || {
                    let nodes = signed_part().flat_map(|context| context.nodes());
                    signed_argument_names(graph, nodes.map(|(node, _)| node))
                });
                if !entries_match {
                    let refusal =
                        Text::translate("chat.disabled.invalid_command_signature", vec![])
                            .styled(Style::new().color(Color::RED));
                    return Err((refusal, None));
                }
                Some(signed_part().count())
            }
            ParseSource::Player(LinePacket::Command) | ParseSource::Given(_) => None,
        };
        parse
            .command(graph)
            .map_err(|error| error_feedback(line, &world.shown(error)))?;
        chain.copy_from(graph, &parse);
        Ok(signed_stages)
    })?;
    match parsed {
        Ok(signed_stages) => {
            let player_run = match signed_stages {
                Some(stages) => Some(PlayerRun {
                    timestamp: world.get_resource::<WallClock>()?.unix_millis,
                    stages,
                }),
                None => None,
            };
            Some(ParsedLine {
                source: state,
                player_run,
            })
        }
        Err((message, context)) => {
            let mut messages = world.get_resource_mut::<CommandMessages>()?;
            for message in core::iter::once(message).chain(context) {
                messages.packets.push(system_message(*player, &message));
            }
            None
        }
    }
}
