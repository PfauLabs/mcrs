use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::relationship::RelationshipTarget;
use glam::DVec3;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, LocalMotion, LocalPlayerAvatar};
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_client_session_fixtures::{login, spawn_info};
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_engine_entity::{Passengers, Riding};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, Living};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_motion_state::{Transform, Velocity};
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRemoveEntities, ClientboundRespawn, ClientboundSetPassengers,
    ClientboundTeleportEntity,
};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;

use crate::{Client, add_entity};

const OWN: i32 = 7;

pub(crate) fn set_passengers(vehicle: i32, passengers: &[i32]) -> ClientboundSetPassengers {
    ClientboundSetPassengers {
        vehicle: VarInt(vehicle),
        passengers: passengers.iter().copied().map(VarInt).collect(),
    }
}

fn world(kinds: &[(i32, EntityType)]) -> Client {
    let mut client = Client::new();
    for &(id, kind) in kinds {
        client.receive(add_entity(id, kind, DVec3::new(0.5, 64.0, 0.5), 0.0, 0.0));
    }
    client
}

fn pigs(count: i32) -> Client {
    world(
        &(1..=count)
            .map(|id| (id, EntityType::Pig))
            .collect::<Vec<_>>(),
    )
}

fn network_id(client: &Client, entity: Entity) -> i32 {
    client
        .app
        .world()
        .get::<ClientEntity>(entity)
        .map_or(OWN, |client| client.network_id)
}

fn carried(client: &Client, ids: &[i32]) -> Vec<(i32, Vec<i32>)> {
    ids.iter()
        .map(|&id| {
            let entity = client.entity(id).expect("the entity was added");
            let list =
                client
                    .app
                    .world()
                    .get::<Passengers>(entity)
                    .map_or_else(Vec::new, |passengers| {
                        passengers
                            .iter()
                            .map(|passenger| network_id(client, passenger))
                            .collect()
                    });
            (id, list)
        })
        .collect()
}

#[test]
fn a_passenger_list_replaces_the_whole_list_of_its_vehicle() {
    struct Case {
        name: &'static str,
        kinds: &'static [(i32, EntityType)],
        packets: &'static [(i32, &'static [i32])],
        expected: &'static [(i32, &'static [i32])],
    }
    const PIGS: &[(i32, EntityType)] = &[
        (1, EntityType::Pig),
        (2, EntityType::Pig),
        (3, EntityType::Pig),
        (4, EntityType::Pig),
    ];
    let cases = [
        Case {
            name: "the list keeps its order",
            kinds: PIGS,
            packets: &[(1, &[3, 2, 4])],
            expected: &[(1, &[3, 2, 4]), (2, &[]), (3, &[]), (4, &[])],
        },
        Case {
            name: "a new list replaces the old one",
            kinds: PIGS,
            packets: &[(1, &[2, 3]), (1, &[4, 2])],
            expected: &[(1, &[4, 2]), (2, &[]), (3, &[]), (4, &[])],
        },
        Case {
            name: "an empty list removes every passenger",
            kinds: PIGS,
            packets: &[(1, &[2, 3]), (1, &[])],
            expected: &[(1, &[]), (2, &[]), (3, &[]), (4, &[])],
        },
        Case {
            name: "an unknown vehicle ignores the packet",
            kinds: PIGS,
            packets: &[(1, &[2]), (99, &[3])],
            expected: &[(1, &[2]), (2, &[]), (3, &[]), (4, &[])],
        },
        Case {
            name: "unknown, repeated, own and cycle closing ids are skipped",
            kinds: PIGS,
            packets: &[(2, &[1]), (1, &[99, 3, 3, 1, 2, 4])],
            expected: &[(1, &[3, 4]), (2, &[1]), (3, &[]), (4, &[])],
        },
        Case {
            name: "a passenger of another vehicle leaves it first",
            kinds: PIGS,
            packets: &[(1, &[2, 3, 4]), (4, &[3])],
            expected: &[(1, &[2, 4]), (2, &[]), (3, &[]), (4, &[3])],
        },
        Case {
            name: "the passengers of a passenger stay on it",
            kinds: PIGS,
            packets: &[(2, &[3]), (1, &[2]), (1, &[])],
            expected: &[(1, &[]), (2, &[3]), (3, &[]), (4, &[])],
        },
        Case {
            name: "a marker carries no passenger",
            kinds: &[(1, EntityType::Marker), (2, EntityType::Pig)],
            packets: &[(1, &[2])],
            expected: &[(1, &[]), (2, &[])],
        },
        Case {
            name: "an ominous item spawner carries no passenger",
            kinds: &[(1, EntityType::OminousItemSpawner), (2, EntityType::Pig)],
            packets: &[(1, &[2])],
            expected: &[(1, &[]), (2, &[])],
        },
    ];
    for case in cases {
        let mut client = world(case.kinds);
        for (vehicle, passengers) in case.packets {
            client.receive(set_passengers(*vehicle, passengers));
        }
        let ids: Vec<i32> = case.expected.iter().map(|(id, _)| *id).collect();
        let expected: Vec<(i32, Vec<i32>)> = case
            .expected
            .iter()
            .map(|(id, list)| (*id, list.to_vec()))
            .collect();
        assert_eq!(carried(&client, &ids), expected, "{}", case.name);
    }
}

