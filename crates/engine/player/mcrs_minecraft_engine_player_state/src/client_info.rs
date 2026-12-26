use alloc::string::{String, ToString};
use bevy_app::{App, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query};
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::DisplayedSkinParts;
use mcrs_minecraft_protocol::configuration::ServerboundClientInformation as ConfigurationPacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation as GamePacket;

pub struct ClientInfoPlugin;

impl Plugin for ClientInfoPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_configuration_information);
        app.add_observer(on_game_information);
    }
}

#[derive(Clone, Debug, PartialEq, Component, serde::Serialize, serde::Deserialize)]
#[component(storage = "SparseSet")]
pub struct ClientInfo {
    pub locale: String,
    pub view_distance: u8,
    pub chat_mode: ChatMode,
    pub displayed_skin_parts: DisplayedSkinParts,
    pub main_arm: MainArm,
}

fn on_configuration_information(
    on: On<Received<ConfigurationPacket<'static>>>,
    query: Query<Option<&mut ClientInfo>>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        update_client_info(on.entity, &packet.0, query, commands);
    }
}

fn on_game_information(
    on: On<Received<GamePacket<'static>>>,
    query: Query<Option<&mut ClientInfo>>,
    commands: Commands,
) {
    if let Some(packet) = on.packet() {
        update_client_info(on.entity, &packet.0, query, commands);
    }
}

fn update_client_info(
    entity: Entity,
    info: &ClientInformation,
    mut query: Query<Option<&mut ClientInfo>>,
    mut commands: Commands,
) {
    let Ok(held) = query.get_mut(entity) else {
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
    match held {
        Some(mut held) => {
            held.set_if_neq(info);
        }
        None => {
            commands.entity(entity).try_insert(info);
        }
    }
}
