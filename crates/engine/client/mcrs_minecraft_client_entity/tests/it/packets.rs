use glam::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundEntityEvent, ClientboundEntityPositionSync,
    ClientboundHurtAnimation, ClientboundMoveEntityPos, ClientboundRemoveEntities,
    ClientboundRotateHead, ClientboundSetPassengers, ClientboundSwingAnimation,
    ClientboundTeleportEntity, ClientboundTickingState, ClientboundTickingStep, PositionPath,
    VecDelta,
};
use mcrs_minecraft_protocol_field::{ByteAngle, Hand, SwingAnimationKind};

use bevy_ecs::message::Messages;
use mcrs_minecraft_client_entity::{EntityDamaged, NetworkEntities};
use mcrs_minecraft_client_player::LocalPlayerAvatar;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_entity_visual::{ClientEntity, Living, TickRun};
use mcrs_minecraft_entity_visual_frame::FrameValues;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_server_ticking::ServerTicking;

use crate::{Client, add_entity};

const PIG: i32 = 5;

fn pig_at(z: f64) -> Client {
    let mut client = Client::new();
    client.receive(add_entity(
        PIG,
        EntityType::Pig,
        DVec3::new(0.5, 64.0, z),
        0.0,
        0.0,
    ));
    client
}

fn z(client: &mut Client) -> f64 {
    client.inputs(PIG, |inputs| inputs.transform.translation.z)
}

#[test]
fn a_relative_move_reaches_its_target_over_the_interpolation_length_of_the_type() {
    for kind in [EntityType::Pig, EntityType::Player] {
        let mut client = Client::new();
        client.receive(add_entity(PIG, kind, DVec3::new(0.5, 64.0, 0.0), 0.0, 0.0));
        client.receive(ClientboundMoveEntityPos {
            entity_id: VarInt(PIG),
            delta: VecDelta::Linear([0, 0, 3 * 4096 / 4]),
            on_ground: true,
        });
        let mut seen = Vec::new();
        for _ in 0..4 {
            client.tick();
            seen.push(z(&mut client));
        }
        for (seen, expected) in seen.iter().zip([0.25, 0.5, 0.75, 0.75]) {
            assert!(
                (seen - expected).abs() < 1e-6,
                "{kind:?}: {seen} != {expected}"
            );
        }
        let (base, on_ground) = client.inputs(PIG, |inputs| {
            (inputs.motion.delta_base.z, inputs.on_ground.0)
        });
        assert_eq!(
            base, 0.75,
            "{kind:?}: the delta base moves to the end of the path at once"
        );
        assert!(on_ground);
    }
}

#[test]
fn a_far_position_sync_snaps_and_a_remove_despawns() {
    let mut client = pig_at(0.0);
    client.receive(ClientboundEntityPositionSync {
        entity_id: VarInt(PIG),
        position: PositionPath::Linear(DVec3::new(0.5, 64.0, 100.0)),
        look: Look::default(),
        head_yaw: 0.0,
        on_ground: false,
    });
    assert_eq!(z(&mut client), 100.0);

    client.receive(ClientboundRemoveEntities {
        entity_ids: vec![VarInt(PIG)],
    });
    client.app.world_mut().flush();
    assert_eq!(client.entity(PIG), None);
}

#[test]
fn the_end_of_a_session_leaves_no_entity_and_the_normal_tick_rate() {
    let mut client = pig_at(0.0);
    client.receive(ClientboundTickingState {
        tick_rate: 40.0,
        frozen: true,
    });
    client.end_session();
    let world = client.app.world_mut();
    let left = world.query::<&ClientEntity>().iter(world).count();
    assert_eq!(left, 0);
    assert!(world.resource::<NetworkEntities>().is_empty());
    assert_eq!(client.ticking(), ServerTicking::default());
}

#[test]
fn a_snap_during_a_move_carries_the_rest_of_the_path() {
    let mut client = pig_at(0.0);
    client.receive(ClientboundMoveEntityPos {
        entity_id: VarInt(PIG),
        delta: VecDelta::Linear([0, 0, 3 * 4096]),
        on_ground: true,
    });
    client.tick();
    client.receive(ClientboundTeleportEntity {
        entity_id: VarInt(PIG),
        position: DVec3::new(0.5, 64.0, 101.0),
        velocity: DVec3::ZERO,
        look: Look::default(),
        relatives: RelativeFlags::default(),
        on_ground: true,
    });
    assert_eq!(z(&mut client), 101.0);
    client.tick();
    client.tick();
    let end = z(&mut client);
    assert!(
        (end - 103.0).abs() < 1e-6,
        "the end of the path moved by 100 blocks: {end}"
    );
}

