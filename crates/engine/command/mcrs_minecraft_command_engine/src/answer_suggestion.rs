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
use mcrs_minecraft_command_context::{
    CommandSet, CurrentLoads, Handler, Invocation, LoadCaller, LoadWait, Parser, SUGGESTION_WAIT,
};
use mcrs_minecraft_command_effects::{
    Candidate, Installed, SourceHandlers, SourceRequest, Suggested, TextForm, discard_outbox,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommandSuggestions;
use mcrs_minecraft_protocol_field::CommandSuggestion;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::utf16_len;
use std::borrow::Cow;
use std::time::Duration;

const CHAT_SUGGESTION_UNITS: usize = 256;

#[derive(Default)]
pub(crate) struct SuggestionRun {
    request: AskedText,
    warned: Vec<NodeId>,
    native: Vec<Suggestion<'static, &'static str>>,
    suggestions: Vec<Suggestion<'static, Tooltip<'static>>>,
}

#[derive(Default)]
struct AskedText {
    line: String,
    chain: Chain<Handler>,
    asked: Vec<AskedNode>,
    candidates: Vec<Candidate>,
    of_type: Vec<NodeId>,
}

struct AskedNode {
    node: NodeId,
    sources: [Option<Handler>; 2],
    start: usize,
    form: TextForm,
    wait: Option<LoadWait>,
}

pub(crate) struct OpenRequest {
    pub(crate) player: PlayerSession,
    pub(crate) id: VarInt,
    number: u64,
    since: Duration,
    invocation: Invocation,
    text: AskedText,
}

impl OpenRequest {
    pub(crate) fn is_late(&self, now: Duration) -> bool {
        now.saturating_sub(self.since) >= SUGGESTION_WAIT
    }

    pub(crate) fn waits(&self) -> impl Iterator<Item = LoadWait> {
        self.text.asked.iter().filter_map(|asked| asked.wait)
    }

    fn ask(&mut self, world: &mut World, warned: &mut Vec<NodeId>) {
        let AskedText {
            line,
            chain,
            asked,
            candidates,
            of_type,
        } = &mut self.text;
        let caller = LoadCaller::Request {
            player: self.player,
            number: self.number,
        };
        asked.retain_mut(|asked| {
            if asked.wait.is_some_and(|wait| !wait.is_over(world)) {
                return true;
            }
            let had_warning = warned.contains(&asked.node);
            let mut has_warning = had_warning;
            let request = SourceRequest {
                line,
                chain,
                invocation: &self.invocation,
                start: asked.start,
                form: asked.form,
                candidates,
                warned: &mut has_warning,
            };
            let answer = ask_sources(world, caller, &mut asked.sources, request);
            if has_warning && !had_warning {
                warned.push(asked.node);
            }
            match answer {
                Answer::Waits(wait) => {
                    asked.wait = Some(wait);
                    return true;
                }
                Answer::OfType => of_type.push(asked.node),
                Answer::Done => {}
            }
            false
        });
    }
}

enum Answer {
    Done,
    OfType,
    Waits(LoadWait),
}

fn ask_sources(
    world: &mut World,
    caller: LoadCaller,
    sources: &mut [Option<Handler>; 2],
    request: SourceRequest<'_>,
) -> Answer {
    for slot in sources {
        let Some(source) = *slot else {
            continue;
        };
        let handlers = world.get_resource::<SourceHandlers>();
        let installed = handlers.and_then(|handlers| handlers.get(source));
        let Some(Installed { system, call }) = installed else {
            return Answer::Done;
        };
        let known = request.candidates.len();
        let asked = SourceRequest {
            candidates: &mut *request.candidates,
            warned: &mut *request.warned,
            ..request
        };
        CurrentLoads::begin(world, caller);
        let suggested = call(world, system, asked);
        let missed = CurrentLoads::end(world);
        if let (Some(Suggested::NotLoaded), Some(wait)) = (suggested, missed) {
            discard_outbox(world, request.line);
            settle(world);
            request.candidates.truncate(known);
            return Answer::Waits(wait);
        }
        settle(world);
        if suggested != Some(Suggested::OfType) {
            return Answer::Done;
        }
        *slot = None;
    }
    Answer::OfType
}

pub(crate) fn answer_suggestion<S: CommandSet>(
    world: &mut World,
    queued: QueuedSuggestion,
    now: Duration,
    run: &mut SuggestionRun,
) -> Option<OpenRequest> {
    let QueuedSuggestion { player, id, text } = queued;
    let mut asked = std::mem::take(&mut run.request);
    asked.line = text;
    let Some(invocation) = find_sources::<S>(world, player, &mut asked) else {
        run.request = asked;
        return None;
    };
    let open = OpenRequest {
        player,
        id,
        number: CurrentLoads::number_caller(world),
        since: now,
        invocation,
        text: asked,
    };
    continue_suggestion::<S>(world, open, now, run)
}

pub(crate) fn continue_suggestion<S: CommandSet>(
    world: &mut World,
    mut open: OpenRequest,
    now: Duration,
    run: &mut SuggestionRun,
) -> Option<OpenRequest> {
    open.ask(world, &mut run.warned);
    if !open.text.asked.is_empty() && !open.is_late(now) {
        return Some(open);
    }
    if let Some(reply) = suggestions::<S>(world, &open, run) {
        world.write_message(reply_packet(open.player, open.id, reply));
    }
    run.request = open.text;
    None
}

pub(crate) fn reply_packet(
    player: PlayerSession,
    id: VarInt,
    reply: SuggestionReply,
) -> OutboundPlayerPacket {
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
    mcrs_minecraft_engine_bus::to(player, PacketPayload::CommandSuggestions(packet))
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
    run: &mut AskedText,
) -> Option<Invocation> {
    run.asked.clear();
    run.candidates.clear();
    run.of_type.clear();
    let AskedText { line, chain, .. } = run;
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
                wait: None,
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
    open: &OpenRequest,
    run: &mut SuggestionRun,
) -> Option<SuggestionReply> {
    let AskedText {
        line,
        candidates,
        of_type,
        ..
    } = &open.text;
    let SuggestionRun {
        native: native_buffer,
        suggestions: suggestion_buffer,
        ..
    } = run;
    let text = line.as_str();
    Parser::<S>::scope(world, &open.invocation.source, |graph, world, scratch| {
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
