use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_session::{SessionAnchors, SessionPlacement};

use crate::column_views::DimColumns;
use crate::departure_routing;
use crate::muxer_link::{self, Answers};
use crate::open_lines;
use crate::packet_delivery;
use mcrs_minecraft_engine_bridge::{Departing, DimInputs};
use mcrs_minecraft_engine_channel::{ClientOutput, DimDelivered, LineEnded, ToDim};
use mcrs_minecraft_engine_player_flow::OrderedPlayer;

pub fn receive_dim_outputs(world: &mut World) {
    let delivered: Vec<DimDelivered> = world
        .get_resource_mut::<Messages<DimDelivered>>()
        .map(|mut messages| messages.drain().collect())
        .unwrap_or_default();
    let departs = delivered
        .iter()
        .any(|delivered| !delivered.departures.is_empty());
    muxer_link::deliver_answers(
        world,
        if departs {
            Answers::All
        } else {
            Answers::Ready
        },
    );
    let mut orders = Vec::new();
    let mut handoffs = Vec::new();
    let mut line_ends = Vec::new();
    for DimDelivered {
        dim,
        client:
            ClientOutput {
                packets,
                released,
                tiles,
                orders: ordered,
                handoffs: handed_off,
                line_ends: ended,
                views,
                column_versions,
                column_changes,
                positions,
                block_acks,
            },
        departures,
    } in delivered
    {
        muxer_link::receive(
            world,
            dim,
            DimColumns {
                views,
                versions: column_versions,
                changes: column_changes,
                positions,
                acks: block_acks,
            },
        );
        orders.extend(ordered);
        handoffs.extend(handed_off);
        line_ends.extend(ended);
        if !packets.is_empty() {
            packet_delivery::deliver_all(world, packets);
        }
        if !released.is_empty() {
            forget_departures(world, |departing| {
                departing.dim == dim && released.contains(&departing.session)
            });
        }
        muxer_link::publish(world, dim, tiles);
        for departure in departures {
            departure_routing::route_departure(world, dim, departure);
        }
    }
    for order in orders {
        route_order(world, order);
    }
    for ended in line_ends {
        open_lines::settle(world, ended);
    }
    for handoff in handoffs {
        let to = handoff.to;
        let unsent = handoff.line_id.map(|line| LineEnded {
            line,
            output: handoff.output,
            handoffs: 0,
        });
        let sent = world
            .get_resource_mut::<DimInputs>()
            .is_some_and(|mut inputs| inputs.send_control(to, ToDim::Command(Box::new(handoff))));
        if !sent {
            tracing::error!(dim = ?to, "a command run goes on in a dimension that takes no input");
            if let Some(unsent) = unsent {
                open_lines::settle(world, unsent);
            }
        }
    }
    muxer_link::send(world);
    muxer_link::deliver_answers(world, Answers::Ready);
}

fn route_order(world: &mut World, order: OrderedPlayer) {
    let session = order.session;
    let dim = world
        .get_resource::<SessionAnchors>()
        .and_then(|anchors| anchors.get(session))
        .and_then(|anchor| world.get::<SessionPlacement>(anchor))
        .and_then(|placement| placement.place().dim());
    let sent = dim.is_some_and(|dim| {
        world
            .get_resource_mut::<DimInputs>()
            .is_some_and(|mut inputs| inputs.send_control(dim, ToDim::Order(order)))
    });
    if !sent {
        tracing::error!(?session, "an order names a player that no dimension holds");
    }
}

pub fn forget_departures(world: &mut World, matches: impl Fn(&Departing) -> bool) {
    let released: Vec<Entity> = world
        .query::<(Entity, &Departing)>()
        .iter(world)
        .filter(|(_, departing)| matches(departing))
        .map(|(entity, _)| entity)
        .collect();
    for entity in released {
        world.despawn(entity);
    }
}