#[test]
fn a_frozen_world_ticks_only_its_steps() {
    let mut client = pig_at(0.0);
    client.receive(ClientboundTickingState {
        tick_rate: 20.0,
        frozen: true,
    });
    client.tick();
    assert_eq!(client.inputs(PIG, |inputs| inputs.age.get()), 0);
    assert_eq!(client.tick_run(PIG).partial_tick(0.3), 1.0);
    client.receive(ClientboundTickingStep { steps: VarInt(2) });
    client.tick();
    client.tick();
    client.tick();
    assert_eq!(client.inputs(PIG, |inputs| inputs.age.get()), 2);
}

#[test]
fn a_frozen_world_ticks_the_players_the_vehicles_they_ride_and_each_passenger_of_them() {
    const PLAYER: i32 = 6;
    const HORSE: i32 = 7;
    const BOAT: i32 = 8;
    const BESIDE: i32 = 9;
    let mut client = pig_at(0.0);
    for (id, kind) in [
        (PLAYER, EntityType::Player),
        (HORSE, EntityType::Horse),
        (BOAT, EntityType::Pig),
        (BESIDE, EntityType::Pig),
    ] {
        client.receive(add_entity(id, kind, DVec3::new(0.5, 64.0, 4.0), 0.0, 0.0));
    }
    client.receive(ClientboundSetPassengers {
        vehicle: VarInt(BOAT),
        passengers: vec![VarInt(BESIDE), VarInt(HORSE)],
    });
    client.receive(ClientboundSetPassengers {
        vehicle: VarInt(HORSE),
        passengers: vec![VarInt(PLAYER)],
    });
    client.receive(ClientboundTickingState {
        tick_rate: 20.0,
        frozen: true,
    });
    client.tick();
    client.tick();
    let state = |client: &mut Client, id: i32| {
        (
            client.inputs(id, |inputs| inputs.age.get()),
            client.tick_run(id),
        )
    };
    assert_eq!(
        [PIG, PLAYER, HORSE, BOAT, BESIDE].map(|id| state(&mut client, id)),
        [
            (0, TickRun::Stopped),
            (2, TickRun::Ticks),
            (2, TickRun::Ticks),
            (2, TickRun::Ticks),
            (2, TickRun::Ticks),
        ]
    );
}

#[test]
fn a_hurt_and_a_death_drive_the_timers_and_the_walk() {
    let mut client = pig_at(0.0);
    client.receive(ClientboundDamageEvent {
        entity_id: VarInt(PIG),
        damage_type: VarInt(0),
        cause_entity_id: VarInt(0),
        direct_entity_id: VarInt(0),
        source_position: None,
    });
    let frame = client.inputs(PIG, |inputs| inputs.frame(0.0));
    assert_eq!(frame.hurt_time, 10);
    assert_eq!(
        frame.walk.speed, 0.0,
        "the old speed of the frame is not changed"
    );
    client.tick();
    let frame = client.inputs(PIG, |inputs| inputs.frame(1.0));
    assert_eq!(frame.hurt_time, 9);
    assert!(
        (frame.walk.speed - 0.9).abs() < 1e-6,
        "1.5 closes 0.4 of its gap to 0: {}",
        frame.walk.speed
    );

    client.receive(ClientboundEntityEvent {
        entity_id: PIG,
        entity_status: 3,
    });
    client.tick();
    client.tick();
    let frame = client.inputs(PIG, |inputs| inputs.frame(0.5));
    assert!(!frame.alive);
    assert_eq!(frame.death_ticks, 2.5);
    assert_eq!(frame.walk.speed, 0.0);
}

#[test]
fn a_warden_reads_its_pose_its_events_and_its_swing() {
    const WARDEN: i32 = 6;
    const PLAIN_WARDEN: i32 = 7;
    let swing = |hand, animation, duration| ClientboundSwingAnimation {
        entity_id: VarInt(WARDEN),
        hand,
        animation,
        duration: VarInt(duration),
    };
    let main = swing(Hand::Main, SwingAnimationKind::Whack, 6);
    let off = swing(Hand::Off, SwingAnimationKind::Whack, 6);
    let none = swing(Hand::Main, SwingAnimationKind::None, 6);
    let empty = swing(Hand::Main, SwingAnimationKind::Stab, 0);
    let (vibration, boom) = (
        ClientboundEntityEvent::WARDEN_VIBRATION,
        ClientboundEntityEvent::WARDEN_SONIC_BOOM,
    );
    type Expected = (f32, bool, Option<f32>);
    let cases: [(Pose, &[i8], &[ClientboundSwingAnimation], u32, Expected); 10] = [
        (Pose::Standing, &[], &[], 1, (0.0, false, None)),
        (Pose::Roaring, &[], &[], 1, (0.0, false, None)),
        (
            Pose::Sniffing,
            &[vibration],
            &[],
            1,
            (0.0, false, Some(0.025)),
        ),
        (
            Pose::Standing,
            &[vibration, boom],
            &[],
            60,
            (0.0, true, Some(2.975)),
        ),
        (Pose::Standing, &[boom], &[], 61, (0.0, false, None)),
        (Pose::Standing, &[], &[main], 1, (0.5 / 6.0, false, None)),
        (Pose::Standing, &[4], &[main], 6, (5.5 / 6.0, false, None)),
        (Pose::Standing, &[], &[main], 7, (0.0, false, None)),
        (
            Pose::Standing,
            &[],
            &[main, off, none, empty],
            3,
            (2.5 / 6.0, false, None),
        ),
        (
            Pose::Standing,
            &[],
            &[off, none, empty],
            1,
            (0.0, false, None),
        ),
    ];
    for (pose, events, swings, ticks, (attack_time, sonic_boom, seconds_since_vibration)) in cases {
        let mut client = Client::new();
        for id in [PLAIN_WARDEN, WARDEN] {
            client.receive(add_entity(id, EntityType::Warden, DVec3::ZERO, 0.0, 0.0));
            let entity = client.entity(id).unwrap();
            client.app.world_mut().entity_mut(entity).insert(pose);
        }
        for event in events {
            client.receive(ClientboundEntityEvent {
                entity_id: WARDEN,
                entity_status: *event,
            });
        }
        for swing in swings {
            client.receive(*swing);
        }
        for _ in 0..ticks {
            client.tick();
        }
        let expected = FrameValues {
            attack_time,
            sonic_boom,
            seconds_since_vibration,
            ..client.inputs(PLAIN_WARDEN, |inputs| inputs.frame(0.5))
        };
        assert_eq!(
            client.inputs(WARDEN, |inputs| inputs.frame(0.5)),
            expected,
            "{pose:?} {events:?} {swings:?} after {ticks} ticks"
        );
    }
}

