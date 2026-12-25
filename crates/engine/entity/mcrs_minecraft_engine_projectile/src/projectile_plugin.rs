use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity_data::EntityDataAppExt;
use mcrs_minecraft_engine_entity_motion_state::{
    BodySet, MotionEffects, MotionPass, MotionSteps, Movers,
};
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_tick::GameTickSystems;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index::NO_GRAVITY;

use crate::fly::fly;
use crate::launch::show_launched;
use crate::projectile::Projectile;
use crate::settle::{Flown, hold_velocities, settle_flight};
use crate::weightless::Weightless;

#[derive(Debug, Default)]
pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimProjectilePlugin);
    }
}

#[derive(Clone, Copy)]
struct DimProjectilePlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProjectileSet;

impl Plugin for DimProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.entity_data(EntityType::ALL)
            .entry::<Weightless>(NO_GRAVITY);
        app.init_resource::<Flown>()
            .init_resource::<Movers>()
            .init_resource::<BodyGrid>()
            .add_observer(show_launched)
            .configure_sets(
                FixedUpdate,
                ProjectileSet
                    .in_set(MotionPass)
                    .in_set(GameTickSystems)
                    .after(MotionSteps)
                    .before(MotionEffects),
            )
            .add_systems(
                FixedUpdate,
                (
                    (fly, settle_flight)
                        .chain()
                        .run_if(any_with_component::<Projectile>)
                        .in_set(ProjectileSet),
                    hold_velocities
                        .run_if(any_with_component::<Projectile>)
                        .after(BodySet::Requests)
                        .before(MobPublish),
                ),
            );
    }
}
