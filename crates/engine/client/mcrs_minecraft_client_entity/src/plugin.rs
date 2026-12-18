use bevy_app::{App, FixedUpdate, Plugin, PostUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::SystemCondition;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_connection::ConnectionEnded;
use mcrs_minecraft_client_session::{ClientPhysicsTables, SessionSet, session_boundary};
use mcrs_minecraft_engine_entity_motion::MotionPassPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_motion_state::{MotionPass, MotionState};
use mcrs_minecraft_engine_entity_visual::EntityTickPlugin;
use mcrs_minecraft_entity_visual::{ClientEntityTick, Motion, ServerTicking};

use crate::fuse::burn_fuses;
use crate::motion_tick::{MotionTick, advance_motion_tick};
use crate::network_entities::{NetworkEntities, clear_network_entities};
use crate::orb_interpolation::step_orb_interpolations;
use crate::receive::{self, EntityDamaged};
use crate::remove_spent_entities::remove_spent_entities;
use crate::simulated_step::{
    hold_entities_that_do_not_step, step_simulated_entities, stir_changed_blocks, tiles_stirred,
};
use crate::tracked_velocity::tick_velocities;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClientEntityMotion;

pub struct ClientEntityPlugin;

impl Plugin for ClientEntityPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MotionPassPlugin>() {
            app.add_plugins(MotionPassPlugin);
        }
        app.add_message::<ConnectionEnded>()
            .init_resource::<NetworkEntities>()
            .init_resource::<MotionTick>()
            .add_message::<ColumnChange>()
            .add_message::<EntityDamaged>()
            .add_plugins(EntityTickPlugin::<ColumnStore>::default())
            .configure_sets(FixedUpdate, MotionPass.after(ClientEntityTick))
            .add_systems(
                FixedUpdate,
                (
                    tick_velocities
                        .after(ClientEntityTick)
                        .in_set(ClientEntityMotion),
                    (
                        advance_motion_tick,
                        stir_changed_blocks
                            .run_if(on_message::<ColumnChange>.or_else(tiles_stirred)),
                    )
                        .before(MotionPass),
                    step_orb_interpolations
                        .after(ClientEntityTick)
                        .before(MotionPass),
                    hold_entities_that_do_not_step.in_set(MotionRelease),
                    step_simulated_entities
                        .run_if(resource_exists::<ColumnStore>)
                        .run_if(resource_exists::<ClientPhysicsTables>)
                        .in_set(MotionSteps),
                    (
                        burn_fuses,
                        remove_spent_entities
                            .run_if(resource_exists::<ColumnStore>)
                            .run_if(resource_exists::<ClientPhysicsTables>),
                    )
                        .chain()
                        .after(MotionPass),
                    project_simulated_positions
                        .before(ClientEntityTick)
                        .in_set(ClientEntityMotion),
                    project_simulated_positions
                        .after(remove_spent_entities)
                        .in_set(ClientEntityMotion),
                ),
            )
            .add_systems(
                PostUpdate,
                project_simulated_positions.in_set(ClientEntityMotion),
            )
            .add_systems(
                Update,
                (clear_network_entities, reset_server_ticking)
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            );
        receive::add_observers(app);
    }
}

fn reset_server_ticking(mut ticking: ResMut<ServerTicking>) {
    ticking.set_if_neq(ServerTicking::default());
}

fn project_simulated_positions(
    mut entities: Populated<(&MotionState, &mut Motion), Changed<MotionState>>,
) {
    for (MotionState(state), mut motion) in &mut entities {
        let position = state.body.position;
        let on_ground = state.body.flags.on_ground;
        let in_water = state.body.in_water;
        if motion.current.position != position
            || motion.on_ground != on_ground
            || motion.in_water != in_water
        {
            motion.current.position = position;
            motion.on_ground = on_ground;
            motion.in_water = in_water;
        }
    }
}