#[test]
fn a_damage_and_a_hurt_with_the_own_id_reach_the_local_player_and_its_avatar() {
    const OWN_PLAYER: i32 = 7;
    let mut client = Client::new();
    client
        .app
        .insert_resource(CurrentRegistries::new(test_registries().clone()));
    let player = client.app.world_mut().spawn(LocalPlayer).id();
    let avatar = client
        .app
        .world_mut()
        .spawn((LocalPlayerAvatar, Living::default()))
        .id();
    client.join(JoinedGame {
        player_id: OWN_PLAYER,
        dimensions: Vec::new(),
    });
    client.receive(ClientboundDamageEvent {
        entity_id: VarInt(OWN_PLAYER),
        damage_type: VarInt(0),
        cause_entity_id: VarInt(0),
        direct_entity_id: VarInt(0),
        source_position: None,
    });
    let damaged: Vec<EntityDamaged> = client
        .app
        .world_mut()
        .resource_mut::<Messages<EntityDamaged>>()
        .drain()
        .collect();
    assert_eq!(
        damaged
            .iter()
            .map(|damaged| damaged.entity)
            .collect::<Vec<_>>(),
        vec![player]
    );
    let mut hurt = Living::default();
    hurt.hurt();
    let mut damaged = hurt.clone();
    damaged.walk.hurt();
    let world = client.app.world();
    assert_eq!(world.get::<Living>(avatar), Some(&damaged));

    client
        .app
        .world_mut()
        .entity_mut(avatar)
        .insert(Living::default());
    client.receive(ClientboundHurtAnimation {
        entity_id: VarInt(OWN_PLAYER),
        yaw: 0.0,
    });
    let world = client.app.world();
    assert_eq!(world.get::<Living>(avatar), Some(&hurt));
}

#[test]
fn a_head_packet_turns_the_head_and_the_body_stays_within_the_limit() {
    let mut client = pig_at(0.0);
    client.receive(ClientboundRotateHead {
        entity_id: VarInt(PIG),
        y_head_rot: ByteAngle::from_degrees(-135.0),
    });
    for _ in 0..3 {
        client.tick();
    }
    let frame = client.inputs(PIG, |inputs| inputs.frame(1.0));
    assert!((frame.head_yaw + 135.0).abs() < 1e-4, "{}", frame.head_yaw);
    assert!((frame.body_yaw + 60.0).abs() < 1e-4, "{}", frame.body_yaw);
    assert!((frame.relative_head_yaw + 75.0).abs() < 1e-4);
}

#[test]
fn each_mob_type_of_the_server_turns_its_body_after_its_head() {
    for kind in [
        EntityType::Cow,
        EntityType::Sheep,
        EntityType::Chicken,
        EntityType::ZombifiedPiglin,
    ] {
        let mut client = Client::new();
        client.receive(add_entity(PIG, kind, DVec3::new(0.5, 64.0, 0.0), 0.0, 0.0));
        client.receive(ClientboundRotateHead {
            entity_id: VarInt(PIG),
            y_head_rot: ByteAngle::from_degrees(-135.0),
        });
        for _ in 0..3 {
            client.tick();
        }
        let frame = client.inputs(PIG, |inputs| inputs.frame(1.0));
        assert!(
            (frame.body_yaw + 60.0).abs() < 1e-4,
            "{kind:?} body yaw {}",
            frame.body_yaw
        );
        assert!(frame.eye_position.y > 64.0, "{kind:?} has an eye height");
    }
}
