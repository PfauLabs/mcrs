use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::query::{With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{
    any_match_filter, resource_exists, resource_exists_and_changed,
};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_damage::{DamagePlugin, DamageSet};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::BlockContacts;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet, tick_runs_normally};
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::drowning::tick_player_air;
use crate::fire::{burn_mobs, burn_players, clear_fire_at_death, touch_players};
use crate::fire_types::{FireTypes, bake_fire_types};

#[derive(Clone, Copy, Debug, Default)]
pub struct FireDamagePlugin;

impl Plugin for FireDamagePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DamagePlugin>() {
            app.add_plugins(DamagePlugin);
        }
        app.init_resource::<FireTypes>()
            .init_resource::<BlockContacts>()
            .init_resource::<BirthClock>()
            .add_observer(clear_fire_at_death)
            .add_systems(
                FixedUpdate,
                (
                    bake_fire_types
                        .run_if(resource_exists_and_changed::<CurrentRegistries>)
                        .in_set(TickSet::DomainInput),
                    (
                        burn_mobs
                            .run_if(any_match_filter::<(With<Age>, Without<Player>)>)
                            .run_if(tick_runs_normally)
                            .in_set(DamageSet::Collect)
                            .before(DamageSet::CollectCrowds),
                        burn_players
                            .in_set(DamageSet::PlayerCollect)
                            .before(tick_player_air),
                        touch_players
                            .in_set(DamageSet::PlayerCollect)
                            .after(burn_players)
                            .after(tick_player_air),
                    )
                        .run_if(resource_exists::<Blocks>),
                ),
            );
    }
}
