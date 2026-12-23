use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;

use crate::muxer_link::MuxerLink;
use crate::packet_delivery;
use mcrs_minecraft_engine_bridge::DimInputs;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_channel::{DimClosed, DimOpened};
use mcrs_minecraft_engine_session::{Place, Session, SessionPlacement};
use mcrs_minecraft_text::Text;

pub fn receive_dim_lifecycle(world: &mut World) {
    let opened: Vec<DimOpened> = world
        .get_resource_mut::<Messages<DimOpened>>()
        .map(|mut messages| messages.drain().collect())
        .unwrap_or_default();
    for DimOpened { dim } in opened {
        world.get_resource_or_init::<DimInputs>().insert(dim);
    }
    let closed: Vec<DimClosed> = world
        .get_resource_mut::<Messages<DimClosed>>()
        .map(|mut messages| messages.drain().collect())
        .unwrap_or_default();
    for DimClosed { dim } in closed {
        if let Some(mut inputs) = world.get_resource_mut::<DimInputs>() {
            inputs.remove(dim);
        }
        if let Some(mut muxer) = world.get_resource_mut::<MuxerLink>() {
            muxer.close_dim(dim);
        }
    }
}

pub fn disconnect_players(world: &mut World, closing: &[Entity]) {
    if closing.is_empty() {
        return;
    }
    let mut in_world = Vec::new();
    for (&Session(session), mut placement) in world
        .query::<(&Session, &mut SessionPlacement)>()
        .iter_mut(world)
    {
        match placement.place() {
            Place::Preparing(dim) if closing.contains(&dim) => placement.set(Place::Unplaced),
            Place::Joining(dim) | Place::InDim(dim) if closing.contains(&dim) => {
                in_world.push(session);
            }
            _ => {}
        }
    }
    for session in in_world {
        packet_delivery::disconnect(
            world,
            session,
            DisconnectCause::DimensionClosed,
            Text::text("The dimension closed."),
        );
    }
}
