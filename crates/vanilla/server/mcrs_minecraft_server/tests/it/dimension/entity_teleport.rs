use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Command, Commands, Query, ResMut};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_END, THE_NETHER};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_cells::ClosedDoor;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{RespawnRequest, Revived};
use mcrs_minecraft_engine_player_state::{
    Arrival, EnterLevel, EntityTeleportChange, EntityTeleportRequest, EntityTeleported, Place,
    PlayerRequest, TeleportRefusal,
};
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform, Velocity};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};

use crate::host_app::{self, PlayServer};
use crate::support::{LevelStep, level_steps};

#[derive(Clone, Copy, Debug)]
enum Victim {
    Player,
    Mob,
}

#[derive(Clone, Copy, Debug)]
enum Observer {
    Watches,
    Cancels,
    Despawns,
    MovesFirst,
}

type Outcome = Result<(), TeleportRefusal>;

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    from: Place,
    transform: Transform,
    on_ground: OnGround,
}

fn detour() -> Transform {
    Transform {
        translation: DVec3::new(-6.5, 80.0, 12.5),
        rotation: Rotation::new(-45.0, 5.0),
    }
}

#[derive(Resource, Default)]
struct Teleports(Vec<Shown>);

fn watch(world: &mut World) {
    world.init_resource::<Teleports>();
    world.add_observer(
        |teleported: On<EntityTeleported>,
         moved: Query<(&Transform, &OnGround)>,
         mut teleports: ResMut<Teleports>| {
            let (&transform, &on_ground) = moved.get(teleported.entity).unwrap();
            teleports.0.push(Shown {
                from: teleported.from.clone(),
                transform,
                on_ground,
            });
        },
    );
}

fn shown_in(server: &mut PlayServer, dim: Entity) -> Vec<Shown> {
    std::mem::take(&mut server.world_in(dim).resource_mut::<Teleports>().0)
}

fn start(observer: Observer) -> (PlayServer, Entity, Entity) {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        &[],
        0,
    );
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let (anchor, _) = server.join(Uuid::from_u128(1), "Walker");
    watch(server.world_in(end));
    let world = server.world();
    watch(world);
    match observer {
        Observer::Watches => {}
        Observer::Cancels => {
            world.add_observer(|mut change: On<EntityTeleportChange>| change.cancelled = true);
        }
        Observer::Despawns => {
            world.add_observer(|change: On<EntityTeleportChange>, mut commands: Commands| {
                commands.entity(change.entity).despawn();
            });
        }
        Observer::MovesFirst => {
            world.add_observer(|change: On<EntityTeleportChange>, mut commands: Commands| {
                if change.to.transform != detour() {
                    commands.queue(EntityTeleportRequest::to(change.entity, detour()));
                }
            });
        }
    }
    (server, end, anchor)
}