#[test]
fn an_accepted_passenger_stands_and_a_skipped_entity_keeps_its_pose() {
    let mut client = pigs(3);
    for id in [2, 3] {
        let entity = client.entity(id).expect("the entity was added");
        client
            .app
            .world_mut()
            .entity_mut(entity)
            .insert(Pose::Sleeping);
    }
    client.receive(set_passengers(1, &[2, 99]));
    let poses: Vec<Pose> = [2, 3]
        .map(|id| {
            let entity = client.entity(id).expect("the entity was added");
            *client
                .app
                .world()
                .get::<Pose>(entity)
                .expect("a pig has a pose")
        })
        .into();
    assert_eq!(poses, [Pose::Standing, Pose::Sleeping]);
}

#[test]
fn a_later_entity_does_not_join_a_skipped_id() {
    let mut client = pigs(1);
    client.receive(set_passengers(1, &[2]));
    client.receive(add_entity(
        2,
        EntityType::Pig,
        DVec3::new(0.5, 64.0, 0.5),
        0.0,
        0.0,
    ));
    assert_eq!(carried(&client, &[1, 2]), [(1, vec![]), (2, vec![])]);
    client.receive(set_passengers(1, &[2]));
    assert_eq!(carried(&client, &[1, 2]), [(1, vec![2]), (2, vec![])]);
}

fn local_player_client(vehicle: i32) -> (Client, Entity) {
    let mut client = world(&[(vehicle, EntityType::Pig), (3, EntityType::Pig)]);
    let player = client
        .app
        .world_mut()
        .spawn((
            LocalPlayer,
            Transform::IDENTITY,
            Velocity(DVec3::ZERO),
            LocalMotion(PlayerState::default()),
        ))
        .id();
    client.join(JoinedGame {
        player_id: OWN,
        dimensions: Vec::new(),
    });
    client.receive(set_passengers(vehicle, &[OWN, 3]));
    (client, player)
}

fn teleport(id: i32, position: DVec3) -> ClientboundTeleportEntity {
    ClientboundTeleportEntity {
        entity_id: VarInt(id),
        position,
        velocity: DVec3::new(0.0, 0.5, 0.0),
        look: Look {
            yaw: 90.0,
            pitch: 20.0,
        },
        relatives: RelativeFlags::default(),
        on_ground: false,
    }
}

fn landing(client: &Client, player: Entity) -> (DVec3, DVec3, f32, f32) {
    let world = client.app.world();
    let transform = world.get::<Transform>(player).expect("the player moves");
    let velocity = world.get::<Velocity>(player).expect("the player has speed");
    (
        transform.translation,
        velocity.0,
        transform.rotation.yaw(),
        transform.rotation.pitch(),
    )
}

#[test]
fn a_removed_vehicle_of_the_local_player_moves_it_by_teleport() {
    let target = DVec3::new(10.0, 70.0, -4.0);
    let moved = (target, DVec3::new(0.0, 0.5, 0.0), 90.0, 20.0);
    let unmoved = (DVec3::ZERO, DVec3::ZERO, 0.0, 0.0);

    let (mut client, player) = local_player_client(1);
    client.receive(ClientboundRemoveEntities {
        entity_ids: vec![VarInt(1)],
    });
    client.app.world_mut().flush();
    assert!(client.app.world().get::<Riding>(player).is_none());
    assert_eq!(carried(&client, &[3]), [(3, vec![])]);
    client.receive(teleport(1, target));
    assert_eq!(landing(&client, player), moved, "a teleport of the vehicle");

    let (mut client, player) = local_player_client(1);
    client.receive(ClientboundRemoveEntities {
        entity_ids: vec![VarInt(3)],
    });
    client.receive(teleport(3, target));
    assert_eq!(landing(&client, player), unmoved, "another removed entity");

    let (mut client, player) = local_player_client(1);
    client.receive(ClientboundRemoveEntities {
        entity_ids: vec![VarInt(1)],
    });
    client.receive(add_entity(1, EntityType::Pig, DVec3::ZERO, 0.0, 0.0));
    client.receive(teleport(1, target));
    assert_eq!(landing(&client, player), unmoved, "the id is added again");

    let (mut client, player) = local_player_client(1);
    client.receive(ClientboundRemoveEntities {
        entity_ids: vec![VarInt(1)],
    });
    client.receive(add_entity(2, EntityType::Pig, DVec3::ZERO, 0.0, 0.0));
    client.receive(set_passengers(2, &[OWN]));
    client.receive(teleport(1, target));
    assert_eq!(landing(&client, player), unmoved, "a new mount");
}

