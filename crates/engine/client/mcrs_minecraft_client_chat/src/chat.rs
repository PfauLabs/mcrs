use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use mcrs_minecraft_block::block_schema::BlockProperty;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chat_client::{
    ChatAbilities, ChatLog, ChatScreen, Context, History, Overlay, RequestIds, Tag,
};
use mcrs_minecraft_client_connection::ClientConnection;
use mcrs_minecraft_client_options::TextBackground;
use mcrs_minecraft_client_session::{CurrentDimension, JoinedGame, LocalPlayer};
use mcrs_minecraft_command::{CommandLevel, Lookup, Source};
use mcrs_minecraft_command_argument::TimeLookup;
use mcrs_minecraft_command_argument_vanilla::{BlockLookup, ClientGraph};
use mcrs_minecraft_command_registry::RegistryLookup;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, VarInt, WritePacket};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundCommandSuggestion;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation};
use mcrs_minecraft_text::{Color, IntoText};

use mcrs_minecraft_client_player::PermissionLevel;
use mcrs_minecraft_client_world::GuiTick;

#[derive(Message, Clone, Debug)]
pub struct ChatMessage {
    pub text: Text<Named>,
    pub tag: Option<Tag>,
    pub origin: MessageOrigin,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugFeedback(pub &'static str);

#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearChat;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChatLogSystems;

impl DebugFeedback {
    #[must_use]
    pub fn text(self) -> Text<Named> {
        Text::text("")
            .add_child(
                Text::translate("debug.prefix", vec![])
                    .color(Color::YELLOW)
                    .bold(),
            )
            .add_child(" ".into_text())
            .add_child(Text::translate(self.0, vec![]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageOrigin {
    System,
    Player,
}

#[derive(Resource, Default)]
pub struct CommandTree(pub ClientGraph);

#[derive(Clone, Debug)]
pub struct OnlinePlayer {
    pub uuid: Uuid,
    pub name: String,
}

#[derive(Resource, Default, Debug)]
pub struct OnlinePlayers(pub Vec<OnlinePlayer>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatOptions {
    pub auto_suggest: bool,
    pub save_unsent: bool,
    pub text_background_opacity: f32,
    pub text_background: TextBackground,
}

impl Default for ChatOptions {
    fn default() -> Self {
        Self {
            auto_suggest: true,
            save_unsent: false,
            text_background_opacity: 0.5,
            text_background: TextBackground::default(),
        }
    }
}

#[derive(Resource, Default)]
pub struct Chat {
    pub log: ChatLog<Text<Named>>,
    pub overlay: Overlay<Text<Named>>,
    pub history: History,
    pub draft: Option<String>,
    pub completions: Vec<String>,
    pub abilities: ChatAbilities,
    pub options: ChatOptions,
    pub request_ids: RequestIds,
    pub(crate) player_chats: i32,
}

pub struct ClientLookup<'a> {
    registries: RegistryLookup<'a>,
    players: &'a OnlinePlayers,
    dimensions: &'a [ResourceKeyBuf<Dimension>],
}

impl Lookup for ClientLookup<'_> {
    fn entries(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        self.registries.entries(registry)
    }

    fn tags(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        self.registries.tags(registry)
    }

    fn has_registry(&self, registry: ResourceLocation<'static>) -> bool {
        self.registries.has_registry_on_client(registry)
    }

    fn tag_contains(
        &self,
        registry: ResourceLocation<'static>,
        tag: ResourceLocation<'_>,
        entry: ResourceLocation<'static>,
    ) -> bool {
        self.registries.tag_contains(registry, tag, entry)
    }

    fn player_names(&self) -> impl Iterator<Item = &str> {
        self.players.0.iter().map(|player| player.name.as_str())
    }

    fn dimensions(&self) -> impl Iterator<Item = &str> {
        self.dimensions
            .iter()
            .map(mcrs_minecraft_resource::ResourceKeyBuf::as_str)
    }

    fn tag_entries(
        &self,
        registry: ResourceLocation<'static>,
        tag: ResourceLocation<'_>,
    ) -> impl Iterator<Item = &str> {
        self.registries.tag_entries(registry, tag)
    }
}

impl BlockLookup for ClientLookup<'_> {
    fn block_properties(&self, block: ResourceLocation<'_>) -> Option<&[BlockProperty]> {
        self.registries.block_properties(block)
    }

    fn has_block_entity(&self, block: ResourceLocation<'_>) -> bool {
        self.registries.has_block_entity(block)
    }
}

impl TimeLookup for ClientLookup<'_> {
    fn suggested_time_markers(
        &self,
        clock: Option<ResourceLocation<'_>>,
    ) -> impl Iterator<Item = &str> {
        self.registries.suggested_time_markers(clock)
    }

    fn timelines_of_clock(
        &self,
        clock: Option<ResourceLocation<'_>>,
    ) -> impl Iterator<Item = &str> {
        self.registries.timelines_of_clock(clock)
    }
}

#[derive(SystemParam)]
pub struct CommandWorld<'w, 's> {
    tree: Res<'w, CommandTree>,
    registries: Option<Res<'w, CurrentRegistries>>,
    blocks: Option<Res<'w, Blocks>>,
    players: Res<'w, OnlinePlayers>,
    joined: Query<'w, 's, &'static JoinedGame>,
    level: Query<'w, 's, &'static PermissionLevel, With<LocalPlayer>>,
    dimension: Query<'w, 's, &'static CurrentDimension>,
}

impl CommandWorld<'_, '_> {
    pub fn lookup(&self) -> ClientLookup<'_> {
        ClientLookup {
            registries: RegistryLookup {
                registries: self.registries.as_deref().map(|registries| &**registries),
                blocks: self.blocks.as_deref().map(|blocks| &*blocks.0),
                dimension_type: self
                    .dimension
                    .iter()
                    .next()
                    .map(|current| current.dimension_type),
            },
            players: &self.players,
            dimensions: self
                .joined
                .iter()
                .next()
                .map_or(&[], |joined| joined.dimensions.as_slice()),
        }
    }

    pub fn has_joined(&self) -> bool {
        !self.joined.is_empty()
    }

    pub fn level(&self) -> CommandLevel {
        CommandLevel::from(self.level.iter().next().map_or(0, |level| level.0))
    }

    pub fn context<'a>(
        &'a self,
        source: &'a Source<'a, ClientLookup<'a>>,
        abilities: ChatAbilities,
        options: ChatOptions,
        completions: &'a [String],
    ) -> Context<'a, ClientLookup<'a>> {
        Context {
            tree: &self.tree.0,
            source,
            abilities,
            auto_suggest: options.auto_suggest,
            completions,
        }
    }
}

pub(crate) fn clear_session_chat(
    mut chat: ResMut<Chat>,
    mut players: ResMut<OnlinePlayers>,
    mut tree: ResMut<CommandTree>,
    screens: Query<Entity, With<ChatScreen>>,
    mut commands: Commands,
) {
    let chat = &mut *chat;
    chat.log.clear();
    chat.history.reset();
    chat.completions.clear();
    chat.request_ids = RequestIds::default();
    if chat.player_chats != 0 {
        chat.player_chats = 0;
    }
    players.0.clear();
    *tree = CommandTree::default();
    for screen in &screens {
        commands.entity(screen).try_despawn();
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn chat_arrived(
    mut messages: MessageReader<ChatMessage>,
    mut feedback: MessageReader<DebugFeedback>,
    mut clears: MessageReader<ClearChat>,
) -> bool {
    let messages = messages.read().count() > 0;
    let feedback = feedback.read().count() > 0;
    let clears = clears.read().count() > 0;
    messages || feedback || clears
}

pub(crate) fn log_messages(
    mut messages: MessageReader<ChatMessage>,
    mut feedback: MessageReader<DebugFeedback>,
    mut clears: MessageReader<ClearChat>,
    mut chat: ResMut<Chat>,
    tick: Res<GuiTick>,
) {
    let chat = &mut *chat;
    if clears.read().count() > 0 {
        chat.log.clear();
    }
    for message in messages.read() {
        let allowed = match message.origin {
            MessageOrigin::Player => chat.abilities.receive_player_messages,
            MessageOrigin::System => chat.abilities.receive_system_messages,
        };
        if allowed {
            chat.log.push(message.text.clone(), tick.0, message.tag);
        }
    }
    for &feedback in feedback.read() {
        chat.log
            .push(feedback.text(), tick.0, Some(Tag::SystemSinglePlayer));
    }
}

pub(crate) fn request_suggestions(
    mut screens: Query<&mut ChatScreen>,
    connection: Option<Single<&mut ClientConnection>>,
) {
    let Ok(mut screen) = screens.single_mut() else {
        return;
    };
    let screen = screen.bypass_change_detection();
    let Some(request) = screen.take_request() else {
        return;
    };
    if let Some(mut connection) = connection {
        connection.write_packet(&ServerboundCommandSuggestion {
            id: VarInt(request.id),
            text: Bounded(screen.input().get(..request.end).unwrap_or_default()),
        });
    }
}
