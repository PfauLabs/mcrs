use bevy::prelude::*;
use mcrs_minecraft_chat_client::{ChatScreen, Tag};
use mcrs_minecraft_client_connection::{ConnectionEnd, close_connection_later, refuse_packet};
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_command::Source;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_registries::chat_type::decorate;
use mcrs_minecraft_item::{Text, server_text};
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::chat::{CompletionAction, FilterMask};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCommandSuggestions, ClientboundCommands, ClientboundCustomChatCompletions,
    ClientboundDisguisedChat, ClientboundPlayerChat, ClientboundPlayerInfoRemove,
    ClientboundPlayerInfoUpdate, ClientboundSetActionBarText, ClientboundSystemChatPacket,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::{Color, HoverEvent, Style};

use crate::chat::{
    ChatInput, ChatMessage, ChatOptions, CommandTree, CommandWorld, MessageOrigin, OnlinePlayer,
    OnlinePlayers, PlayerChatIndex,
};
use crate::overlay::Overlay;

const STATIC_REGISTRIES: [ResourceLocation<'static>; 5] = [
    mcrs_minecraft_worldgen_key::registry_keys::BIOME.location(),
    mcrs_minecraft_worldgen_key::registry_keys::STRUCTURE.location(),
    mcrs_minecraft_keys::POINT_OF_INTEREST_TYPE,
    mcrs_minecraft_environment_key::registry_keys::WORLD_CLOCK.location(),
    mcrs_minecraft_environment_key::registry_keys::TIMELINE.location(),
];

pub(crate) fn on_commands(
    event: On<Received<ClientboundCommands<'static>>>,
    mut tree: ResMut<CommandTree>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    match mcrs_minecraft_command_argument_vanilla::client_tree(
        &packet.nodes,
        packet.root,
        &STATIC_REGISTRIES,
    ) {
        Ok(graph) => tree.0 = graph,
        Err(error) => refuse_packet(
            commands.reborrow(),
            event.entity,
            ClientboundCommands::NAME,
            error.to_string(),
        ),
    }
}

pub(crate) fn on_suggestions(
    event: On<Received<ClientboundCommandSuggestions<'static>>>,
    world: CommandWorld,
    mut input: ResMut<ChatInput>,
    options: Res<ChatOptions>,
    mut screens: Query<&mut ChatScreen>,
) {
    let Some(reply) = event.packet() else {
        return;
    };
    let Ok(mut screen) = screens.single_mut() else {
        return;
    };
    let input = &mut *input;
    let lookup = world.lookup();
    let source = Source::new(world.level(), &lookup);
    let cx = world.context(&source, *options, &input.completions);
    let start = usize::try_from(reply.start.0).unwrap_or_default();
    let length = usize::try_from(reply.length.0).unwrap_or_default();
    screen.reply_suggestions(
        reply.id.0,
        start,
        length,
        &reply.suggestions,
        &cx,
        &mut input.request_ids,
    );
}

pub(crate) fn on_system_chat(
    event: On<Received<ClientboundSystemChatPacket<'static>>>,
    mut overlay: ResMut<Overlay>,
    tick: Res<GuiTick>,
    mut messages: MessageWriter<ChatMessage>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(content) = server_text(&packet.content) else {
        return;
    };
    if packet.overlay {
        overlay.set(content, tick.0);
    } else {
        messages.write(ChatMessage {
            text: content,
            tag: Some(Tag::SystemSinglePlayer),
            origin: MessageOrigin::System,
        });
    }
}

pub(crate) fn on_action_bar(
    event: On<Received<ClientboundSetActionBarText<'static>>>,
    mut overlay: ResMut<Overlay>,
    tick: Res<GuiTick>,
) {
    if let Some(text) = event.packet().and_then(|packet| server_text(&packet.text)) {
        overlay.set(text, tick.0);
    }
}

pub(crate) fn on_player_chat(
    event: On<Received<ClientboundPlayerChat<'static>>>,
    mut player_chats: ResMut<PlayerChatIndex>,
    players: Res<OnlinePlayers>,
    registries: Option<Res<CurrentRegistries>>,
    mut messages: MessageWriter<ChatMessage>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if packet.global_index.0 != player_chats.0 {
        close_connection_later(
            commands.reborrow(),
            event.entity,
            ConnectionEnd::Lost("multiplayer.disconnect.bad_chat_index".to_owned()),
        );
        return;
    }
    player_chats.0 = player_chats.0.wrapping_add(1);
    let Some(sender_name) = server_text(&packet.body.sender_name) else {
        return;
    };
    let target_name = packet.body.target_name.as_ref().and_then(server_text);
    let registries = registries.as_deref().map(|registries| &**registries);
    let decorate = |content| {
        decorate(
            registries,
            packet.body.chat_type.0,
            &sender_name,
            target_name.as_ref(),
            content,
        )
    };
    if !players
        .0
        .iter()
        .any(|player| player.uuid == packet.body.sender)
    {
        messages.write(ChatMessage {
            text: decorate(
                Text::translate("chat.validation_error", vec![])
                    .styled(Style::new().color(Color::RED).italic()),
            ),
            tag: Some(Tag::Error),
            origin: MessageOrigin::Player,
        });
        return;
    }
    let content = match (&packet.body.filter, &packet.body.unsigned_content) {
        (FilterMask::FullyFiltered, _) => return,
        (FilterMask::PartiallyFiltered(_), _) => {
            filtered(&packet.body.content, &packet.body.filter)
        }
        (_, Some(unsigned)) => {
            let Some(unsigned) = server_text(unsigned) else {
                return;
            };
            unsigned
        }
        (_, None) => Text::plain(packet.body.content.0.to_owned()),
    };
    messages.write(ChatMessage {
        text: decorate(content),
        tag: packet.body.signature.is_none().then_some(Tag::NotSecure),
        origin: MessageOrigin::Player,
    });
}