#[test]
fn a_passenger_ticks_after_its_vehicle_and_takes_its_seat() {
    struct Case {
        name: &'static str,
        vehicle: EntityType,
        yaw: f32,
        expected: DVec3,
    }
    let cases = [
        Case {
            name: "a pig",
            vehicle: EntityType::Pig,
            yaw: 0.0,
            expected: DVec3::new(20.5, 64.0 + f64::from(0.868_75_f32), 30.5),
        },
        Case {
            name: "a cow",
            vehicle: EntityType::Cow,
            yaw: 0.0,
            expected: DVec3::new(20.5, 64.0 + f64::from(1.368_75_f32), 30.5),
        },
        Case {
            name: "a chicken turned a quarter",
            vehicle: EntityType::Chicken,
            yaw: 90.0,
            expected: DVec3::new(20.6, 64.7, 30.5),
        },
    ];
    for case in cases {
        let mut client = Client::new();
        client.receive(add_entity(
            1,
            case.vehicle,
            DVec3::new(20.5, 64.0, 30.5),
            case.yaw,
            0.0,
        ));
        client.receive(add_entity(2, EntityType::Pig, DVec3::ZERO, 0.0, 0.0));
        client.receive(set_passengers(1, &[2]));
        client.tick();
        let position = client.inputs(2, |inputs| inputs.transform.translation);
        assert!(
            (position - case.expected).abs().max_element() < 1e-9,
            "{}: {position}",
            case.name
        );
    }
}

#[test]
fn a_respawn_keeps_the_entities_of_its_dimension_and_ends_the_rides_with_the_player() {
    for (dimension, kept) in [(OVERWORLD, true), (THE_NETHER, false)] {
        let mut client = Client::new();
        client
            .app
            .add_plugins(ClientPlayerPlugin)
            .insert_resource(CurrentRegistries::new(test_registries().clone()));
        let login = login(GameMode::Survival).unwrap();
        let own = login.player_id;
        client.receive(login);
        let player = client
            .app
            .world_mut()
            .query_filtered::<Entity, With<LocalPlayer>>()
            .single(client.app.world())
            .unwrap();
        for id in [1, 3, 4] {
            client.receive(add_entity(id, EntityType::Pig, DVec3::ZERO, 0.0, 0.0));
        }
        client.receive(set_passengers(1, &[own, 3]));
        client.receive(set_passengers(own, &[4]));
        let before = [1, 3, 4].map(|id| client.entity(id).unwrap());
        let [vehicle, beside, on_player] = before;
        let rides = |client: &Client| {
            [player, beside, on_player]
                .map(|entity| client.app.world().get::<Riding>(entity).copied())
        };
        assert_eq!(
            rides(&client),
            [
                Some(Riding(vehicle)),
                Some(Riding(vehicle)),
                Some(Riding(player))
            ]
        );

        client.receive(ClientboundRespawn {
            player_spawn_info: PlayerSpawnInfo {
                dimension: dimension.into(),
                ..spawn_info(GameMode::Survival).unwrap()
            },
            data_to_keep: KeptPlayerData::new(),
        });

        assert_eq!(
            (
                [1, 3, 4].map(|id| client.entity(id)),
                before.map(|entity| client.app.world().get_entity(entity).is_ok()),
                rides(&client),
            ),
            (
                before.map(|entity| kept.then_some(entity)),
                [kept; 3],
                [None, kept.then_some(Riding(vehicle)), None],
            ),
            "a respawn in {dimension}"
        );
    }
}

#[test]
fn a_vehicle_carries_the_local_player_until_its_death_ends() {
    for (death_time, carried) in [(19, true), (20, false)] {
        let (mut client, player) = local_player_client(1);
        client.app.world_mut().spawn((
            LocalPlayerAvatar,
            Living {
                death_time,
                ..Living::default()
            },
        ));
        client.tick();
        let place = landing(&client, player).0;
        assert_eq!(place != DVec3::ZERO, carried, "death time {death_time}");
    }
}
