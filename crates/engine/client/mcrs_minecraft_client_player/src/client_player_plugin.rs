use bevy::prelude::*;

use crate::experience;
use crate::game_mode::GameModePlugin;
use crate::health_packets::{self, HealthPackets};
use crate::joined_game_packets;
use crate::local_motion;
use crate::movement_input::MovementInput;
use crate::player_load::PlayerLoad;
use crate::respawn_screen;
use mcrs_minecraft_client_connection::{ClientNetworkSystems, ConnectionEnded};
use mcrs_minecraft_client_session::{
    EntityDataPlugin, JoinedGamePlugin, LocalPlayer, SessionSet, session_boundary,
};
use mcrs_minecraft_engine_damage::{DamageSet, HealthRequestPlugin, HurtTimerCountPlugin};
use mcrs_minecraft_engine_mob_attributes::AttributeEditPlugin;
use mcrs_minecraft_experience::Experience;

pub struct ClientPlayerPlugin;

impl Plugin for ClientPlayerPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<LocalPlayer, PlayerLoad>()
            .register_required_components::<LocalPlayer, HealthPackets>()
            .register_required_components::<LocalPlayer, Experience>();
        joined_game_packets::add_observers(app);
        if !app.is_plugin_added::<JoinedGamePlugin>() {
            app.add_plugins(JoinedGamePlugin);
        }
        if !app.is_plugin_added::<EntityDataPlugin>() {
            app.add_plugins(EntityDataPlugin);
        }
        if !app.is_plugin_added::<GameModePlugin>() {
            app.add_plugins(GameModePlugin);
        }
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
            DamageSet::FrameRequests.after(ClientNetworkSystems::Receive),
        );
        app.add_message::<ConnectionEnded>().add_systems(
            Update,
            experience::reset_experience
                .in_set(SessionSet::Clear)
                .run_if(session_boundary),
        );
        app.init_resource::<MovementInput>()
            .add_observer(experience::on_set_experience)
            .add_observer(experience::on_local_player_spawned)
            .add_observer(health_packets::on_set_health)
            .add_observer(health_packets::on_set_entity_data)
            .add_observer(health_packets::on_damage_event)
            .add_observer(health_packets::on_local_player_spawned)
            .add_observer(respawn_screen::on_game_event)
            .add_observer(local_motion::on_local_player_spawned)
            .add_observer(local_motion::on_set_entity_data);
    }
}