fn filtered(body: &str, mask: &FilterMask) -> Text<Named> {
    let mut text = Text::plain("");
    let mut run = String::new();
    let mut hidden_run = false;
    let mut index = 0;
    let flush = |run: &mut String, hidden: bool, text: &mut Text<Named>| {
        if run.is_empty() {
            return;
        }
        let part = Text::plain(std::mem::take(run));
        let part = if hidden {
            part.styled(
                Style::new()
                    .color(Color::DARK_GRAY)
                    .hover(HoverEvent::ShowText {
                        value: Text::translate("chat.filtered", vec![]),
                    }),
            )
        } else {
            part
        };
        *text = std::mem::take(text).child(part);
    };
    for c in body.chars() {
        let units = c.len_utf16();
        let hidden_units = (index..index + units)
            .filter(|&unit| mask.hides(unit))
            .count();
        for unit in index..index + units {
            let hidden = mask.hides(unit);
            if hidden != hidden_run {
                flush(&mut run, hidden_run, &mut text);
                hidden_run = hidden;
            }
            run.push(match (hidden, hidden_units) {
                (true, _) => '#',
                (false, 0) if unit == index => c,
                (false, 0) => continue,
                (false, _) => char::REPLACEMENT_CHARACTER,
            });
        }
        index += units;
    }
    flush(&mut run, hidden_run, &mut text);
    text
}

pub(crate) fn on_disguised_chat(
    event: On<Received<ClientboundDisguisedChat<'static>>>,
    registries: Option<Res<CurrentRegistries>>,
    mut messages: MessageWriter<ChatMessage>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let (Some(message), Some(sender_name)) = (
        server_text(&packet.message),
        server_text(&packet.sender_name),
    ) else {
        return;
    };
    let target_name = packet.target_name.as_ref().and_then(server_text);
    let registries = registries.as_deref().map(|registries| &**registries);
    messages.write(ChatMessage {
        text: decorate(
            registries,
            packet.chat_type.0,
            &sender_name,
            target_name.as_ref(),
            message,
        ),
        tag: Some(Tag::System),
        origin: MessageOrigin::Player,
    });
}

pub(crate) fn on_custom_completions(
    event: On<Received<ClientboundCustomChatCompletions<'static>>>,
    mut input: ResMut<ChatInput>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let completions = &mut input.completions;
    match packet.action {
        CompletionAction::Set => {
            completions.clear();
            completions.extend(packet.entries.iter().map(std::string::ToString::to_string));
        }
        CompletionAction::Add => {
            for entry in &packet.entries {
                if !completions.iter().any(|known| known == entry) {
                    completions.push(entry.to_string());
                }
            }
        }
        CompletionAction::Remove => {
            completions.retain(|known| !packet.entries.iter().any(|entry| entry == known));
        }
    }
}

pub(crate) fn on_player_info_update(
    event: On<Received<ClientboundPlayerInfoUpdate<'static>>>,
    mut players: ResMut<OnlinePlayers>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if !packet.actions.add_player() {
        return;
    }
    for entry in packet.entries.iter() {
        players.0.retain(|player| player.uuid != entry.player_uuid);
        players.0.push(OnlinePlayer {
            uuid: entry.player_uuid,
            name: entry.username.to_string(),
        });
    }
}

pub(crate) fn on_player_info_remove(
    event: On<Received<ClientboundPlayerInfoRemove>>,
    mut players: ResMut<OnlinePlayers>,
) {
    if let Some(packet) = event.packet() {
        players
            .0
            .retain(|player| !packet.players.contains(&player.uuid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_text::TextContent;

    fn shown(body: &str, hidden: u8) -> String {
        let text = filtered(body, &FilterMask::PartiallyFiltered(vec![hidden]));
        text.extra
            .iter()
            .map(|part| match &part.content {
                TextContent::Text { text } => text.as_ref(),
                _ => "",
            })
            .collect()
    }

    #[test]
    fn each_hidden_code_unit_shows_as_one_hash() {
        for (hidden, expected) in [
            (0b0110, "a##b"),
            (0b0010, "a#\u{fffd}b"),
            (0b1001, "#\u{1f600}#"),
        ] {
            assert_eq!(shown("a\u{1f600}b", hidden), expected, "{hidden:#06b}");
        }
    }
}
