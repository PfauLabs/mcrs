use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;

use crate::dim_outputs::forget_departures;
use crate::muxer_link::MuxerLink;
use crate::tab_list_plugin;
use mcrs_minecraft_engine_bridge::{DimInputs, run_pending_flush};
use mcrs_minecraft_engine_bus::{DisconnectCause, PacketPayload, PacketTarget, to_target};
use mcrs_minecraft_engine_channel::{DimClosed, DimOpened};
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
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
        tab_list_plugin::close_dimension(world, dim);
        forget_departures(world, |departing| departing.dim == dim);
    }
}

pub fn disconnect_players(world: &mut World, closing: &[Entity]) {
    if closing.is_empty() {
        return;
    }
    for mut placement in world.query::<&mut SessionPlacement>().iter_mut(world) {
        if let Place::Preparing(dim) = placement.place()
            && closing.contains(&dim)
        {
            placement.set(Place::Unplaced);
        }
    }
    world.write_message_batch(closing.iter().map(|&dim| {
        to_target(
            PacketTarget::AllInDim(dim),
            PacketPayload::Disconnect {
                cause: DisconnectCause::DimensionClosed,
                reason: Text::plain("The dimension closed."),
            },
        )
    }));
    run_pending_flush(world);
}
