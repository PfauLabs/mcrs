use std::sync::mpsc;

use bevy_app::{App, FixedPreUpdate, Plugin, Update};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bytes::Bytes;
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint};
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_bridge::DimInputs;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget};
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_engine_server::take_dim_outputs;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{
    DimInboxDrain, InboundPackets, InboundPlayerPacket, InboundPlayerSpawn,
};
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_player_file_fixtures::test_profile;
use mcrs_minecraft_protocol::{ConnectionState, Packet};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerLoaded;

use crate::host_app;
use crate::mock_connection::{marker, marker_seq};

#[derive(Resource, Default)]
struct OutboundLog(Vec<u32>);

#[derive(Resource, Clone)]
struct RecordsInbound(mpsc::Sender<i32>);

impl Plugin for RecordsInbound {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_systems(
            FixedPreUpdate,
            record_sub_inbound.in_set(DimInboxDrain::After),
        );
    }
}

fn drive_to_playing_and_spawn_subapps(app: &mut App) {
    crate::host_app::drive_to_playing(app);
    crate::host_app::spawn_enqueued(app);
}

fn enqueue_overworld(app: &mut App) {
    host_app::enqueue_spawn(app, "minecraft:overworld", "minecraft:overworld");
}

fn first_label_entity(app: &mut App) -> Entity {
    let mut q = app.world_mut().query::<(Entity, &DimSubAppHandle)>();
    let handles: Vec<Entity> = q.iter(app.world()).map(|(e, _)| e).collect();
    assert_eq!(
        handles.len(),
        1,
        "expected exactly one DimSubAppHandle entity"
    );
    handles[0]
}

fn record_host_outbound(
    mut msgs: ResMut<Messages<OutboundPlayerPacket>>,
    mut log: ResMut<OutboundLog>,
) {
    for msg in msgs.drain() {
        log.0.extend(marker_seq(&msg.data));
    }
}

fn record_sub_inbound(packets: Res<InboundPackets>, log: Res<RecordsInbound>) {
    for packet in &packets.0 {
        let _ = log.0.send(packet.id);
    }
}

fn outbound_latency_is_one_host_tick() {
    let mut app = host_app::make_host_app();

    app.init_resource::<OutboundLog>();
    app.add_systems(Update, record_host_outbound);

    DimensionJobs::add_to(&mut app, OVERWORLD.into());
    enqueue_overworld(&mut app);
    drive_to_playing_and_spawn_subapps(&mut app);

    let overworld = OVERWORLD.into();
    app.world()
        .resource::<DimensionJobs>()
        .send(&overworld, JobPoint::TickStart, |world| {
            world.write_message(OutboundPlayerPacket {
                target: PacketTarget::SinglePlayer(PlayerSession(0)),
                data: marker(0xDEAD),
            });
        });

    app.update();
    take_dim_outputs(app.world_mut());
    let log = app.world().resource::<OutboundLog>().0.clone();
    assert!(
        log.is_empty(),
        "outbound should NOT yet be visible to host after tick 1; log = {log:?}"
    );

    app.update();
    take_dim_outputs(app.world_mut());
    let log = app.world().resource::<OutboundLog>().0.clone();
    assert_eq!(
        log,
        vec![0xDEAD],
        "outbound visible to host after tick 2 (1 host-tick latency)"
    );
}

fn messages_sent_before_a_dimension_boots_arrive_in_order_on_its_first_tick() {
    let mut app = host_app::make_host_app();
    let (inbound, log) = mpsc::channel();
    app.add_dimension_plugin(RecordsInbound(inbound));

    crate::host_app::drive_to_playing(&mut app);

    host_app::materialise_sub_apps(&mut app, &[("minecraft:the_end", "minecraft:the_end")]);

    let label_entity = first_label_entity(&mut app);

    let session = PlayerSession(1);
    let trigger = PacketDispatcher::serverbound()
        .with_play(mcrs_minecraft_engine_edge::GAME_SERVERBOUND)
        .dispatch(ConnectionState::Game, ServerboundPlayerLoaded::ID, &[])
        .unwrap()
        .expect("the packet has a structure");

    let mut inputs = app.world_mut().resource_mut::<DimInputs>();
    let spawned = inputs.send_control(
        label_entity,
        ToDim::Spawn(InboundPlayerSpawn {
            session,
            profile: test_profile(),
            snapshot: crate::support::joining_snapshot(
                bevy_math::DVec3::ZERO,
                bevy_math::Vec2::ZERO,
                Some(crate::support::client_info_with_view_distance(12)),
            ),
            dimensions: Vec::new().into(),
        }),
    );

    assert!(spawned, "the spawn is taken before the dim's first tick");
    for id in 200i32..203 {
        inputs.send_serverbound(
            label_entity,
            InboundPlayerPacket {
                session,
                id,
                data: Bytes::new(),
                trigger,
                arrival: Instant::now(),
            },
        );
    }

    app.update();

    assert_eq!(
        log.try_iter().collect::<Vec<i32>>(),
        vec![200, 201, 202],
        "buffered serverbound messages must be delivered FIFO on the first dim tick"
    );
}

#[test]
fn the_bus_buffers_until_a_dimension_boots_and_costs_one_host_tick_out_and_none_in() {
    messages_sent_before_a_dimension_boots_arrive_in_order_on_its_first_tick();
    outbound_latency_is_one_host_tick();
}
