use crate::hide_dead_players::hide_dead_players;
use crate::player_invulnerability::fill_player_invulnerability;
use crate::respawn_players::{
    HiddenForRespawn, RespawnedInPlace, respawn_players, show_respawned_players, start_level_load,
};
use crate::send_health::send_health;
use crate::send_kill::send_kill;
use crate::signal_hits::signal_player_hits;
use crate::unload_dead_players::unload_dead_players;
use crate::{DeathMessage, PlayerDeathSet};
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_damage::Defence;
use mcrs_minecraft_engine_damage::{
    DamagePlugin, DamageSet, Damaged, Died, InitialHealth, RespawnRequest, spawn_health,
};
use mcrs_minecraft_engine_entity::{ChangeDimensionRequest, Player};
use mcrs_minecraft_engine_player::PoseSystems;
use mcrs_minecraft_engine_player_flow::max_health;
use mcrs_minecraft_engine_player_state::{OwnAttributesSet, PlayerMotionSet};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_attribute::AttributeInstances;

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerDeathPlugin;

impl Plugin for PlayerDeathPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DamagePlugin>() {
            app.add_plugins(DamagePlugin);
        }
        app.add_observer(give_spawned_player_health);
        app.add_systems(
            FixedUpdate,
            fill_player_invulnerability
                .after(TickSet::ClientInput)
                .before(DamageSet::PacketCollect),
        );
        app.add_systems(
            FixedUpdate,
            send_health
                .in_set(TickSet::Project)
                .after(DamageSet::Report)
                .after(OwnAttributesSet),
        );
        app.add_systems(
            FixedUpdate,
            signal_player_hits
                .run_if(on_message::<Damaged>)
                .in_set(TickSet::Project)
                .after(DamageSet::Report)
                .after(PoseSystems::Publish)
                .after(send_health),
        );
        app.add_message::<DeathMessage>();
        app.configure_sets(
            FixedUpdate,
            PlayerDeathSet::Describe
                .in_set(TickSet::WorldWrite)
                .after(DamageSet::Apply),
        );
        app.add_systems(
            FixedUpdate,
            send_kill
                .run_if(on_message::<Died>.or_else(on_message::<DeathMessage>))
                .in_set(PlayerDeathSet::Notify)
                .after(PlayerDeathSet::Describe)
                .after(DamageSet::Report)
                .after(send_health),
        );
        app.configure_sets(
            FixedUpdate,
            (PlayerDeathSet::Notify, PlayerDeathSet::Announce)
                .chain()
                .in_set(TickSet::Project)
                .before(signal_player_hits),
        );
        app.add_systems(
            FixedUpdate,
            hide_dead_players
                .in_set(TickSet::Project)
                .after(signal_player_hits),
        );
        app.add_systems(
            FixedUpdate,
            unload_dead_players
                .run_if(on_message::<Died>)
                .in_set(TickSet::Project),
        );
        app.add_message::<RespawnRequest>();
        app.add_message::<ChangeDimensionRequest>();
        app.add_systems(
            FixedUpdate,
            (
                show_respawned_players.run_if(any_with_component::<HiddenForRespawn>),
                respawn_players.run_if(on_message::<RespawnRequest>),
            )
                .chain()
                .in_set(TickSet::WorldWrite)
                .after(DamageSet::PlayerCount)
                .before(DamageSet::Requests),
        );
        app.add_message::<RespawnedInPlace>();
        app.add_systems(
            FixedUpdate,
            start_level_load
                .run_if(on_message::<RespawnedInPlace>)
                .in_set(TickSet::WorldWrite)
                .after(PlayerMotionSet::Requests),
        );
    }
}

fn give_spawned_player_health(
    add: On<Add<Player>>,
    attributes: Query<&AttributeInstances>,
    mut commands: Commands,
) {
    let player = add.event().entity;
    let mut spawned = commands.entity(player);
    spawned.insert_if_new(Defence::default());
    spawn_health(
        spawned,
        InitialHealth::new(max_health(attributes.get(player).ok())),
    );
}
