use core::{iter, mem, slice};

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors, SessionPlacement};
use rustc_hash::FxHashMap;

use crate::column_views::DimColumns;
use crate::departure_routing;
use crate::muxer_link::{self, Answers};
use crate::player_list;
use mcrs_minecraft_engine_bridge::{Departing, DimInputs, LeaveUnreported};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_channel::{ClientOutput, CommandHandoff, DimDelivered, ToDim};
use mcrs_minecraft_engine_connection::TickWake;
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_shared::{OutboundGameMode, OutboundListing};

#[derive(Resource, Default)]
struct Buffers {
    lists: ListBuffers,
    left: Vec<PlayerSession>,
    saved: Vec<PlayerSession>,
    waiting: FxHashMap<PlayerSession, Entity>,
    orders: Vec<OrderedPlayer>,
    handoffs: Vec<CommandHandoff>,
}

#[derive(Default)]
struct ListBuffers {
    packets: Vec<OutboundPlayerPacket>,
    own: Vec<OutboundPlayerPacket>,
}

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
    let mut buffers = mem::take(&mut *world.get_resource_or_init::<Buffers>());
    let Buffers {
        lists,
        left,
        saved,
        waiting,
        orders,
        handoffs,
    } = &mut buffers;
    for DimDelivered {
        dim,
        client:
            ClientOutput {
                packets,
                left: departed,
                released,
                game_modes,
                listings,
                tiles,
                orders: ordered,
                handoffs: handed_off,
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
        deliver_client_packets(world, packets, &game_modes, &listings, lists);
        left.extend(departed);
        saved.extend(released);
        player_list::change_game_modes(world, &game_modes, &mut lists.packets);
        muxer_link::publish(world, dim, tiles);
        for departure in departures {
            departure_routing::route_departure(world, dim, departure);
        }
    }
    report_leaves(world, left, waiting);
    if !saved.is_empty() {
        forget_departures(world, |departing| saved.contains(&departing.session));
        saved.clear();
    }
    player_list::remove_departed(world, &mut lists.packets);
    for order in orders.drain(..) {
        route_order(world, order);
    }
    for handoff in handoffs.drain(..) {
        route_handoff(world, handoff);
    }
    world.insert_resource(buffers);
    muxer_link::send(world);
    muxer_link::deliver_answers(world, Answers::Ready);
}

fn deliver_client_packets(
    world: &mut World,
    packets: Vec<OutboundPlayerPacket>,
    game_modes: &[OutboundGameMode],
    listings: &[OutboundListing],
    lists: &mut ListBuffers,
) {
    player_list::change_listings(world, listings, &mut lists.packets);
    let joined = player_list::joined(&packets);
    let mut packets = packets.into_iter().enumerate().peekable();
    for joiner in &joined {
        world.write_message_batch(iter::from_fn(|| {
            packets
                .next_if(|&(at, _)| at <= joiner.at)
                .map(|(_, packet)| packet)
        }));
        player_list::join(
            world,
            slice::from_ref(joiner),
            game_modes,
            listings,
            &mut lists.own,
            &mut lists.packets,
        );
        if !lists.own.is_empty() {
            world.write_message_batch(lists.own.drain(..));
        }
    }
    if packets.peek().is_some() {
        world.write_message_batch(packets.map(|(_, packet)| packet));
    }
    if !lists.packets.is_empty() {
        world.write_message_batch(lists.packets.drain(..));
    }
}

fn route_handoff(world: &mut World, handoff: CommandHandoff) {
    let to = handoff.to;
    let sent = world
        .get_resource_mut::<DimInputs>()
        .is_some_and(|mut inputs| inputs.send_control(to, ToDim::Command(Box::new(handoff))));
    if !sent {
        tracing::error!(dim = ?to, "a command run goes on in a dimension that takes no input");
    }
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

fn report_leaves(
    world: &mut World,
    left: &mut Vec<PlayerSession>,
    waiting: &mut FxHashMap<PlayerSession, Entity>,
) {
    if left.is_empty() {
        return;
    }
    waiting.extend(
        world
            .query::<(Entity, &Departing)>()
            .iter(world)
            .map(|(entity, departing)| (departing.session, entity)),
    );
    for session in left.drain(..) {
        if let Some(entity) = waiting.remove(&session) {
            world.entity_mut(entity).remove::<LeaveUnreported>();
        }
    }
    waiting.clear();
}

pub fn forget_departures(world: &mut World, matches: impl Fn(&Departing) -> bool) {
    let released: Vec<Entity> = world
        .query::<(Entity, &Departing)>()
        .iter(world)
        .filter(|(_, departing)| matches(departing))
        .map(|(entity, _)| entity)
        .collect();
    if released.is_empty() {
        return;
    }
    for entity in released {
        world.despawn(entity);
    }
    world.get_resource_or_init::<TickWake>().wake_pre_game();
}
