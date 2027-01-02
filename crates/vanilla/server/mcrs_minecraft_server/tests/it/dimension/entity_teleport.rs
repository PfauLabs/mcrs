use std::sync::mpsc;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::schedule::Schedules;
use bevy_ecs::system::{Command, Commands, Query};
use bevy_math::DVec3;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_END, THE_NETHER};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_cells::ClosedDoor;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{RespawnRequest, Revived};
use mcrs_minecraft_engine_player_state::{
    Arrival, EnterLevel, EntityTeleportChange, EntityTeleportRequest, EntityTeleported, Place,
    PlayerRequest, TeleportRefusal,
};
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform, Velocity};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};

use crate::host_app::{self, PlayServer, SeenPlayer};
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

#[derive(Clone)]
struct Watch(mpsc::Sender<Shown>);

impl Plugin for Watch {
    fn build(&self, app: &mut App) {
        let shown = self.0.clone();
        app.world_mut().add_observer(
            move |teleported: On<EntityTeleported>, moved: Query<(&Transform, &OnGround)>| {
                let (&transform, &on_ground) = moved.get(teleported.entity).unwrap();
                let _ = shown.send(Shown {
                    from: teleported.from.clone(),
                    transform,
                    on_ground,
                });
            },
        );
    }
}

struct Watched {
    overworld: mpsc::Receiver<Shown>,
    end: mpsc::Receiver<Shown>,
    nether: mpsc::Receiver<Shown>,
}

fn drain(shown: &mpsc::Receiver<Shown>) -> Vec<Shown> {
    shown.try_iter().collect()
}

fn start(observer: Observer) -> (PlayServer, Entity, Entity, Watched) {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    let [overworld, end, nether] = [OVERWORLD, THE_END, THE_NETHER].map(|dimension| {
        let (shown, received) = mpsc::channel();
        app.add_dimension_plugin_to(dimension, Watch(shown));
        received
    });
    let watched = Watched {
        overworld,
        end,
        nether,
    };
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
    server.at_tick_start(move |world| match observer {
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
    });
    (server, end, anchor, watched)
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
        let (mut server, end, anchor, watched) = start(observer);
        let overworld = server.dim;
        let player = server.seen(anchor).entity;
        let told_case = case.clone();
        let applied = server.at_tick_start(move |world| {
            let case = told_case;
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
            assert_eq!(drain(&watched.overworld), here, "{case}");
            (watched, there, changes)
        });
        server.ticks(anchor, 3);
        let (watched, there, changes) = applied.take().expect("the dimension ran its tick");
        assert_eq!(drain(&watched.overworld), [], "{case}");
        assert_eq!(drain(&watched.end), there, "{case}");
        let resides = if changes { end } else { overworld };
        assert!(server.seen_in(resides, anchor).is_some(), "{case}");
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
        let (mut server, _, anchor, watched) = start(Observer::Watches);
        let player = server.seen(anchor).entity;
        let applied = server.at_tick_start(move |world| {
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
            from
        });

        let (packets, (placed, pending)) = server.ticks_to(anchor, 3, move |world| {
            (
                world.get::<Transform>(player).copied(),
                host_app::pending_teleport(world, player),
            )
        });
        let from = applied.take().expect("the dimension ran its tick");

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
        assert_eq!(placed, Some(to), "{queued:?}");
        let last = positions.last().unwrap();
        assert_eq!(
            pending,
            Some((last.teleport_id.0, to.translation)),
            "{queued:?}"
        );
        let told = Shown {
            from,
            transform: to,
            on_ground: OnGround(true),
        };
        assert_eq!(drain(&watched.overworld), [told], "{queued:?}");
    }
}

#[test]
fn a_placement_that_an_observer_of_a_teleport_writes_wins_over_the_teleport() {
    let (mut server, _, anchor, _) = start(Observer::Watches);
    let player = server.seen(anchor).entity;
    server.at_tick_start(move |world| {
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
    });

    server.ticks(anchor, 2);

    assert_eq!(server.seen(anchor).transform, detour());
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
        let (mut server, end, anchor, watched) = start(Observer::Watches);
        let overworld = server.dim;
        let session = server.session_of(anchor).unwrap();
        let SeenPlayer {
            entity: player,
            transform,
            ..
        } = server.seen(anchor);
        let from = Place {
            dimension: OVERWORLD.to_buf(),
            transform,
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
        let shown = if resides == overworld {
            &watched.overworld
        } else if resides == end {
            &watched.end
        } else {
            &watched.nether
        };
        server.at_tick_start(move |world| host_app::set_health(world, player, 0.0));
        let _ = server.ticks_all(1);
        let _ = drain(shown);
        let order = EntityTeleportRequest {
            dimension: Some(to.dimension.clone()),
            ..EntityTeleportRequest::to(player, to.transform)
        };
        server.at_tick_start(move |world| {
            world.add_observer(move |_: On<Revived>, mut commands: Commands| {
                commands.queue(order.clone());
            });
            world.write_message(RespawnRequest {
                player,
                dimension: respawn_dimension,
                transform: detour(),
            });
        });

        let (packets, (placed, pending, view)) = server.ticks_all_to_in(resides, 4, move |world| {
            let placed = host_app::player_of(world, session).expect("the player arrived");
            (
                world.get::<Transform>(placed).copied(),
                host_app::pending_teleport(world, placed),
                host_app::health_view(world, placed),
            )
        });
        let packets = host_app::sent_to(session, packets);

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
        assert_eq!(placed, Some(to.transform), "{case}");
        assert_eq!(positions, Vec::from_iter(pending), "{case}");
        let told = Shown {
            from,
            transform: to.transform,
            on_ground: OnGround(true),
        };
        assert_eq!(drain(shown), [told], "{case}");
        assert!(view.is_some_and(|view| view.health.health > 0.0), "{case}");
    }
}

#[test]
fn a_player_that_teleports_in_each_tick_leaves_a_dimension_that_closes() {
    let (mut server, end, _, _) = start(Observer::Watches);
    let (anchor, _) = server.join_in(end, Uuid::from_u128(2), "Bouncer");
    let bouncing = server.at_tick_start_in(end, |world| {
        world.resource_mut::<Schedules>().add_systems(
            FixedUpdate,
            |players: Query<Entity, With<Player>>, mut commands: Commands| {
                for player in &players {
                    commands.queue(EntityTeleportRequest::to(player, detour()));
                }
            },
        );
    });
    let host = server.app.world_mut();
    host.entity_mut(end).insert(ClosedDoor::Evicted);

    server.ticks(anchor, 4);

    let overworld = server.dim;
    bouncing.take().expect("the dimension ran its tick");
    assert!(server.seen_in(overworld, anchor).is_some());
}
