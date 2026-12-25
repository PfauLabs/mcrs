use crate::mob_index::MobIndex;
use crate::mob_index::forget_mob;
use crate::mob_index::index_mob;
use crate::mob_messages::MobSpawned;
use crate::mob_messages::MobSwung;
use crate::physics_tables::PhysicsTablesBuild;
use crate::physics_tables::bake_physics_tables;
use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_engine_tick::TickSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobPlugin;

impl Plugin for MobPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MobIndex>();
        app.add_message::<MobSpawned>();
        app.add_message::<MobSwung>();
        app.add_observer(index_mob);
        app.add_observer(forget_mob);
        app.add_systems(
            FixedUpdate,
            bake_physics_tables()
                .in_set(PhysicsTablesBuild)
                .in_set(TickSet::DomainInput),
        );
        app.configure_sets(FixedUpdate, MobPublish.in_set(TickSet::Project));
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobPublish;
