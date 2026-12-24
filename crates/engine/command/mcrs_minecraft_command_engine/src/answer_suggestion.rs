use crate::command_queue::QueuedSuggestion;
use crate::executor::settle;
use crate::player_source::{PlayerLevels, PlayerSource, player_source};
use bevy_ecs::prelude::{In, InMut, InRef, Local, Res, ResMut};
use bevy_ecs::world::World;
use mcrs_command::ParseScratch;
use mcrs_command_graph::Suggests;
use mcrs_command_syntax::{Suggestion, SuggestionList, SuggestionText};
use mcrs_minecraft_command::{CommandLevel, SuggestType, Tooltip, text_matches};
use mcrs_minecraft_command_context::{
    CommandContext, CommandSet, CommandTree, Handler, Invocation, RunningCommand,
};
use mcrs_minecraft_command_effects::{
    Candidate, CommandOutbox, Installed, SourceHandlers, SourceRequest, Suggested, TextForm,
};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommandSuggestions;
use mcrs_minecraft_protocol_field::CommandSuggestion;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::utf16_len;
use std::borrow::Cow;

const CHAT_SUGGESTION_UNITS: usize = 256;

#[derive(Default)]
pub(crate) struct SuggestionRun {
    running: RunningCommand,
    sources: Vec<AskedSource>,
    candidates: Vec<Candidate>,
    of_type: Vec<Handler>,
}

struct AskedSource {
    handler: Handler,
    start: usize,
    form: TextForm,
}

pub(crate) fn answer_suggestion<S: CommandSet>(
    world: &mut World,
    queued: QueuedSuggestion,
    run: &mut SuggestionRun,
) {
    let QueuedSuggestion { player, id, text } = queued;
    run.running.line = text;
    let asked = world.run_system_cached_with(find_sources::<S>, (player, &mut *run));
    let invocation = match asked {
        Ok(Some(invocation)) => invocation,
        Ok(None) => return,
        Err(error) => {
            tracing::error!("a suggestion request was not parsed: {error}");
            return;
        }
    };
    for source in run.sources.drain(..) {
        let installed = world
            .get_resource::<SourceHandlers>()
            .and_then(|handlers| handlers.get(source.handler));
        let Some(Installed { system, call }) = installed else {
            continue;
        };
        let request = SourceRequest {
            running: &run.running,
            invocation: &invocation,
            start: source.start,
            form: source.form,
            candidates: &mut run.candidates,
        };
        if call(world, system, request) == Some(Suggested::OfType) {
            run.of_type.push(source.handler);
        }
        settle(world);
    }
    let answered =
        world.run_system_cached_with(send_suggestions::<S>, (player, id, &invocation, &*run));
    if let Err(error) = answered {
        tracing::error!("a suggestion request was not answered: {error}");
    }
    settle(world);
}

fn find_sources<S: CommandSet>(
    (In(player), InMut(run)): (In<PlayerSession>, InMut<SuggestionRun>),
    context: CommandContext<S>,
    tree: Res<CommandTree<S>>,
    levels: PlayerLevels,
    mut scratch: Local<ParseScratch<S::Error>>,
) -> Option<Invocation> {
    run.sources.clear();
    run.candidates.clear();
    run.of_type.clear();
    let RunningCommand { line, chain } = &mut run.running;
    let PlayerSource { state, mode } = player_source(context.targets(), &levels, player)?;
    let edits_command_blocks =
        mode == GameMode::Creative && state.level >= CommandLevel::Gamemasters;
    if !edits_command_blocks && utf16_len(line) > CHAT_SUGGESTION_UNITS {
        return None;
    }
    let graph = tree.graph();
    let mut source = context.source(&state).ok()?;
    let parse = scratch.parse(graph, line, first_character(line), &mut source);
    chain.copy_from(graph, &parse);
    let parent = parse.suggestion_parent_at(line.len());
    let children = graph
        .node(parent.node)
        .map_or(&[][..], |node| node.children());
    let sources = children.iter().filter_map(|&child| {
        let node = graph.node(child)?;
        match (node.suggests(), node.argument()) {
            (Suggests::Source(handler), Some(argument))
                if node.requirement().passes(state.level) =>
            {
                Some(AskedSource {
                    handler: *handler,
                    start: parent.start,
                    form: TextForm::of(argument),
                })
            }
            _ => None,
        }
    });
    run.sources.extend(sources);
    let stage = parse
        .contexts()
        .position(|context| {
            let last = context.last();
            last.is_some_and(|(_, span)| span.end >= line.len())
        })
        .unwrap_or(parse.contexts().count().saturating_sub(1));
    Some(Invocation::new(player, state, stage, None))
}

fn first_character(line: &str) -> usize {
    usize::from(line.starts_with('/'))
}

struct SuggestionScratch<E> {
    parse: ParseScratch<E>,
    native: Vec<Suggestion<'static, &'static str>>,
    suggestions: Vec<Suggestion<'static, Tooltip<'static>>>,
}

impl<E> Default for SuggestionScratch<E> {
    fn default() -> Self {
        Self {
            parse: ParseScratch::default(),
            native: Vec::new(),
            suggestions: Vec::new(),
        }
    }
}

fn send_suggestions<S: CommandSet>(
    (In(player), In(id), invocation, run): (
        In<PlayerSession>,
        In<VarInt>,
        InRef<Invocation>,
        InRef<SuggestionRun>,
    ),
    context: CommandContext<S>,
    tree: Res<CommandTree<S>>,
    mut outbox: ResMut<CommandOutbox>,
    mut scratch: Local<SuggestionScratch<S::Error>>,
) {
    let graph = tree.graph();
    let Ok(mut source) = context.source(&invocation.source) else {
        return;
    };
    let text = run.running.line.as_str();
    let scratch = &mut *scratch;
    let parse = scratch
        .parse
        .parse(graph, text, first_character(text), &mut source);
    let mut native = Suggestion::recycle(std::mem::take(&mut scratch.native));
    parse.suggest(
        graph,
        &source,
        text_matches,
        &mut native,
        |node, context, builder| {
            let of_type = match node.suggests() {
                Suggests::Type => true,
                Suggests::Source(handler) => run.of_type.contains(handler),
                Suggests::Strings(_) => false,
            };
            if let (Some(argument), true) = (node.argument(), of_type) {
                argument.suggest(&source, context, builder);
            }
        },
    );
    let mut suggestions = Suggestion::recycle(std::mem::take(&mut scratch.suggestions));
    suggestions.extend(native.iter().map(|native| {
        let tooltip = native.tooltip.map(Tooltip::Key);
        Suggestion::new(native.start, native.text, tooltip)
    }));
    suggestions.extend(run.candidates.iter().map(|candidate| {
        let text = SuggestionText::new(&candidate.text);
        let tooltip = candidate.tooltip.as_ref().map(Tooltip::Text);
        Suggestion::new(candidate.start, text, tooltip)
    }));
    let list = SuggestionList::build(text, &mut suggestions);
    let reply = mcrs_minecraft_command::suggestion_reply(text, &list);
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
    scratch.native = Suggestion::recycle(native);
    scratch.suggestions = Suggestion::recycle(suggestions);
}
