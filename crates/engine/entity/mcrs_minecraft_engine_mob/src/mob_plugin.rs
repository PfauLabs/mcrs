use crate::entity_writes::EntityWrites;
use crate::entity_writes::apply_entity_writes;
use crate::entity_writes::has_writes;
use crate::mob_changes::MobChanges;
use crate::mob_changes::clear_mob_changes;
use crate::mob_changes::has_mob_changes;
use crate::mob_index::MobIndex;
use crate::mob_index::forget_mob;
use crate::mob_index::index_mob;
use crate::physics_tables::PhysicsTablesBuild;
use crate::physics_tables::build_tables;
use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobPlugin;

impl Plugin for MobPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MobIndex>();
        app.init_resource::<MobChanges>();
        app.init_resource::<EntityWrites>();
        app.add_observer(index_mob);
        app.add_observer(forget_mob);
        app.add_systems(
            FixedUpdate,
            build_tables
                .run_if(
                    resource_exists::<Blocks>
                        .and_then(resource_exists_and_changed::<CurrentRegistries>),
                )
                .in_set(PhysicsTablesBuild)
                .in_set(TickSet::DomainInput),
        );
        app.add_systems(
            FixedUpdate,
            (
                apply_entity_writes
                    .run_if(has_writes)
                    .in_set(TickSet::Simulate)
                    .before(MotionPass),
                apply_entity_writes
                    .run_if(has_writes)
                    .in_set(TickSet::WorldWrite)
                    .after(DamageSet::Report),
            ),
        );
        app.configure_sets(
            FixedUpdate,
            MobPublish
                .in_set(TickSet::Project)
                .before(clear_mob_changes),
        );
        app.add_systems(
            FixedUpdate,
            clear_mob_changes
                .run_if(has_mob_changes)
                .in_set(TickSet::Project),
        );
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobPublish;
