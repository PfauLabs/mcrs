use glam::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::PositionFlags;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundEntityEvent, ClientboundEntityPositionSync,
    ClientboundMoveEntityPos, ClientboundRemoveEntities, ClientboundRespawn, ClientboundRotateHead,
    ClientboundSetEntityData, ClientboundSetPassengers, ClientboundTakeItemEntity,
    ClientboundTeleportEntity, ClientboundTickingState, ClientboundTickingStep, PositionPath,
    VecDelta,
};
use mcrs_minecraft_protocol_field::ByteAngle;

use bevy_ecs::message::Messages;
use mcrs_minecraft_client_entity::{
    EntityDamaged, ItemEntityStack, NetworkEntities, PickupCollector, PickupFlight,
};
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_entity_visual::{ClientEntity, TickRun};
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
    client.inputs(PIG, |inputs| inputs.motion.current.position.z)
}

#[test]
fn a_relative_move_reaches_its_target_over_the_update_interval() {
    let mut client = pig_at(0.0);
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
        assert!((seen - expected).abs() < 1e-6, "{seen} != {expected}");
    }
    let (base, on_ground) = client.inputs(PIG, |inputs| {
        (inputs.motion.delta_base.z, inputs.motion.on_ground)
    });
    assert_eq!(
        base, 0.75,
        "the delta base moves to the end of the path at once"
    );
    assert!(on_ground);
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
        relatives: PositionFlags::default(),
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
fn a_frozen_world_ticks_the_players_and_the_vehicles_they_ride() {
    const PLAYER: i32 = 6;
    const HORSE: i32 = 7;
    const BOAT: i32 = 8;
    let mut client = pig_at(0.0);
    for (id, kind) in [
        (PLAYER, EntityType::Player),
        (HORSE, EntityType::Horse),
        (BOAT, EntityType::Pig),
    ] {
        client.receive(add_entity(id, kind, DVec3::new(0.5, 64.0, 4.0), 0.0, 0.0));
    }
    client.receive(ClientboundSetPassengers {
        vehicle: VarInt(BOAT),
        passengers: vec![VarInt(HORSE)],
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
        [PIG, PLAYER, HORSE, BOAT].map(|id| state(&mut client, id)),
        [
            (0, TickRun::Stopped),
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
fn a_damage_event_with_the_own_id_damages_the_local_player() {
    const OWN_PLAYER: i32 = 7;
    let mut client = Client::new();
    let player = client.app.world_mut().spawn(LocalPlayer).id();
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

fn wire_stack(
    stack: &mcrs_minecraft_item_stack::ItemStack,
) -> mcrs_minecraft_item_stack_wire::WireStack {
    use mcrs_minecraft_item_registries::registry_names::RegistryNames;
    use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
    let items = test_item_table();
    mcrs_minecraft_item_stack_wire::WireStack::write(
        Some(stack.as_template()),
        &RegistryNames::new(test_registries(), &items),
    )
    .expect("a plain stack has a wire form")
}

#[test]
fn take_item_entity_spawns_pickup_flight_that_survives_remove_and_despawns_after_three_ticks() {
    use mcrs_minecraft_item_key::item_keys::Item;
    use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};

    let item_id = 42;
    let player_id = 7;
    let mut client = Client::new();
    client.app.world_mut().spawn((
        LocalPlayer,
        mcrs_minecraft_engine_entity::Transform::default(),
    ));
    client.join(JoinedGame {
        player_id,
        dimensions: Vec::new(),
    });
    client.receive(add_entity(
        item_id,
        EntityType::Item,
        DVec3::new(1.0, 64.0, 2.0),
        0.0,
        0.0,
    ));
    let stone = ItemStack::new(Kind(Item::Stone.id().number()), Count::new(16).unwrap());
    let wire = wire_stack(&stone);
    client.receive(ClientboundSetEntityData {
        entity_id: VarInt(item_id),
        metadata: Metadata(vec![MetadataEntry {
            index: 8,
            value: MetaDataValue::Slot(wire),
        }]),
    });
    client.receive(ClientboundTakeItemEntity {
        item_id: VarInt(item_id),
        player_id: VarInt(player_id),
        amount: VarInt(5),
    });
    client.receive(ClientboundRemoveEntities {
        entity_ids: vec![VarInt(item_id)],
    });
    client.app.world_mut().flush();
    assert_eq!(client.entity(item_id), None);

    let flights: Vec<_> = client
        .app
        .world_mut()
        .query::<(&PickupFlight, &ItemEntityStack)>()
        .iter(client.app.world())
        .collect();
    assert_eq!(flights.len(), 1);
    assert_eq!(
        *flights[0].0,
        PickupFlight {
            item_network_id: item_id,
            start: DVec3::new(1.0, 64.0, 2.0),
            collector: PickupCollector::LocalPlayer,
            last_target: DVec3::ZERO,
            start_age: 0,
            ticks: 0,
        }
    );
    assert_eq!(flights[0].1.0.count(), 5);

    for _ in 0..3 {
        client.tick();
    }
    let remaining = client
        .app
        .world_mut()
        .query::<&PickupFlight>()
        .iter(client.app.world())
        .count();
    assert_eq!(remaining, 0);
}

#[test]
fn take_item_entity_rejects_non_positive_clamps_high_and_keeps_item_for_partial_pickup() {
    use mcrs_minecraft_item_key::item_keys::Item;
    use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};

    let item_id = 44;
    let player_id = 10;
    let mut client = Client::new();
    client.join(JoinedGame {
        player_id,
        dimensions: Vec::new(),
    });
    client.receive(add_entity(
        item_id,
        EntityType::Item,
        DVec3::new(2.0, 64.0, 3.0),
        0.0,
        0.0,
    ));
    let stone = ItemStack::new(Kind(Item::Stone.id().number()), Count::new(64).unwrap());
    client.receive(ClientboundSetEntityData {
        entity_id: VarInt(item_id),
        metadata: Metadata(vec![MetadataEntry {
            index: 8,
            value: MetaDataValue::Slot(wire_stack(&stone)),
        }]),
    });
    for amount in [0, -3] {
        client.receive(ClientboundTakeItemEntity {
            item_id: VarInt(item_id),
            player_id: VarInt(player_id),
            amount: VarInt(amount),
        });
    }
    client.app.world_mut().flush();
    assert_eq!(
        client
            .app
            .world_mut()
            .query::<&PickupFlight>()
            .iter(client.app.world())
            .count(),
        0
    );

    client.receive(ClientboundTakeItemEntity {
        item_id: VarInt(item_id),
        player_id: VarInt(player_id),
        amount: VarInt(150),
    });
    client.app.world_mut().flush();
    assert!(client.entity(item_id).is_some());
    let stacks: Vec<_> = client
        .app
        .world_mut()
        .query_filtered::<&ItemEntityStack, bevy_ecs::query::With<PickupFlight>>()
        .iter(client.app.world())
        .collect();
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].0.count(), i32::from(Count::MAX));
}

#[test]
fn respawn_clears_active_pickup_flights() {
    use mcrs_minecraft_item_key::item_keys::Item;
    use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
    use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
    use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
    use mcrs_minecraft_resource_id::Id;

    let item_id = 43;
    let player_id = 9;
    let mut client = Client::new();
    client.join(JoinedGame {
        player_id,
        dimensions: Vec::new(),
    });
    client.receive(add_entity(
        item_id,
        EntityType::Item,
        DVec3::new(0.0, 64.0, 0.0),
        0.0,
        0.0,
    ));
    let stone = ItemStack::new(Kind(Item::Stone.id().number()), Count::new(1).unwrap());
    let wire = wire_stack(&stone);
    client.receive(ClientboundSetEntityData {
        entity_id: VarInt(item_id),
        metadata: Metadata(vec![MetadataEntry {
            index: 8,
            value: MetaDataValue::Slot(wire),
        }]),
    });
    client.receive(ClientboundTakeItemEntity {
        item_id: VarInt(item_id),
        player_id: VarInt(player_id),
        amount: VarInt(1),
    });
    client.app.world_mut().flush();
    assert_eq!(
        client
            .app
            .world_mut()
            .query::<&PickupFlight>()
            .iter(client.app.world())
            .count(),
        1
    );

    client.receive(ClientboundRespawn {
        player_spawn_info: PlayerSpawnInfo::new(
            Id::checked(0, 1).expect("dimension type id is in range"),
            mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into(),
            mcrs_minecraft_game_mode::GameMode::Survival,
        ),
        data_to_keep: KeptPlayerData::default(),
    });
    client.app.world_mut().flush();
    assert_eq!(
        client
            .app
            .world_mut()
            .query::<&PickupFlight>()
            .iter(client.app.world())
            .count(),
        0
    );
}
