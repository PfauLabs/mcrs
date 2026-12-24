use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_engine_entity_motion_state::{MotionEffects, MotionPass, MotionSteps, Movers};
use mcrs_minecraft_engine_tick::GameTickSystems;

use crate::fly::fly;
use crate::launch::show_launched;
use crate::projectile::Projectile;
use crate::settle::{Flown, settle_flight};

#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectilePlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProjectileSet;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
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
                (fly, settle_flight)
                    .chain()
                    .run_if(any_with_component::<Projectile>)
                    .in_set(ProjectileSet),
            );
    }
}
