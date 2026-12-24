use crate::muxer_link::{self, Answers};
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bridge::{DimInputs, OutboundFlush};
use mcrs_minecraft_engine_channel::{RoutedDeparture, ToDim};
use mcrs_minecraft_engine_player_flow::PlayerTransfer;
use mcrs_minecraft_engine_session::{Place, PlayerSession, SessionAnchors, SessionPlacement};

fn placed_anchor(host: &World, session: PlayerSession, source: Entity) -> Option<Entity> {
    host.get_resource::<SessionAnchors>()
        .and_then(|anchors| anchors.get(session))
        .filter(|&anchor| {
            host.get::<SessionPlacement>(anchor)
                .is_some_and(|placement| placement.place().dim() == Some(source))
        })
}

pub fn route_departure(host: &mut World, source: Entity, routed: RoutedDeparture) {
    let RoutedDeparture {
        departure,
        destination,
    } = routed;
    let arrives_in = placed_anchor(host, departure.session, source)
        .zip(destination)
        .filter(|&(anchor, destination)| hand_over(host, anchor, destination, departure.session))
        .map(|(_, destination)| destination);
    let Some(destination) = arrives_in else {
        tracing::error!(
            to = %departure.to,
            session = ?departure.session,
            "a player did not change dimension and returns where it was"
        );
        send(host, source, PlayerTransfer::Return(departure));
        return;
    };
    send(host, destination, PlayerTransfer::Arrive(departure));
}

fn send(host: &mut World, dim: Entity, transfer: PlayerTransfer) {
    let sent = host
        .get_resource_mut::<DimInputs>()
        .is_some_and(|mut inputs| inputs.send_control(dim, ToDim::Transfer(Box::new(transfer))));
    if !sent {
        tracing::error!(?dim, "a dimension that a player changes to takes no input");
    }
}

fn hand_over(
    host: &mut World,
    anchor: Entity,
    destination: Entity,
    session: PlayerSession,
) -> bool {
    muxer_link::leave(host, session);
    muxer_link::flush(host);
    muxer_link::deliver_answers(host, Answers::All);
    if let Err(error) = host.try_run_schedule(OutboundFlush) {
        tracing::warn!("the packets of a player leaving were not flushed: {error}");
    }
    let Some(mut placement) = host.get_mut::<SessionPlacement>(anchor) else {
        return false;
    };
    placement.set(Place::InDim(destination));
    true
}
