use bevy_app::{App, FixedUpdate, Plugin, PostUpdate, Update};
use bevy_ecs::prelude::*;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_connection::{ClientNetworkSystems, ConnectionEnded};
use mcrs_minecraft_client_player::{LocalPlayerTick, SendMovement, write_motion_inputs};
use mcrs_minecraft_client_session::{SessionSet, session_boundary};
use mcrs_minecraft_client_world_time::WorldTimePlugin;
use mcrs_minecraft_engine_bus::count_game_tick;
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_entity_motion::{Body, BodyRequestPlugin, ViewerMotionPlugin};
use mcrs_minecraft_engine_entity_motion_state::BodySet;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_visual::EntityTickPlugin;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, AttributeEditPlugin};
use mcrs_minecraft_entity_visual::{ClientEntityTick, Motion};
use mcrs_minecraft_server_ticking::WorldTicks;

use crate::fuse::burn_fuses;
use crate::network_entities::{NetworkEntities, clear_network_entities};
use crate::orb_interpolation::step_orb_turns;
use crate::passengers::{seat_local_player, stop_local_passenger, stop_passengers};
use crate::receive::{self, EntityDamaged, sync_scale};
use crate::remembered_vehicle::RememberedVehicle;
use crate::remove_spent_entities::remove_spent_entities;
use crate::simulated_step::{ViewerBlocks, stir_changed_blocks, tiles_stirred};
use crate::tracked_velocity::tick_velocities;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClientEntityMotion;

pub struct ClientEntityPlugin;

impl Plugin for ClientEntityPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ViewerMotionPlugin::<ViewerBlocks<'static>>::default());
        if !app.is_plugin_added::<BodyRequestPlugin>() {
            app.add_plugins(BodyRequestPlugin);
        }
        if !app.is_plugin_added::<AttributeEditPlugin>() {
            app.add_plugins(AttributeEditPlugin);
        }
        if !app.is_plugin_added::<WorldTimePlugin>() {
            app.add_plugins(WorldTimePlugin);
        }
        app.add_message::<ConnectionEnded>()
            .init_resource::<NetworkEntities>()
            .init_resource::<RememberedVehicle>()
            .add_message::<ColumnChange>()
            .add_message::<EntityDamaged>()
            .add_plugins(EntityTickPlugin::<ColumnStore>::default())
            .configure_sets(
                FixedUpdate,
                (
                    LocalPlayerTick.before(ClientEntityTick),
                    ClientEntityTick.after(count_game_tick),
                    MotionPass.after(ClientEntityTick),
                    MotionSteps.in_set(WorldTicks),
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    step_orb_turns
                        .after(ClientEntityTick)
                        .before(MotionPass)
                        .in_set(ClientEntityMotion),
                    tick_velocities
                        .after(step_orb_turns)
                        .in_set(ClientEntityMotion),
                    stir_changed_blocks
                        .run_if(on_message::<ColumnChange>.or_else(tiles_stirred))
                        .before(MotionPass),
                    stop_passengers
                        .after(tick_velocities)
                        .run_if(any_with_component::<Riding>),
                    stop_local_passenger
                        .in_set(LocalPlayerTick)
                        .before(write_motion_inputs)
                        .run_if(any_with_component::<Riding>),
                    seat_local_player
                        .after(ClientEntityMotion)
                        .before(SendMovement)
                        .run_if(any_with_component::<Riding>),
                    (burn_fuses, remove_spent_entities)
                        .chain()
                        .in_set(WorldTicks)
                        .after(MotionPass),
                    project_simulated_positions
                        .after(LocalPlayerTick)
                        .after(BodySet::PacketRequests)
                        .before(ClientEntityTick)
                        .in_set(ClientEntityMotion),
                    project_simulated_positions
                        .after(remove_spent_entities)
                        .after(BodySet::Requests)
                        .in_set(ClientEntityMotion),
                ),
            )
            .add_systems(
                PostUpdate,
                project_simulated_positions.in_set(ClientEntityMotion),
            )
            .configure_sets(
                Update,
                BodySet::ReceivedRequests.after(ClientNetworkSystems::Receive),
            )
            .add_systems(
                Update,
                sync_scale
                    .after(ClientNetworkSystems::Receive)
                    .run_if(on_message::<AttributeChanged>),
            )
            .add_systems(
                Update,
                clear_network_entities
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            );
        receive::add_observers(app);
    }
}

fn project_simulated_positions(mut entities: Populated<(&Body, &mut Motion), Changed<Body>>) {
    for (body, mut motion) in &mut entities {
        let position = body.state().position;
        let on_ground = body.state().flags.on_ground;
        if motion.current.position != position || motion.on_ground != on_ground {
            motion.current.position = position;
            motion.on_ground = on_ground;
        }
    }
}
