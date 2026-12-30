use bevy_app::{App, FixedUpdate, Plugin, PostUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::query::With;
use mcrs_minecraft_client_column_cache::{ClientSectionsPlugin, ColumnChange, ColumnStore};
use mcrs_minecraft_client_connection::{ClientNetworkSystems, ConnectionEnded};
use mcrs_minecraft_client_player::{LocalPlayerTick, local_player_death_ended};
use mcrs_minecraft_client_session::{
    EntityDataPlugin, JoinedGamePlugin, SessionSet, session_boundary,
};
use mcrs_minecraft_client_world_time::WorldTimePlugin;
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::{Contacts, ViewerMotionPlugin, wake_near_changed_blocks};
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_visual::EntityTickPlugin;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, AttributeEditPlugin};
use mcrs_minecraft_engine_section::SectionMembershipSet;
use mcrs_minecraft_entity_visual::{ClientEntityTick, Motion};
use mcrs_minecraft_server_ticking::WorldTicks;

use crate::fuse::burn_fuses;
use crate::network_entities::{NetworkEntities, clear_network_entities};
use crate::orb_interpolation::step_orb_turns;
use crate::passengers::{seat_local_player, stop_local_passenger, stop_passengers};
use crate::receive::{self, EntityDamaged, sync_scale};
use crate::remembered_vehicle::RememberedVehicle;
use crate::remove_spent_entities::remove_spent_entities;
use crate::simulated_step::ViewerBlocks;
use crate::velocity_approach::tick_velocities;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClientEntityMotion;

pub struct ClientEntityPlugin;

impl Plugin for ClientEntityPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ViewerMotionPlugin::<ViewerBlocks<'static>>::default());
        if !app.is_plugin_added::<ClientSectionsPlugin>() {
            app.add_plugins(ClientSectionsPlugin);
        }
        if !app.is_plugin_added::<JoinedGamePlugin>() {
            app.add_plugins(JoinedGamePlugin);
        }
        if !app.is_plugin_added::<EntityDataPlugin>() {
            app.add_plugins(EntityDataPlugin);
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
            .add_message::<EntityDamaged>()
            .add_plugins(EntityTickPlugin::<ColumnStore>::default())
            .configure_sets(FixedUpdate, MotionPass.after(ClientEntityTick))
            .configure_sets(FixedUpdate, MotionSteps.in_set(WorldTicks))
            .add_systems(
                FixedUpdate,
                (
                    tick_velocities
                        .after(ClientEntityTick)
                        .in_set(ClientEntityMotion),
                    wake_near_changed_blocks::<ColumnChange>
                        .run_if(on_message::<ColumnChange>)
                        .after(SectionMembershipSet::AfterStages)
                        .before(MotionPass),
                    stop_passengers
                        .after(tick_velocities)
                        .run_if(any_with_component::<Riding>),
                    stop_local_passenger
                        .before(LocalPlayerTick)
                        .run_if(any_with_component::<Riding>),
                    seat_local_player
                        .after(LocalPlayerTick)
                        .after(ClientEntityTick)
                        .run_if(any_with_component::<Riding>)
                        .run_if(not(local_player_death_ended)),
                    step_orb_turns.after(ClientEntityTick).before(MotionPass),
                    (burn_fuses, remove_spent_entities)
                        .chain()
                        .in_set(WorldTicks)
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

fn project_simulated_positions(
    mut entities: Populated<(&Transform, &mut Motion), (Changed<Transform>, With<Contacts>)>,
) {
    for (transform, mut motion) in &mut entities {
        let position = transform.translation;
        if motion.current.position != position {
            motion.current.position = position;
        }
    }
}
