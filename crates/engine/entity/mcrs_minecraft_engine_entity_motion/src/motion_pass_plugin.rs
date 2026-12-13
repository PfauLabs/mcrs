use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_body_grid::BodyGrid;

use mcrs_minecraft_engine_entity_motion_state::MotionEffects;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_motion_state::Movers;

use crate::CrowdCandidates;
use crate::Expired;
use crate::StirredTiles;
use crate::body_grid_owner::own_body_grid;
use crate::motion_collection::MoverQueues;
use crate::motion_collection::collect_movers;
use crate::motion_collection::collect_step_effects;
use crate::motion_collection::movers_pending;
use crate::motion_collection::step_effects_pending;
use crate::regrids::Regrids;
use crate::regrids::leave_grid;

#[derive(Clone, Copy, Debug, Default)]
pub struct MotionPassPlugin;

impl Plugin for MotionPassPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StirredTiles>();
        app.init_resource::<Movers>();
        app.init_resource::<MoverQueues>();
        app.init_resource::<BodyGrid>();
        app.init_resource::<Regrids>();
        app.init_resource::<CrowdCandidates>();
        app.init_resource::<Expired>();
        app.add_observer(leave_grid);
        app.configure_sets(
            FixedUpdate,
            (MotionRelease, MotionSteps, MotionEffects)
                .chain()
                .in_set(MotionPass),
        );
        app.add_systems(
            FixedUpdate,
            (
                own_body_grid
                    .in_set(MotionPass)
                    .after(MotionRelease)
                    .before(MotionSteps),
                (
                    collect_movers.run_if(movers_pending),
                    collect_step_effects.run_if(step_effects_pending),
                )
                    .in_set(MotionEffects),
            ),
        );
    }
}
