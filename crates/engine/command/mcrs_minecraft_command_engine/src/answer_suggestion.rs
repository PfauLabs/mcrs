use crate::command_queue::QueuedSuggestion;
use crate::player_source::{PlayerLevels, PlayerSource, player_source};
use bevy_ecs::prelude::{Local, Res, ResMut};
use bevy_ecs::system::InRef;
use mcrs_command::ParseScratch;
use mcrs_command_graph::Suggests;
use mcrs_command_syntax::{Suggestion, SuggestionList};
use mcrs_minecraft_command::{CommandLevel, SuggestType, text_matches};
use mcrs_minecraft_command_context::{CommandContext, CommandSet, CommandTree};
use mcrs_minecraft_command_effects::CommandOutbox;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommandSuggestions;
use mcrs_minecraft_protocol_field::CommandSuggestion;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::utf16_len;
use std::borrow::Cow;

const CHAT_SUGGESTION_UNITS: usize = 256;

pub(crate) struct SuggestionScratch<E> {
    parse: ParseScratch<E>,
    suggestions: Vec<Suggestion<'static, &'static str>>,
}

impl<E> Default for SuggestionScratch<E> {
    fn default() -> Self {
        Self {
            parse: ParseScratch::default(),
            suggestions: Vec::new(),
        }
    }
}

pub(crate) fn answer_suggestion<S: CommandSet>(
    queued: InRef<QueuedSuggestion>,
    context: CommandContext<S>,
    tree: Res<CommandTree<S>>,
    levels: PlayerLevels,
    mut outbox: ResMut<CommandOutbox>,
    mut scratch: Local<SuggestionScratch<S::Error>>,
) {
    let QueuedSuggestion { player, id, text } = &*queued;
    let Some(PlayerSource { state, mode }) = player_source(context.targets(), &levels, *player)
    else {
        return;
    };
    let edits_command_blocks =
        mode == GameMode::Creative && state.level >= CommandLevel::Gamemasters;
    if !edits_command_blocks && utf16_len(text) > CHAT_SUGGESTION_UNITS {
        return;
    }
    let graph = tree.graph();
    let Ok(mut source) = context.source(&state) else {
        return;
    };
    let scratch = &mut *scratch;
    let start = usize::from(text.starts_with('/'));
    let parse = scratch.parse.parse(graph, text, start, &mut source);
    let mut suggestions = Suggestion::recycle(std::mem::take(&mut scratch.suggestions));
    parse.suggest(
        graph,
        &source,
        text_matches,
        &mut suggestions,
        |node, context, builder| {
            if let (Some(argument), Suggests::Type) = (node.argument(), node.suggests()) {
                argument.suggest(&source, context, builder);
            }
        },
    );
    let list = SuggestionList::build(text, &mut suggestions);
    let reply = mcrs_minecraft_command::suggestion_reply(text, &list);
    let packet = ClientboundCommandSuggestions {
        id: *id,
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
        *player,
        PacketPayload::CommandSuggestions(packet),
    ));
    scratch.suggestions = Suggestion::recycle(suggestions);
}
