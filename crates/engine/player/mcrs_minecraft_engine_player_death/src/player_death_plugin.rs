use crate::respawn_players::respawn_players;
use crate::send_health::send_health;
use crate::send_kill::send_kill;
use crate::signal_hits::signal_player_hits;
use crate::unload_dead_players::unload_dead_players;
use crate::{DeathMessage, PlayerDeathSet};
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_damage::{DamagePlugin, DamageSet, Damaged};
use mcrs_minecraft_engine_health::{Died, HealthSet, RespawnRequest};
use mcrs_minecraft_engine_mob_attributes::MobAttributesPlugin;
use mcrs_minecraft_engine_player::PublishPlayerEntries;
use mcrs_minecraft_engine_player_flow::EnterLevelSet;
use mcrs_minecraft_engine_player_state::{OwnAttributesSet, PlayerMotionSet};
use mcrs_minecraft_engine_tick::TickSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerDeathPlugin;

impl Plugin for PlayerDeathPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DamagePlugin>() {
            app.add_plugins(DamagePlugin);
        }
        if !app.is_plugin_added::<MobAttributesPlugin>() {
            app.add_plugins(MobAttributesPlugin);
        }
        app.add_systems(
            FixedUpdate,
            send_health
                .in_set(TickSet::Project)
                .after(DamageSet::Report)
                .after(HealthSet::Clamp)
                .after(OwnAttributesSet),
        );
        app.add_systems(
            FixedUpdate,
            signal_player_hits
                .run_if(on_message::<Damaged>)
                .in_set(TickSet::Project)
                .after(DamageSet::Report)
                .after(PublishPlayerEntries)
                .after(send_health),
        );
        app.add_message::<DeathMessage>();
        app.configure_sets(
            FixedUpdate,
            (
                PlayerDeathSet::Describe
                    .in_set(TickSet::WorldWrite)
                    .after(DamageSet::Report),
                PlayerDeathSet::Notify
                    .in_set(TickSet::WorldWrite)
                    .after_ignore_deferred(PlayerDeathSet::Describe)
                    .before_ignore_deferred(PlayerDeathSet::Respawn),
                PlayerDeathSet::Announce
                    .in_set(TickSet::Project)
                    .after_ignore_deferred(send_health)
                    .before_ignore_deferred(signal_player_hits),
            ),
        );
        app.add_systems(
            FixedUpdate,
            send_kill
                .run_if(on_message::<Died>.or_else(on_message::<DeathMessage>))
                .in_set(PlayerDeathSet::Notify),
        );
        app.add_systems(
            FixedUpdate,
            unload_dead_players
                .run_if(on_message::<Died>)
                .in_set(TickSet::Project),
        );
        app.add_message::<RespawnRequest>();
        app.add_systems(
            FixedUpdate,
            respawn_players
                .run_if(on_message::<RespawnRequest>)
                .in_set(PlayerDeathSet::Respawn),
        );
        app.configure_sets(
            FixedUpdate,
            (
                PlayerDeathSet::Respawn
                    .in_set(TickSet::WorldWrite)
                    .after_ignore_deferred(DamageSet::Report)
                    .before(HealthSet::Requests),
                EnterLevelSet
                    .in_set(TickSet::WorldWrite)
                    .after(PlayerDeathSet::Respawn)
                    .before_ignore_deferred(PlayerMotionSet::Requests),
            ),
        );
    }
}
