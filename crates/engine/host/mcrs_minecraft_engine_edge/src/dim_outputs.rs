use core::{iter, mem};

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors, SessionPlacement};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::column_views::DimColumns;
use crate::departure_routing;
use crate::muxer_link::{self, Answers};
use crate::tab_list_plugin;
use mcrs_minecraft_engine_bridge::{Departing, DimInputs, LeaveUnreported};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget};
use mcrs_minecraft_engine_channel::{ClientOutput, CommandHandoff, DimDelivered, ToDim};
use mcrs_minecraft_engine_connection::TickWake;
use mcrs_minecraft_engine_packet_events::UnobservedPackets;
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_tab_list::OutboundTabPlayer;

#[derive(Resource, Default)]
struct Buffers {
    delivered: Vec<DimDelivered>,
    left: Vec<PlayerSession>,
    saved: FxHashSet<PlayerSession>,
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
    let mut buffers = mem::take(&mut *world.get_resource_or_init::<Buffers>());
    let Buffers {
        delivered,
        left,
        saved,
        waiting,
        orders,
        handoffs,
    } = &mut buffers;
    if let Some(mut messages) = world.get_resource_mut::<Messages<DimDelivered>>() {
        delivered.extend(messages.drain());
    }
    let departs = delivered
        .iter()
        .any(|delivered| !delivered.departures.is_empty());
    let mut lists = ListBuffers::default();
    muxer_link::deliver_answers(
        world,
        if departs {
            Answers::All
        } else {
            Answers::Ready
        },
    );
    for DimDelivered {
        dim,
        client:
            ClientOutput {
                packets,
                left: departed,
                released,
                tab,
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
        unobserved,
    } in delivered.drain(..)
    {
        if let Some(mut inputs) = world.get_resource_mut::<DimInputs>() {
            inputs.set_unobserved(dim, unobserved);
        }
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
        tab_list_plugin::change_nodes(world, dim, tab.nodes);
        deliver_client_packets(world, dim, packets, &tab.players, &mut lists);
        left.extend(departed);
        saved.extend(released);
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
    tab_list_plugin::finish(world, &mut lists.packets);
    for order in orders.drain(..) {
        route_order(world, order);
    }
    for handoff in handoffs.drain(..) {
        route_handoff(world, handoff);
    }
    world.insert_resource(buffers);
    muxer_link::send(world);
    muxer_link::deliver_answers(world, Answers::Ready);
    UnobservedPackets::refresh(world);
}

fn deliver_client_packets(
    world: &mut World,
    dim: Entity,
    packets: Vec<OutboundPlayerPacket>,
    reports: &[OutboundTabPlayer],
    lists: &mut ListBuffers,
) {
    tab_list_plugin::change_players(world, dim, reports, &mut lists.packets);
    let joined = tab_list_plugin::joined(&packets);
    tab_list_plugin::join(
        world,
        dim,
        &joined,
        reports,
        &mut lists.own,
        &mut lists.packets,
    );
    let mut own = lists.own.drain(..).peekable();
    let mut packets = packets.into_iter().enumerate().peekable();
    for joiner in &joined {
        world.write_message_batch(iter::from_fn(|| {
            packets
                .next_if(|&(at, _)| at <= joiner.at)
                .map(|(_, packet)| packet)
        }));
        let joiner = PacketTarget::SinglePlayer(joiner.session);
        world.write_message_batch(iter::from_fn(|| {
            own.next_if(|packet| packet.target == joiner)
        }));
    }
    drop(own);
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::MessageRegistry;
    use mcrs_minecraft_engine_channel::DimClosed;
    use mcrs_minecraft_engine_connection::Woken;
    use mcrs_minecraft_engine_packet_events::PacketIds;
    use mcrs_minecraft_engine_shared::GameProfile;
    use mcrs_minecraft_profile::ProfileProperties;
    use mcrs_minecraft_protocol::uuid::Uuid;

    fn depart(world: &mut World, dim: Entity, session: u32) {
        world.spawn(Departing {
            dim,
            session: PlayerSession(session),
            profile: GameProfile {
                id: Uuid::nil(),
                username: String::new(),
                properties: ProfileProperties::default(),
            },
        });
    }

    fn departing(world: &mut World) -> Vec<u32> {
        let mut sessions: Vec<u32> = world
            .query::<&Departing>()
            .iter(world)
            .map(|departing| departing.session.0)
            .collect();
        sessions.sort_unstable();
        sessions
    }

    fn release(world: &mut World, dim: Entity, sessions: &[u32]) {
        world.write_message(DimDelivered {
            dim,
            client: ClientOutput {
                released: sessions.iter().copied().map(PlayerSession).collect(),
                ..ClientOutput::default()
            },
            departures: Vec::new(),
            unobserved: PacketIds::default(),
        });
        receive_dim_outputs(world);
    }

    #[test]
    fn a_mass_release_forgets_exactly_the_saved_departures() {
        let mut world = World::new();
        MessageRegistry::register_message::<DimDelivered>(&mut world);
        let dim = world.spawn_empty().id();
        for session in 0..8 {
            depart(&mut world, dim, session);
        }

        release(&mut world, dim, &[6, 0, 3, 5, 3, 99]);

        assert_eq!(departing(&mut world), [1, 2, 4, 7]);

        depart(&mut world, dim, 8);
        release(&mut world, dim, &[2]);

        assert_eq!(departing(&mut world), [1, 4, 7, 8]);
    }

    #[test]
    fn a_closed_dimension_ends_its_own_departures_and_wakes_the_waiting_logins() {
        let mut world = World::new();
        MessageRegistry::register_message::<DimClosed>(&mut world);
        let [closed, open] = [(); 2].map(|()| world.spawn_empty().id());
        depart(&mut world, closed, 1);
        depart(&mut world, open, 2);

        world.write_message(DimClosed { dim: closed });
        crate::dim_lifecycle::receive_dim_lifecycle(&mut world);

        assert_eq!(departing(&mut world), [2]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        assert_eq!(
            world.resource::<TickWake>().wait(deadline),
            Some(Woken::PreGame)
        );
    }
}
