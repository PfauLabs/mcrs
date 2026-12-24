use crate::command_queue::QueuedSuggestion;
use crate::executor::settle;
use crate::player_source::{PlayerSource, player_source};
use bevy_ecs::world::World;
use mcrs_command::Chain;
use mcrs_command_graph::{NodeId, Suggests};
use mcrs_command_syntax::{Suggestion, SuggestionList, SuggestionText};
use mcrs_minecraft_command::{
    CommandLevel, SuggestType, SuggestionReply, Tooltip, suggestion_reply, text_matches,
};
use mcrs_minecraft_command_context::{CommandSet, Handler, Invocation, Parser};
use mcrs_minecraft_command_effects::{
    Candidate, CommandOutbox, Installed, SourceHandlers, SourceRequest, Suggested, TextForm,
};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommandSuggestions;
use mcrs_minecraft_protocol_field::CommandSuggestion;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::utf16_len;
use std::borrow::Cow;

const CHAT_SUGGESTION_UNITS: usize = 256;

#[derive(Default)]
pub(crate) struct SuggestionRun {
    line: String,
    chain: Chain<Handler>,
    asked: Vec<AskedNode>,
    candidates: Vec<Candidate>,
    of_type: Vec<NodeId>,
    native: Vec<Suggestion<'static, &'static str>>,
    suggestions: Vec<Suggestion<'static, Tooltip<'static>>>,
}

struct AskedNode {
    node: NodeId,
    sources: [Option<Handler>; 2],
    start: usize,
    form: TextForm,
}

pub(crate) fn answer_suggestion<S: CommandSet>(
    world: &mut World,
    queued: QueuedSuggestion,
    run: &mut SuggestionRun,
) {
    let QueuedSuggestion { player, id, text } = queued;
    run.line = text;
    let Some(invocation) = find_sources::<S>(world, player, run) else {
        return;
    };
    let mut asked = std::mem::take(&mut run.asked);
    for asked in asked.drain(..) {
        if ask_sources(world, run, &invocation, &asked) == Some(Suggested::OfType) {
            run.of_type.push(asked.node);
        }
    }
    run.asked = asked;
    let reply = suggestions::<S>(world, &invocation, run);
    let outbox = world.get_resource_mut::<CommandOutbox>();
    if let (Some(reply), Some(mut outbox)) = (reply, outbox) {
        let packet = ClientboundCommandSuggestions {
            id,
            start: reply.start,
            length: reply.length,
            suggestions: reply
                .entries
                .into_iter()
                .map(|entry| CommandSuggestion {
                    text: Cow::Owned(entry.text),
                    tooltip: entry
                        .tooltip
                        .and_then(|tooltip| RawText::from_text(&tooltip).ok()),
                })
                .collect(),
        };
        outbox.packets.push(mcrs_minecraft_engine_bus::to(
            player,
            PacketPayload::CommandSuggestions(packet),
        ));
    }
    settle(world);
}

fn ask_sources(
    world: &mut World,
    run: &mut SuggestionRun,
    invocation: &Invocation,
    asked: &AskedNode,
) -> Option<Suggested> {
    for &source in asked.sources.iter().flatten() {
        let installed = world.get_resource::<SourceHandlers>()?.get(source);
        let Installed { system, call } = installed?;
        let request = SourceRequest {
            line: &run.line,
            chain: &run.chain,
            invocation,
            start: asked.start,
            form: asked.form,
            candidates: &mut run.candidates,
        };
        let suggested = call(world, system, request);
        settle(world);
        if suggested != Some(Suggested::OfType) {
            return suggested;
        }
    }
    Some(Suggested::OfType)
}

fn source_of(suggests: &Suggests<Handler>) -> Option<Handler> {
    match suggests {
        Suggests::Source(handler) => Some(*handler),
        Suggests::Type | Suggests::Strings(_) => None,
    }
}

fn find_sources<S: CommandSet>(
    world: &mut World,
    player: PlayerSession,
    run: &mut SuggestionRun,
) -> Option<Invocation> {
    run.asked.clear();
    run.candidates.clear();
    run.of_type.clear();
    let SuggestionRun { line, chain, .. } = run;
    let PlayerSource { state, mode } = player_source(world, player)?;
    let edits_command_blocks =
        mode == GameMode::Creative && state.level >= CommandLevel::Gamemasters;
    if !edits_command_blocks && utf16_len(line) > CHAT_SUGGESTION_UNITS {
        return None;
    }
    let stage = Parser::<S>::scope(world, &state, |graph, world, scratch| {
        let parse = scratch.parse(graph, line, first_character(line), world);
        chain.copy_from(graph, &parse);
        let parent = parse.suggestion_parent_at(line.len());
        let children = graph
            .node(parent.node)
            .map_or(&[][..], |node| node.children());
        let asked = children.iter().filter_map(|&child| {
            let node = graph.node(child)?;
            let argument = node.argument()?;
            let is_asked = node.requirement().passes(state.level)
                && !matches!(node.suggests(), Suggests::Strings(_));
            is_asked.then(|| AskedNode {
                node: child,
                sources: [node.suggests(), argument.suggests()].map(source_of),
                start: parent.start,
                form: TextForm::of(argument),
            })
        });
        run.asked.extend(asked);
        parse
            .contexts()
            .position(|context| {
                let last = context.last();
                last.is_some_and(|(_, span)| span.end >= line.len())
            })
            .unwrap_or(parse.contexts().count().saturating_sub(1))
    })?;
    Some(Invocation::new(player, state, stage, None))
}

fn first_character(line: &str) -> usize {
    usize::from(line.starts_with('/'))
}

fn suggestions<S: CommandSet>(
    world: &mut World,
    invocation: &Invocation,
    run: &mut SuggestionRun,
) -> Option<SuggestionReply> {
    let SuggestionRun {
        line,
        candidates,
        of_type,
        native: native_buffer,
        suggestions: suggestion_buffer,
        ..
    } = run;
    let text = line.as_str();
    Parser::<S>::scope(world, &invocation.source, |graph, world, scratch| {
        let parse = scratch.parse(graph, text, first_character(text), world);
        world.with_source(|source| {
            let source = &*source;
            let mut native = Suggestion::recycle(std::mem::take(native_buffer));
            parse.suggest(
                graph,
                source,
                text_matches,
                &mut native,
                |id, node, builder| {
                    let argument = node.argument().filter(|_| of_type.contains(&id));
                    let Some(argument) = argument else {
                        return;
                    };
                    if let Suggests::Strings(strings) = argument.suggests() {
                        let strings = strings.iter().map(|text| &**text);
                        builder.suggest_matching(strings, text_matches);
                    } else {
                        argument.native().suggest(source, builder);
                    }
                },
            );
            let mut suggestions = Suggestion::recycle(std::mem::take(suggestion_buffer));
            suggestions.extend(native.iter().map(|native| {
                let tooltip = native.tooltip.map(Tooltip::Key);
                Suggestion::new(native.start, native.text, tooltip)
            }));
            suggestions.extend(candidates.iter().map(|candidate| {
                let text = SuggestionText::new(&candidate.text);
                let tooltip = candidate.tooltip.as_ref().map(Tooltip::Text);
                Suggestion::new(candidate.start, text, tooltip)
            }));
            let list = SuggestionList::build(text, &mut suggestions);
            let reply = suggestion_reply(text, &list);
            *native_buffer = Suggestion::recycle(native);
            *suggestion_buffer = Suggestion::recycle(suggestions);
            reply
        })
    })
    .flatten()
}
