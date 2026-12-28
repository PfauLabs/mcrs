use alloc::string::{String, ToString};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query};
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
        app.entity_data(&[EntityType::Player])
            .entry::<MainHand>(PLAYER_MAIN_ARM)
            .entry::<SkinParts>(PLAYER_SKIN_PARTS);
        app.add_observer(on_configuration_information);
        app.add_observer(on_game_information);
    }
}

#[derive(Clone, Debug, PartialEq, Component, serde::Serialize, serde::Deserialize)]
#[component(immutable, storage = "SparseSet")]
pub struct ClientInfo {
    pub locale: String,
    pub view_distance: u8,
    pub chat_mode: ChatMode,
    pub displayed_skin_parts: DisplayedSkinParts,
    pub main_arm: MainArm,
}

struct MainHand;

impl EntryView for MainHand {
    type Source = ClientInfo;

    fn entry(info: &ClientInfo) -> EntryData {
        EntryData::Value(MetaDataValue::HumanoidArm(info.main_arm))
    }

    fn default_entry() -> EntryData {
        EntryData::Value(MetaDataValue::HumanoidArm(MainArm::default()))
    }
}

struct SkinParts;

impl EntryView for SkinParts {
    type Source = ClientInfo;

    fn entry(info: &ClientInfo) -> EntryData {
        skin_parts_data(info.displayed_skin_parts)
    }

    fn default_entry() -> EntryData {
        skin_parts_data(DisplayedSkinParts::new())
    }
}

fn skin_parts_data(parts: DisplayedSkinParts) -> EntryData {
    EntryData::Value(MetaDataValue::Byte(parts.into_bits().cast_signed()))
}

fn on_configuration_information(
    on: On<Received<ConfigurationPacket<'static>>>,
    query: Query<Option<&ClientInfo>>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        update_client_info(on.entity, &packet.0, query, commands);
    }
}

fn on_game_information(
    on: On<Received<GamePacket<'static>>>,
    query: Query<Option<&ClientInfo>>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        update_client_info(on.entity, &packet.0, query, commands);
    }
}

fn update_client_info(
    entity: Entity,
    info: &ClientInformation,
    query: Query<Option<&ClientInfo>>,
    mut commands: Commands,
) {
    let Ok(held) = query.get(entity) else {
        return;
    };
    let &ClientInformation {
        locale,
        view_distance,
        chat_mode,
        chat_colors: _,
        displayed_skin_parts,
        main_arm,
        enable_text_filtering: _,
        allow_server_listings: _,
        particle_status: _,
    } = info;
    let info = ClientInfo {
        locale: locale.to_string(),
        view_distance,
        chat_mode,
        displayed_skin_parts,
        main_arm,
    };
    if held != Some(&info) {
        commands.entity(entity).try_insert(info);
    }
}
