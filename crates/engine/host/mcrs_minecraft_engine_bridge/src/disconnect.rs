use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query, ResMut};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, Session, SessionAnchors, SessionPlacement,
};

use crate::dim_inputs::DimInputs;
use crate::session::HostAnchorRef;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn};

#[derive(Component, Debug)]
pub struct Departing {
    pub dim: Entity,
    pub session: PlayerSession,
    pub profile: GameProfile,
}

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "disconnect::on_player_disconnect", skip_all)
)]
fn on_player_disconnect(
    trigger: On<Remove<ServerSideConnection>>,
    connections: Query<&HostAnchorRef>,
    mut sessions: Query<(&Session, &mut SessionPlacement, Option<&GameProfile>)>,
    mut dim_channels: ResMut<DimInputs>,
    mut commands: Commands,
) {
    let Ok(&HostAnchorRef(host_anchor)) = connections.get(trigger.event().entity) else {
        return;
    };
    let Ok((session, mut placement, profile)) = sessions.get_mut(host_anchor) else {
        return;
    };

    let place = placement.place();
    let dim = place.dim();
    let releasing = dim.is_some_and(|dim| {
        let despawn = InboundPlayerDespawn { session: session.0 };
        dim_channels.send_control(dim, ToDim::Despawn(despawn))
    });
    let mut left = None;
    if place.in_world()
        && let (Some(dim), Some(profile)) = (dim, profile)
    {
        let profile = profile.clone();
        if releasing {
            commands.spawn(Departing {
                dim,
                session: session.0,
                profile,
            });
        } else {
            left = Some(profile);
        }
    }
    placement.set(Place::Unplaced);
    commands.entity(host_anchor).try_despawn();

    if let Some(profile) = left {
        commands.trigger(Leave { profile });
    }
}

fn report_leave(
    removed: On<Remove<Departing>>,
    departing: Query<&Departing>,
    mut commands: Commands,
) {
    if let Ok(departing) = departing.get(removed.event().entity) {
        commands.trigger(Leave {
            profile: departing.profile.clone(),
        });
    }
}

pub struct DisconnectProtocolPlugin;

impl Plugin for DisconnectProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SessionAnchors>();
        app.add_observer(on_player_disconnect);
        app.add_observer(report_leave);
    }
}
