use crate::muxer_link::{self, Answers};
use crate::packet_delivery;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bridge::{DimInputs, OutboundFlush};
use mcrs_minecraft_engine_bus::{GameTime, PacketPayload, set_time_payload};
use mcrs_minecraft_engine_channel::{Destination, RoutedDeparture, ToDim};
use mcrs_minecraft_engine_player_flow::{Departure, PlayerTransfer};
use mcrs_minecraft_engine_player_flow::{LevelState, enter_level_packets};
use mcrs_minecraft_engine_player_state::abilities;
use mcrs_minecraft_engine_player_state::{KeptPlayerData, respawn_packet};
use mcrs_minecraft_engine_session::{Place, PlayerSession, SessionAnchors, SessionPlacement};
use mcrs_minecraft_engine_shared::{CommandTreePackets, DefaultOpLevel, OpList};
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};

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
        mut departure,
        destination,
    } = routed;
    let anchor = placed_anchor(host, departure.session, source);
    let (Some(anchor), Some(destination)) = (anchor, destination) else {
        tracing::error!(
            to = %departure.to,
            session = ?departure.session,
            "a player did not change dimension and returns where it was"
        );
        send(host, source, PlayerTransfer::Return(departure));
        return;
    };
    let label = destination.label;
    announce(host, anchor, destination, &mut departure);
    send(host, label, PlayerTransfer::Arrive(departure));
}

fn send(host: &mut World, dim: Entity, transfer: PlayerTransfer) {
    let sent = host
        .get_resource_mut::<DimInputs>()
        .is_some_and(|mut inputs| inputs.send_control(dim, ToDim::Transfer(Box::new(transfer))));
    if !sent {
        tracing::error!(?dim, "a dimension that a player changes to takes no input");
    }
}

fn announce(host: &mut World, anchor: Entity, destination: Destination, departure: &mut Departure) {
    muxer_link::leave(host, departure.session);
    muxer_link::flush(host);
    muxer_link::deliver_answers(host, Answers::All);
    if let Err(error) = host.try_run_schedule(OutboundFlush) {
        tracing::warn!("the packets of a player leaving were not flushed: {error}");
    }
    if let Some(mut placement) = host.get_mut::<SessionPlacement>(anchor) {
        placement.set(Place::InDim(destination.label));
    }
    let session = departure.session;
    let pace = host.get_resource::<TickPace>().cloned();
    let commands = host.get_resource::<CommandTreePackets>().cloned();
    let time = set_time_payload(
        host.get_resource::<GameTime>().copied().unwrap_or_default(),
        host.get_resource::<WorldClocks>()
            .unwrap_or(&WorldClocks::default()),
        host.get_resource::<AdvanceTime>()
            .copied()
            .unwrap_or_default()
            .0,
    );
    let carried = &mut departure.carried;
    let op_level = match (
        host.get_resource::<OpList>(),
        host.get_resource::<DefaultOpLevel>(),
    ) {
        (Some(ops), Some(&default)) => carried.grant(ops, default),
        _ => carried.op_level(),
    };
    let teleport_id = carried.send_teleport(departure.arrival.transform);
    packet_delivery::deliver(
        host,
        mcrs_minecraft_engine_bus::to(
            session,
            respawn_packet(
                destination.dimension_type,
                destination.key,
                carried.game_mode(),
                KeptPlayerData::AttributesAndEntityData,
            ),
        ),
    );
    enter_level_packets(
        session,
        op_level,
        departure.arrival.position_packet(teleport_id),
        abilities(carried.game_mode(), carried.flying()),
        time,
        LevelState {
            commands: commands.as_ref(),
            pace: pace.as_ref(),
        },
        |packet| packet_delivery::deliver(host, packet),
    );
    if let Some(look_at) = departure.arrival.look_at.clone() {
        packet_delivery::deliver(
            host,
            mcrs_minecraft_engine_bus::to(session, PacketPayload::PlayerLookAt(look_at)),
        );
    }
}
