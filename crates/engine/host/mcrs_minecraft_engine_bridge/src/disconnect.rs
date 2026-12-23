use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query, ResMut};
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bus::server_side_connection_event::Leave;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, Session, SessionAnchors, SessionPlacement,
};

use crate::bridge_queue::OutboundQueue;
use crate::dim_inputs::DimInputs;
use crate::session::{HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn};

pub type LeavingSessions<'w, 's> = Query<
    'w,
    's,
    (
        &'static Session,
        &'static mut SessionPlacement,
        Option<&'static SessionConnection>,
        Option<&'static GameProfile>,
    ),
>;

#[derive(Component, Debug)]
pub struct Departing {
    pub dim: Entity,
    pub session: PlayerSession,
}

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "disconnect::on_player_disconnect", skip_all)
)]
pub fn on_player_disconnect(
    trigger: On<Remove<ServerSideConnection>>,
    connection_refs: Query<&HostAnchorRef>,
    mut sessions: LeavingSessions,
    mut dim_channels: ResMut<DimInputs>,
    mut commands: Commands,
) {
    let Ok(host_anchor_ref) = connection_refs.get(trigger.event().entity) else {
        return;
    };
    process_disconnect(
        host_anchor_ref.0,
        sessions.reborrow(),
        &mut dim_channels,
        commands.reborrow(),
    );
}

pub fn process_disconnect(
    host_anchor: Entity,
    mut sessions: LeavingSessions,
    dim_channels: &mut DimInputs,
    mut commands: Commands,
) {
    let Ok((session, mut placement, connection, profile)) = sessions.get_mut(host_anchor) else {
        return;
    };

    let place = placement.place();
    let releasing = despawn_from_dim(session.0, place, dim_channels);
    if place.in_world()
        && let Some(profile) = profile
        && let Some(dim) = place.dim()
    {
        let departing = commands
            .spawn((
                profile.clone(),
                Departing {
                    dim,
                    session: session.0,
                },
            ))
            .id();
        if !releasing {
            commands.queue(move |world: &mut World| release_departing(world, departing));
        }
    }
    placement.set(Place::Unplaced);

    if let Some(connection) = connection
        && let Ok(mut socket_entity) = commands.get_entity(connection.entity())
    {
        socket_entity.try_remove::<OutboundQueue>();
    }

    if let Ok(mut anchor_entity) = commands.get_entity(host_anchor) {
        anchor_entity.try_despawn();
    }
}

pub fn despawn_from_dim(
    session: PlayerSession,
    place: Place,
    dim_channels: &mut DimInputs,
) -> bool {
    place.dim().is_some_and(|dim| {
        dim_channels.send_control(dim, ToDim::Despawn(InboundPlayerDespawn { session }))
    })
}

pub fn release_departing(world: &mut World, departing: Entity) {
    if world.get::<Departing>(departing).is_none() {
        return;
    }
    world.trigger(Leave { entity: departing });
    world.flush();
    world.despawn(departing);
}

pub struct DisconnectProtocolPlugin;

impl Plugin for DisconnectProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SessionAnchors>();
        app.add_observer(on_player_disconnect);
    }
}
