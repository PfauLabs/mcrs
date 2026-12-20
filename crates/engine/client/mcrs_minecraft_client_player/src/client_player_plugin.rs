use bevy::prelude::*;

use crate::health_packets::{self, HealthPackets};
use crate::joined_game_packets;
use crate::local_motion;
use crate::movement_input::MovementInput;
use crate::player_load::PlayerLoad;
use crate::respawn_screen;
use mcrs_minecraft_client_connection::ClientNetworkSystems;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_engine_damage::{DamageSet, HealthRequestPlugin, HurtTimerCountPlugin};
use mcrs_minecraft_engine_mob_attributes::{AttributeEditPlugin, AttributeEdits};

pub struct ClientPlayerPlugin;

impl Plugin for ClientPlayerPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, PlayerLoad>()
            .register_required_components::<Player, HealthPackets>();
        joined_game_packets::add_observers(app);
        if !app.is_plugin_added::<HealthRequestPlugin>() {
            app.add_plugins(HealthRequestPlugin);
        }
        if !app.is_plugin_added::<AttributeEditPlugin>() {
            app.add_plugins(AttributeEditPlugin);
        }
        if !app.is_plugin_added::<HurtTimerCountPlugin>() {
            app.add_plugins(HurtTimerCountPlugin);
        }
        app.configure_sets(
            Update,
            (DamageSet::FrameRequests, AttributeEdits).after(ClientNetworkSystems::Receive),
        );
        app.init_resource::<MovementInput>()
            .add_observer(health_packets::on_set_health)
            .add_observer(health_packets::on_set_entity_data)
            .add_observer(health_packets::on_damage_event)
            .add_observer(health_packets::on_login)
            .add_observer(health_packets::on_respawn)
            .add_observer(respawn_screen::on_game_event)
            .add_observer(local_motion::on_login)
            .add_observer(local_motion::on_respawn)
            .add_observer(local_motion::on_set_entity_data);
    }
}
