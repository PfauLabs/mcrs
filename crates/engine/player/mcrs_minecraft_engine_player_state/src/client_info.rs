use alloc::boxed::Box;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Bundle, Commands, Component, Entity, On, Query};
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_engine_entity_data::{EntityDataAppExt, EntryData, EntryView};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::DisplayedSkinParts;
use mcrs_minecraft_protocol::configuration::ServerboundClientInformation as ConfigurationPacket;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::{PLAYER_MAIN_ARM, PLAYER_SKIN_PARTS};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation as GamePacket;

pub struct ClientInfoPlugin;

impl Plugin for ClientInfoPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_configuration_information);
        app.add_observer(on_game_information);
    }
}

pub struct AppearanceEntriesPlugin;

impl Plugin for AppearanceEntriesPlugin {
    fn build(&self, app: &mut App) {
        app.entity_data(&[EntityType::Player])
            .entry::<MainHand>(PLAYER_MAIN_ARM)
            .entry::<SkinParts>(PLAYER_SKIN_PARTS);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Component, serde::Serialize, serde::Deserialize)]
#[component(immutable, storage = "SparseSet")]
pub struct ClientViewDistance(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Component, serde::Serialize, serde::Deserialize)]
#[component(immutable, storage = "SparseSet")]
pub struct PlayerAppearance {
    pub skin_parts: DisplayedSkinParts,
    pub main_arm: MainArm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Component, serde::Serialize, serde::Deserialize)]
#[component(immutable, storage = "SparseSet")]
pub struct ClientChatMode(pub ChatMode);

#[derive(Clone, Debug, PartialEq, Eq, Component, serde::Serialize, serde::Deserialize)]
#[component(immutable, storage = "SparseSet")]
pub struct ClientLocale(pub Box<str>);

#[derive(Bundle, Clone, Debug, PartialEq, Eq)]
pub struct ClientInfo {
    pub view_distance: ClientViewDistance,
    pub appearance: PlayerAppearance,
    pub chat_mode: ClientChatMode,
    pub locale: ClientLocale,
}

struct MainHand;

impl EntryView for MainHand {
    type Source = PlayerAppearance;

    fn entry(appearance: &PlayerAppearance) -> EntryData {
        EntryData::Value(MetaDataValue::HumanoidArm(appearance.main_arm))
    }

    fn default_entry() -> EntryData {
        EntryData::Value(MetaDataValue::HumanoidArm(MainArm::default()))
    }
}

struct SkinParts;

impl EntryView for SkinParts {
    type Source = PlayerAppearance;

    fn entry(appearance: &PlayerAppearance) -> EntryData {
        skin_parts_data(appearance.skin_parts)
    }

    fn default_entry() -> EntryData {
        skin_parts_data(DisplayedSkinParts::new())
    }
}

fn skin_parts_data(parts: DisplayedSkinParts) -> EntryData {
    EntryData::Value(MetaDataValue::Byte(parts.into_bits().cast_signed()))
}

type HeldInfo = (
    Option<&'static ClientViewDistance>,
    Option<&'static PlayerAppearance>,
    Option<&'static ClientChatMode>,
    Option<&'static ClientLocale>,
);

fn on_configuration_information(
    on: On<Received<ConfigurationPacket<'static>>>,
    query: Query<HeldInfo>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        update_client_info(on.entity, &packet.0, query, commands);
    }
}

fn on_game_information(
    on: On<Received<GamePacket<'static>>>,
    query: Query<HeldInfo>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        update_client_info(on.entity, &packet.0, query, commands);
    }
}

fn update_client_info(
    entity: Entity,
    info: &ClientInformation,
    query: Query<HeldInfo>,
    mut commands: Commands,
) {
    let Ok((held_distance, held_appearance, held_mode, held_locale)) = query.get(entity) else {
        return;
    };
    let view_distance = ClientViewDistance(info.view_distance);
    if held_distance != Some(&view_distance) {
        commands.entity(entity).try_insert(view_distance);
    }
    let appearance = PlayerAppearance {
        skin_parts: info.displayed_skin_parts,
        main_arm: info.main_arm,
    };
    if held_appearance != Some(&appearance) {
        commands.entity(entity).try_insert(appearance);
    }
    let chat_mode = ClientChatMode(info.chat_mode);
    if held_mode != Some(&chat_mode) {
        commands.entity(entity).try_insert(chat_mode);
    }
    if held_locale.is_none_or(|held| *held.0 != *info.locale) {
        commands
            .entity(entity)
            .try_insert(ClientLocale(info.locale.into()));
    }
}