#[test]
fn a_teleport_is_told_once_where_the_entity_is_after_its_move() {
    const REFUSED: Outcome = Err(TeleportRefusal::OtherDimension);
    const CANCELLED: Outcome = Err(TeleportRefusal::Cancelled);
    const GONE: Outcome = Err(TeleportRefusal::NoEntity);
    let cases = [
        (Victim::Player, OVERWORLD, Observer::Watches, Ok(())),
        (Victim::Mob, OVERWORLD, Observer::Watches, Ok(())),
        (Victim::Player, THE_END, Observer::Watches, Ok(())),
        (Victim::Mob, THE_END, Observer::Watches, REFUSED),
        (Victim::Player, OVERWORLD, Observer::Cancels, CANCELLED),
        (Victim::Mob, OVERWORLD, Observer::Cancels, CANCELLED),
        (Victim::Player, THE_END, Observer::Cancels, CANCELLED),
        (Victim::Mob, OVERWORLD, Observer::Despawns, GONE),
        (Victim::Player, OVERWORLD, Observer::MovesFirst, Ok(())),
        (Victim::Mob, OVERWORLD, Observer::MovesFirst, Ok(())),
        (Victim::Player, THE_END, Observer::MovesFirst, Ok(())),
    ];
    for (victim, dimension, observer, expected) in cases {
        let case = format!("{victim:?} to {dimension:?}, {observer:?}");
        let (mut server, end, anchor) = start(observer);
        let overworld = server.dim;
        let player = server.player(anchor);
        let world = server.world();
        let entity = match victim {
            Victim::Player => player,
            Victim::Mob => world
                .spawn((Transform::default(), Velocity::default()))
                .id(),
        };
        world.entity_mut(entity).insert(OnGround(false));
        let from = Place {
            dimension: OVERWORLD.to_buf(),
            transform: *world.get::<Transform>(entity).unwrap(),
        };
        let to = Place {
            dimension: dimension.to_buf(),
            transform: Transform {
                translation: DVec3::new(20.5, 90.0, -3.5),
                rotation: Rotation::new(90.0, 10.0),
            },
        };
        let pending = host_app::pending_teleport(world, entity);

        let outcome = EntityTeleportRequest {
            dimension: Some(to.dimension.clone()),
            ..EntityTeleportRequest::to(entity, to.transform)
        }
        .apply(world);

        assert_eq!(outcome, expected.map(|()| to.clone()), "{case}");
        if expected == GONE {
            assert!(world.get_entity(entity).is_err(), "{case}");
        } else if expected.is_err() {
            assert_eq!(world.get(entity), Some(&from.transform), "{case}");
            assert_eq!(world.get(entity), Some(&OnGround(false)), "{case}");
            assert_eq!(host_app::pending_teleport(world, entity), pending, "{case}");
        }
        let changes = expected.is_ok() && to.dimension != from.dimension;
        let stop = Place {
            dimension: from.dimension.clone(),
            transform: detour(),
        };
        let stops = match (observer, expected) {
            (_, Err(_)) => vec![],
            (Observer::MovesFirst, Ok(())) => vec![from, stop, to],
            (_, Ok(())) => vec![from, to],
        };
        let mut here: Vec<Shown> = stops
            .windows(2)
            .map(|step| Shown {
                from: step[0].clone(),
                transform: step[1].transform,
                on_ground: OnGround(true),
            })
            .collect();
        let there: Vec<Shown> = here.pop_if(|_| changes).into_iter().collect();
        assert_eq!(shown_in(&mut server, overworld), here, "{case}");
        server.ticks(anchor, 3);
        assert_eq!(shown_in(&mut server, overworld), [], "{case}");
        assert_eq!(shown_in(&mut server, end), there, "{case}");
        let resides = if changes { end } else { overworld };
        assert!(server.player_in(resides, anchor).is_some(), "{case}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Queued {
    Placement,
    FirstPlacement,
    LevelEntry,
}

#[test]
fn a_teleport_takes_over_the_placement_that_waits_and_keeps_its_level_load() {
    let to = Transform {
        translation: DVec3::new(20.5, 90.0, -3.5),
        rotation: Rotation::new(90.0, 10.0),
    };
    let waiting = Transform::from_translation(DVec3::new(100.5, 70.0, 100.5));
    let cases = [
        (Queued::Placement, vec![LevelStep::Position]),
        (
            Queued::FirstPlacement,
            vec![LevelStep::Position, LevelStep::ChunkLoadStart],
        ),
        (
            Queued::LevelEntry,
            vec![
                LevelStep::Respawn { data_to_keep: 0 },
                LevelStep::Position,
                LevelStep::ChunkLoadStart,
            ],
        ),
    ];
    for (queued, expected) in cases {
        let (mut server, _, anchor) = start(Observer::Watches);
        let player = server.player(anchor);
        let overworld = server.dim;
        let world = server.world();
        let from = Place {
            dimension: OVERWORLD.to_buf(),
            transform: *world.get::<Transform>(player).unwrap(),
        };
        match queued {
            Queued::Placement => {
                world.write_message(PlayerRequest::place(player, Arrival::absolute(waiting)));
            }
            Queued::FirstPlacement => {
                let arrival = Arrival::absolute(waiting).starting_level_load();
                world.write_message(PlayerRequest::place(player, arrival));
            }
            Queued::LevelEntry => {
                let arrival = Arrival::respawned(waiting);
                world.write_message(EnterLevel { player, arrival });
            }
        }
        EntityTeleportRequest::to(player, to).apply(world).unwrap();

        let packets = server.ticks(anchor, 3);

        let positions: Vec<_> = packets
            .iter()
            .filter_map(|packet| match packet {
                PacketPayload::PlayerPosition(position) => Some(position),
                _ => None,
            })
            .collect();
        for position in &positions {
            assert_eq!(position.position, to.translation, "{queued:?}");
            assert_eq!(position.look, to.rotation.into(), "{queued:?}");
        }
        let steps: Vec<LevelStep> = level_steps(&packets)
            .into_iter()
            .filter(|step| {
                matches!(
                    step,
                    LevelStep::Position | LevelStep::ChunkLoadStart | LevelStep::Respawn { .. }
                )
            })
            .collect();
        assert_eq!(steps, expected, "{queued:?}");
        let world = server.world();
        assert_eq!(world.get(player), Some(&to), "{queued:?}");
        let last = positions.last().unwrap();
        assert_eq!(
            host_app::pending_teleport(world, player),
            Some((last.teleport_id.0, to.translation)),
            "{queued:?}"
        );
        let told = Shown {
            from,
            transform: to,
            on_ground: OnGround(true),
        };
        assert_eq!(shown_in(&mut server, overworld), [told], "{queued:?}");
    }
}

#[test]
fn a_placement_that_an_observer_of_a_teleport_writes_wins_over_the_teleport() {
    let (mut server, _, anchor) = start(Observer::Watches);
    let player = server.player(anchor);
    let world = server.world();
    world.add_observer(
        |teleported: On<EntityTeleported>, mut placements: MessageWriter<PlayerRequest>| {
            placements.write(PlayerRequest::place(
                teleported.entity,
                Arrival::absolute(detour()),
            ));
        },
    );
    let to = Transform::from_translation(DVec3::new(20.5, 90.0, -3.5));
    EntityTeleportRequest::to(player, to).apply(world).unwrap();

    server.ticks(anchor, 2);

    assert_eq!(server.world().get(player), Some(&detour()));
}

#[test]
fn a_teleport_after_a_respawn_in_one_tick_gives_the_place_of_the_respawned_player() {
    let cases = [
        (THE_END, OVERWORLD),
        (THE_END, THE_END),
        (THE_END, THE_NETHER),
        (OVERWORLD, OVERWORLD),
        (OVERWORLD, THE_END),
    ];
    for (respawns_in, teleports_to) in cases {
        let case = format!("respawn in {respawns_in:?}, teleport to {teleports_to:?}");
        let (mut server, _, anchor) = start(Observer::Watches);
        let nether = host_app::label_of(&server.app, "minecraft:the_nether");
        watch(server.world_in(nether));
        let session = server.session_of(anchor).unwrap();
        let player = server.player(anchor);
        let from = Place {
            dimension: OVERWORLD.to_buf(),
            transform: *server.world().get::<Transform>(player).unwrap(),
        };
        let to = Place {
            dimension: teleports_to.to_buf(),
            transform: Transform {
                translation: DVec3::new(20.5, 90.0, -3.5),
                rotation: Rotation::new(90.0, 10.0),
            },
        };
        let respawn_dimension = host_app::label_of(&server.app, &respawns_in.to_string());
        let resides = host_app::label_of(&server.app, &teleports_to.to_string());
        host_app::set_health(server.world(), player, 0.0);
        let _ = server.ticks_all(1);
        let _ = shown_in(&mut server, resides);
        let world = server.world();
        let order = EntityTeleportRequest {
            dimension: Some(to.dimension.clone()),
            ..EntityTeleportRequest::to(player, to.transform)
        };
        world.add_observer(move |_: On<Revived>, mut commands: Commands| {
            commands.queue(order.clone());
        });
        world.write_message(RespawnRequest {
            player,
            dimension: respawn_dimension,
            transform: detour(),
        });

        let packets = host_app::sent_to(session, server.ticks_all(4));

        let respawns: Vec<_> = packets
            .iter()
            .filter_map(|packet| match packet {
                PacketPayload::Respawn(respawn) => Some((
                    respawn.player_spawn_info.dimension.clone(),
                    u8::from(respawn.data_to_keep),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(respawns, [(to.dimension.clone(), 0)], "{case}");
        let positions: Vec<_> = packets
            .iter()
            .filter_map(|packet| match packet {
                PacketPayload::PlayerPosition(position) => {
                    Some((position.teleport_id.0, position.position))
                }
                _ => None,
            })
            .collect();
        let placed = server.player_in(resides, anchor).expect(&case);
        let world = server.world_in(resides);
        assert_eq!(world.get(placed), Some(&to.transform), "{case}");
        let pending = host_app::pending_teleport(world, placed);
        assert_eq!(positions, Vec::from_iter(pending), "{case}");
        let told = Shown {
            from,
            transform: to.transform,
            on_ground: OnGround(true),
        };
        assert_eq!(shown_in(&mut server, resides), [told], "{case}");
        assert!(
            host_app::health_view(server.world_in(resides), placed)
                .is_some_and(|view| view.health.health > 0.0),
            "{case}"
        );
    }
}

#[test]
fn a_player_that_teleports_in_each_tick_leaves_a_dimension_that_closes() {
    let (mut server, end, _) = start(Observer::Watches);
    let (anchor, _) = server.join_in(end, Uuid::from_u128(2), "Bouncer");
    host_app::sub_app(&mut server.app, end).add_systems(
        FixedUpdate,
        |players: Query<Entity, With<Player>>, mut commands: Commands| {
            for player in &players {
                commands.queue(EntityTeleportRequest::to(player, detour()));
            }
        },
    );
    let host = server.app.world_mut();
    host.entity_mut(end).insert(ClosedDoor::Evicted);

    server.ticks(anchor, 4);

    let overworld = server.dim;
    assert!(server.player_in(overworld, anchor).is_some());
}
