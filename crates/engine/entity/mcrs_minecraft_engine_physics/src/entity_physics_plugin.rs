use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::ApplyDeferred;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use mcrs_minecraft_engine_damage::DamagePlugin;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::CellEntityIds;
use mcrs_minecraft_engine_entity_motion_state::MotionEffects;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_mob::MobPlugin;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::PhysicsTablesBuild;
use mcrs_minecraft_engine_mob_attributes::MobAttributesPlugin;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_registries::CurrentRegistries;

use crate::EntityMotionPlugin;
use crate::crowd_damage_type::CrowdDamageType;
use crate::crowd_damage_type::find_crowd_damage_type;
use crate::crowd_hits::has_crowds;
use crate::crowd_hits::hit_crowds;
use crate::despawn_expired::despawn_expired;
use crate::despawn_expired::has_expired;
use crate::mob_spawn::WaitingSpawns;
use crate::mob_spawn::has_waiting_spawns;
use crate::mob_spawn::spawn_mob_entities;

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityPhysicsPlugin;

impl Plugin for EntityPhysicsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EntityMotionPlugin>() {
            app.add_plugins(EntityMotionPlugin);
        }
        if !app.is_plugin_added::<DamagePlugin>() {
            app.add_plugins(DamagePlugin);
        }
        if !app.is_plugin_added::<MobAttributesPlugin>() {
            app.add_plugins(MobAttributesPlugin);
        }
        if !app.is_plugin_added::<MobPlugin>() {
            app.add_plugins(MobPlugin);
        }
        app.init_resource::<BirthClock>();
        app.init_resource::<CellEntityIds>();
        app.init_resource::<CrowdDamageType>();
        app.init_resource::<WaitingSpawns>();
        app.add_message::<MobSpawnRequest>();
        app.add_systems(
            FixedUpdate,
            (
                find_crowd_damage_type.run_if(resource_exists_and_changed::<CurrentRegistries>),
                spawn_mob_entities
                    .run_if(on_message::<MobSpawnRequest>.or_else(has_waiting_spawns)),
                ApplyDeferred,
            )
                .chain()
                .in_set(TickSet::DomainInput)
                .after(PhysicsTablesBuild),
        );
        app.add_systems(
            FixedUpdate,
            (
                despawn_expired
                    .run_if(has_expired)
                    .in_set(MotionPass)
                    .after(MotionEffects),
                hit_crowds.run_if(has_crowds).in_set(DamageSet::Collect),
            ),
        );
    }
}
