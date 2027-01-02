use std::path::Path;

use bevy_app::{App, FixedUpdate, Last, Plugin};
use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter, Messages};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Command, Commands, Query, Res, ResMut, SystemParam};
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_core::{Difficulty, Direction, Look};
use mcrs_minecraft_damage::{Air, DamageSource, HealthState, Hit, HurtBy};
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_END};
use mcrs_minecraft_engine_bus::{BlockActionAck, OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_cells::{ClosedDoor, DimCells};
use mcrs_minecraft_engine_channel::{JoinPose, JoinPrepared};
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome};
use mcrs_minecraft_engine_damage::{DamageSet, HitTarget, PendingHits, damage_type_id};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules};
use mcrs_minecraft_engine_health::{
    Died, HealthRequest, HealthSnapshot, HealthWriter, RespawnRequest, Revived,
};
use mcrs_minecraft_engine_mob_effect::{
    EffectAction, EffectEdit, EffectEditReview, MobEffectPlugin,
};
use mcrs_minecraft_engine_player_state::{
    Arrival as PlayerArrival, EntityTeleportRequest, EntityTeleported, FireTicks, Place,
    PlayerFileState, PlayerFood, PortalCooldown, UnloadedClient, player_network_id,
};
use mcrs_minecraft_engine_shared::{
    PersistedRegistry, PersistedSnapshot, PlayerFlying, SavedSpawn,
};
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_entity_data_key::damage_type_keys::GENERIC;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_entity_value::{FrozenTicks, PlayerSprinting, ShiftKey};
use mcrs_minecraft_game_mode::{AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_mob_effect::{ActiveEffects, Effect, EffectDuration, EffectFlags};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::{FallDistance, Transform};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundChangeDifficulty;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, PlayerCommandAction, PlayerInputFlags, ServerboundAcceptTeleportation,
    ServerboundChatCommand, ServerboundClientCommand, ServerboundMovePlayerPos,
    ServerboundPlayerCommand, ServerboundPlayerInput, ServerboundUseItemOn,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_save::{PlayerDat, RespawnData};
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_respawn::{SpawnResidency, VanillaRespawnPlugin};
use mcrs_minecraft_wire::{Bounded, VarInt};

use crate::command::commands::{land_stone_column, queue_stone_column};
use crate::host_app::{self, Arrival, PlayServer, sent_to};
use crate::support::{LevelStep, Pose, changes, level_steps, pose};
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_job_fixtures::{JobAnswer, TickEndJobs};
use mcrs_minecraft_engine_column_lifecycle::{ColumnLoading, HotTicket};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_voxel::{BlockPos, ColumnPos};

const PLAYER: Uuid = Uuid::from_u128(1);

const SPAWN_COLUMNS: [ColumnPos; 4] = [
    ColumnPos::new(-1, -1),
    ColumnPos::new(0, -1),
    ColumnPos::new(-1, 0),
    ColumnPos::new(0, 0),
];

struct Case {
    name: &'static str,
    killed: bool,
    requests: usize,
}

const PLD_NET_001: [LevelStep; 9] = [
    LevelStep::Respawn { data_to_keep: 0 },
    LevelStep::OpLevel(26),
    LevelStep::Commands,
    LevelStep::Abilities,
    LevelStep::Position,
    LevelStep::Time,
    LevelStep::ChunkLoadStart,
    LevelStep::TickingState,
    LevelStep::FrozenTicks,
];

fn respawn_sequence(sent: &[PacketPayload]) -> Vec<LevelStep> {
    level_steps(sent)
        .into_iter()
        .skip_while(|step| !matches!(step, LevelStep::Respawn { .. }))
        .take(PLD_NET_001.len())
        .collect()
}

#[test]
fn perform_respawn_respawns_a_dead_player_at_the_world_spawn_and_ignores_a_living_one() {
    for case in [
        Case {
            name: "dead",
            killed: true,
            requests: 1,
        },
        Case {
            name: "dead, two requests in one tick",
            killed: true,
            requests: 2,
        },
        Case {
            name: "alive",
            killed: false,
            requests: 1,
        },
    ] {
        let mut server = PlayServer::start(respawn_app(), &[(PLAYER, 2)], 0);
        queue_stone_column(&server, 0, 0);
        let (anchor, _, player) = server.join_to(PLAYER, "player", |_, player| player);
        let _ = server.ticks_all(5);
        let session = server.session_of(anchor).unwrap();
        if case.killed {
            server.queue(
                anchor,
                &ServerboundChatCommand {
                    command: Bounded("kill @s"),
                },
            );
            let _ = server.ticks_all(2);
            server.at_tick_start(move |world| fly_in_creative(world, player));
            let _ = server.ticks_all(1);
        }
        server.land_stored_columns(SPAWN_COLUMNS);
        let earlier = server.at_tick_start(move |world| life_of(world, player));

        for _ in 0..case.requests {
            server.queue(
                anchor,
                &ServerboundClientCommand {
                    action: ClientCommandAction::PerformRespawn,
                },
            );
        }
        let (packets, (health, at, flying)) =
            server.ticks_all_to(2, move |world| life_of(world, player));
        let sent = sent_to(session, packets);
        let (before, from, _) = earlier.take().unwrap();
        let respawns = sent
            .iter()
            .filter(|packet| matches!(packet, PacketPayload::Respawn(_)))
            .count();

        if case.killed {
            assert_eq!(
                before.health.health, 0.0,
                "{}: the player is dead",
                case.name
            );
            assert_eq!(respawns, 1, "{}: PLD-NET-001 sends one respawn", case.name);
            assert_eq!(
                respawn_sequence(&sent),
                PLD_NET_001,
                "{}: PLD-NET-001 steps 1, 2, 4, 8 and 9",
                case.name
            );
            assert_eq!(
                flying,
                Some(PlayerFlying(false)),
                "{}: PLD-RST-002 takes the flight from the game mode alone",
                case.name
            );
            assert_eq!(
                health,
                host_app::HealthView::alive(20.0),
                "{}: alive again",
                case.name
            );
            let offset = at - DVec3::new(0.5, 64.0, 0.5);
            assert!(
                offset.x.abs() <= 10.0 && offset.z.abs() <= 10.0 && offset.y == 0.0,
                "{}: PLD-RSP-004 puts the player on the stone inside the respawn radius around the world spawn, got {at}",
                case.name
            );
        } else {
            assert_eq!(
                (respawns, health, at),
                (0, before, from),
                "{}: PLD-RSP-001 ignores the request of a living player",
                case.name
            );
        }
    }
}

fn life_of(
    world: &mut World,
    player: Entity,
) -> (host_app::HealthView, DVec3, Option<PlayerFlying>) {
    (
        host_app::health_view(world, player).unwrap(),
        world.get::<Transform>(player).unwrap().translation,
        world.get::<PlayerFlying>(player).copied(),
    )
}

fn respawn_app() -> App {
    respawn_app_on(host_app::make_host_app())
}

fn respawn_app_on(mut app: App) -> App {
    app.insert_resource(TickPace::new(20));
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin::default(),
    ));
    app
}

fn overworld_and_end() -> PlayServer {
    overworld_and_end_on(respawn_app())
}

fn overworld_and_end_on(app: App) -> PlayServer {
    let server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[(PLAYER, 2)],
        0,
    );
    server.at_tick_start(|world| {
        world
            .resource_mut::<GameRules>()
            .set(GameRule::RespawnRadius, 0);
    });
    server
}

fn kill_and_respawn(server: &mut PlayServer, dim: Entity, anchor: Entity) {
    server.queue(
        anchor,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    let _ = server.ticks_all(2);
    let session = server.session_of(anchor).unwrap();
    server.at_tick_start_in(dim, move |world| {
        let dead = host_app::player_of(world, session).unwrap();
        fly_in_creative(world, dead);
    });
    let _ = server.ticks_all(1);

    server.queue(
        anchor,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
}

fn respawn_from_the_end<R: Send + 'static>(
    server: &mut PlayServer,
    read: impl FnOnce(&mut World, PlayerSession) -> R + Send + 'static,
) -> (Entity, Vec<PacketPayload>, R) {
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let (anchor, _) = server.join_in(end, PLAYER, "player");
    let session = server.session_of(anchor).unwrap();
    kill_and_respawn(server, end, anchor);
    let (packets, answer) = server.ticks_all_to(6, move |world| read(world, session));
    (anchor, sent_to(session, packets), answer)
}

fn told_positions(sent: &[PacketPayload]) -> Vec<(i32, DVec3)> {
    sent.iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerPosition(position) => {
                Some((position.teleport_id.0, position.position))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn perform_respawn_in_another_dimension_places_the_player_on_the_ground_of_the_world_spawn() {
    let mut server = overworld_and_end();
    queue_stone_column(&server, 0, 0);

    let (_, sent, (at, pending)) = respawn_from_the_end(&mut server, |world, session| {
        let player = host_app::player_of(world, session)
            .expect("PLD-RSP-002 moves the player to the dimension of the world spawn");
        (
            world.get::<Transform>(player).unwrap().translation,
            host_app::pending_teleport(world, player),
        )
    });

    let told = told_positions(&sent).last().copied();
    let spawn = DVec3::new(0.5, 64.0, 0.5);
    assert_eq!(
        (at, told.map(|(_, position)| position), pending),
        (spawn, Some(spawn), told.map(|(id, _)| (id, spawn))),
        "PLD-RSP-004 puts the player on the stone of the target dimension, tells the client and waits for its accept"
    );
}

#[derive(Resource, Default)]
struct LeftPlaces(Vec<Place>);

#[test]
fn a_teleport_that_leads_to_the_world_spawn_ends_on_its_ground_and_is_told_once() {
    let rows = [
        (THE_END, OVERWORLD, "a teleport to the world spawn"),
        (OVERWORLD, THE_END, "a teleport to a dimension that closes"),
    ];
    for (leaves, asks, case) in rows {
        let mut server = overworld_and_end();
        queue_stone_column(&server, 0, 0);
        server.at_tick_start(|world| {
            world.init_resource::<LeftPlaces>();
            world.add_observer(
                |teleported: On<EntityTeleported>, mut left: ResMut<LeftPlaces>| {
                    left.0.push(teleported.from.clone());
                },
            );
        });
        let home = host_app::label_of(&server.app, &leaves.to_string());
        let (anchor, _, player) = server.join_in_to(home, PLAYER, "player", |_, player| player);
        if asks == THE_END {
            let asked = host_app::label_of(&server.app, &asks.to_string());
            let host = server.app.world_mut();
            host.entity_mut(asked).insert(ClosedDoor::Evicted);
        }
        let asked = server.at_tick_start_in(home, move |world| {
            let from = Place {
                dimension: leaves.to_buf(),
                transform: *world.get::<Transform>(player).unwrap(),
            };
            let inside_stone = Transform::from_translation(DVec3::new(0.5, 10.0, 0.5));
            EntityTeleportRequest {
                dimension: Some(asks.to_buf()),
                arrival: PlayerArrival::at_world_spawn(inside_stone),
                ..EntityTeleportRequest::to(player, inside_stone)
            }
            .apply(world)
            .unwrap();
            from
        });

        let session = server.session_of(anchor).unwrap();
        let (_, (at, left)) = server.ticks_all_to(6, move |world| {
            let player = host_app::player_of(world, session).expect(case);
            (
                world.get::<Transform>(player).unwrap().translation,
                world.resource::<LeftPlaces>().0.clone(),
            )
        });
        let from = asked.take().unwrap();
        assert_eq!(at, DVec3::new(0.5, 64.0, 0.5), "{case}");
        assert_eq!(left, [from], "{case}");
    }
}

#[test]
fn a_spawn_search_that_ends_at_the_arrival_position_starts_a_teleport_and_tells_the_client() {
    let mut server = overworld_and_end();
    queue_stone_column(&server, 0, 0);
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    for dim in [server.dim, end] {
        server.at_tick_start_in(dim, |world| {
            world.insert_resource(SavedSpawn(RespawnData {
                pos: [0, 64, 0],
                ..RespawnData::default()
            }));
        });
    }

    let (_, sent, pending) = respawn_from_the_end(&mut server, |world, session| {
        let player = host_app::player_of(world, session)
            .expect("PLD-RSP-002 moves the player to the dimension of the world spawn");
        host_app::pending_teleport(world, player)
    });

    let told = told_positions(&sent);
    let spawn = DVec3::new(0.5, 64.0, 0.5);
    assert_eq!(
        (
            told.iter()
                .map(|&(_, position)| position)
                .collect::<Vec<_>>(),
            pending,
        ),
        (vec![spawn, spawn], told.last().map(|&(id, _)| (id, spawn))),
        "PLD-RSP-004: the end of the spawn search places the player even at the position of its arrival, so the client gets a second position and the server waits for its accept"
    );
}

#[test]
fn a_respawn_in_the_tick_that_ends_a_spawn_search_gives_the_final_placement() {
    let mut server = overworld_and_end();
    let overworld = server.dim;
    server.leave_missing_columns_unanswered(overworld);
    let (anchor, _, player) = respawn_from_the_end(&mut server, |world, session| {
        host_app::player_of(world, session)
            .expect("PLD-RSP-002 moves the player to the dimension of the world spawn")
    });
    let session = server.session_of(anchor).unwrap();
    server.queue(
        anchor,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    let _ = server.ticks_all(2);
    let respawned = Transform::default().with_translation(DVec3::new(4.5, 70.0, 4.5));
    let earlier = server.at_tick_start(move |world| {
        let waiting = world.get::<Transform>(player).unwrap().translation;
        land_stone_column(world, 0, 0);
        world.write_message(RespawnRequest {
            player,
            dimension: overworld,
            transform: respawned,
        });
        waiting
    });
    let (packets, (at, pending, flying)) = server.ticks_all_to(4, move |world| {
        (
            world.get::<Transform>(player).unwrap().translation,
            host_app::pending_teleport(world, player),
            world.get::<PlayerFlying>(player).copied(),
        )
    });
    let sent = sent_to(session, packets);
    let waiting = earlier.take().unwrap();

    let told = told_positions(&sent);
    assert_eq!(
        (
            waiting,
            at,
            told.iter()
                .map(|&(_, position)| position)
                .collect::<Vec<_>>(),
            pending,
        ),
        (
            DVec3::new(0.5, 0.0, 0.5),
            respawned.translation,
            vec![respawned.translation],
            told.last().map(|&(id, _)| (id, respawned.translation)),
        ),
        "the spawn search waits for its column, and the respawn of the tick that loads it places the player last, with the one position packet of the tick"
    );
    assert_eq!(
        respawn_sequence(&sent),
        PLD_NET_001,
        "PLD-NET-001 steps 1, 2, 4, 8 and 9, with the data to keep of PLD-NET-002"
    );
    let respawned = sent
        .iter()
        .position(|packet| matches!(packet, PacketPayload::Respawn(_)))
        .unwrap_or(sent.len());
    assert_eq!(
        changes(&sent[respawned..]).last(),
        Some(&ClientboundChangeDifficulty {
            difficulty: Difficulty::Normal,
            locked: false,
        }),
        "DIFF-WIRE-002: a respawn into another dimension is followed by the current difficulty"
    );
    assert_eq!(
        flying,
        Some(PlayerFlying(false)),
        "PLD-RST-002 takes the flight from the game mode alone"
    );
}

#[derive(Bundle, Clone, Copy, Debug, Default, PartialEq)]
struct OneLife {
    file: PlayerFileState,
    air: Air,
    fall: FallDistance,
    speeds: AbilitySpeeds,
}

#[test]
fn pld_rst_002_a_respawn_gives_the_start_values_of_a_new_player() {
    let spent = OneLife {
        file: PlayerFileState {
            food: PlayerFood {
                level: 3,
                saturation: 0.0,
                exhaustion: 1.0,
            },
            fire: FireTicks(80),
            frozen: FrozenTicks(90),
            portal_cooldown: PortalCooldown(70),
        },
        air: Air::new(60),
        fall: FallDistance(9.0),
        speeds: AbilitySpeeds {
            flying: 0.2,
            walking: 0.3,
        },
    };
    for died_in in ["minecraft:overworld", "minecraft:the_end"] {
        let mut server = overworld_and_end();
        queue_stone_column(&server, 0, 0);
        let dim = host_app::label_of(&server.app, died_in);
        let (anchor, _, player) = server.join_in_to(dim, PLAYER, "player", |_, player| player);
        let _ = server.ticks_all(2);
        server.at_tick_start_in(dim, move |world| {
            world.entity_mut(player).insert(spent);
        });
        kill_and_respawn(&mut server, dim, anchor);
        let session = server.session_of(anchor).unwrap();
        let (_, life) = server.ticks_all_to(6, move |world| {
            let player = host_app::player_of(world, session).unwrap();
            let life = world.entity(player);
            OneLife {
                file: PlayerFileState {
                    food: *life.get().unwrap(),
                    fire: *life.get().unwrap(),
                    frozen: *life.get().unwrap(),
                    portal_cooldown: *life.get().unwrap(),
                },
                air: *life.get().unwrap(),
                fall: *life.get().unwrap(),
                speeds: *life.get().unwrap(),
            }
        });

        assert_eq!(life, OneLife::default(), "{died_in}");
    }
}

#[derive(Resource)]
struct RespawnsIn(Entity);

#[derive(Resource, Default)]
struct Reviews {
    refused: Option<MobEffect>,
    seen: Vec<MobEffect>,
}

#[derive(Clone)]
struct EditsOfTwoLivesPlugin;

impl Plugin for EditsOfTwoLivesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Reviews>()
            .add_observer(review_edit)
            .add_observer(start_new_life)
            .add_systems(
                FixedUpdate,
                end_old_life_and_respawn.in_set(DamageSet::Report),
            );
    }
}

fn review_edit(mut review: On<EffectEditReview>, mut reviews: ResMut<Reviews>) {
    if let EffectAction::Add(effect) = &review.action {
        let kind = effect.kind;
        reviews.seen.push(kind);
        review.cancelled = reviews.refused == Some(kind);
    }
}

#[derive(SystemParam)]
struct LifeWriter<'w, 's> {
    registries: Res<'w, CurrentRegistries>,
    keys: Query<'w, 's, &'static EntityUuid>,
    health: MessageWriter<'w, HealthRequest>,
    hits: ResMut<'w, PendingHits>,
    commands: Commands<'w, 's>,
}

impl LifeWriter<'_, '_> {
    fn write(&mut self, player: Entity, kinds: &[MobEffect], absorption: f32, hit: f32, air: Air) {
        for &kind in kinds {
            self.commands.queue(EffectEdit {
                target: player,
                action: EffectAction::Add(Effect::new(
                    kind,
                    0,
                    EffectDuration::Infinite,
                    EffectFlags::default(),
                )),
            });
        }
        self.commands.entity(player).insert(air);
        self.health
            .write(HealthRequest::set_absorption(player, absorption));
        self.hits.push(
            HitTarget {
                entity: player,
                key: *self.keys.get(player).unwrap(),
                position: DVec3::ZERO,
            },
            WriterKey::Command { sequence: 0 },
            Hit::new(
                hit,
                DamageSource::of(damage_type_id(&self.registries, GENERIC).unwrap()),
            ),
            None,
        );
    }
}

fn end_old_life_and_respawn(
    mut deaths: MessageReader<Died>,
    respawns_in: Res<RespawnsIn>,
    mut requests: MessageWriter<RespawnRequest>,
    mut life: LifeWriter,
) {
    for death in deaths.read() {
        life.write(death.target, &[MobEffect::Haste], 4.0, 9.0, Air::new(40));
        life.health.write(HealthRequest::set(death.target, 1.0));
        requests.write(RespawnRequest {
            player: death.target,
            dimension: respawns_in.0,
            transform: Transform::default(),
        });
    }
}

fn start_new_life(revived: On<Revived>, mut life: LifeWriter, mut healths: HealthWriter) {
    let start = healths.get(revived.player).unwrap();
    healths.set(
        revived.player,
        &HealthSnapshot {
            health: HealthState::new(start.health.health - 8.0),
            ..start
        },
    );
    life.write(
        revived.player,
        &[MobEffect::NightVision, MobEffect::Speed],
        2.0,
        5.0,
        Air::new(200),
    );
}

#[derive(Debug, PartialEq)]
struct NewLife {
    effects: Vec<MobEffect>,
    health: f32,
    absorption: f32,
    air: Air,
    hurt_by: Option<HurtBy>,
}

struct LifeCase {
    died_in: &'static str,
    refused: Option<MobEffect>,
    expected: NewLife,
}

fn reviews_seen(server: &PlayServer, dim: Entity) -> JobAnswer<Vec<MobEffect>> {
    server.at_tick_end_in(dim, |world| world.resource::<Reviews>().seen.clone())
}

#[test]
fn a_write_reaches_only_the_life_that_it_was_made_for() {
    let struck = |effects| NewLife {
        effects,
        health: 9.0,
        absorption: 0.0,
        air: Air::new(200),
        hurt_by: None,
    };
    for case in [
        LifeCase {
            died_in: "minecraft:overworld",
            refused: None,
            expected: struck(vec![MobEffect::Speed, MobEffect::NightVision]),
        },
        LifeCase {
            died_in: "minecraft:overworld",
            refused: Some(MobEffect::Speed),
            expected: struck(vec![MobEffect::NightVision]),
        },
        LifeCase {
            died_in: "minecraft:the_end",
            refused: None,
            expected: NewLife {
                health: 12.0,
                absorption: 2.0,
                ..struck(vec![MobEffect::Speed, MobEffect::NightVision])
            },
        },
    ] {
        let mut app = respawn_app();
        app.add_dimension_plugin(MobEffectPlugin);
        app.add_dimension_plugin(EditsOfTwoLivesPlugin);
        let mut server = overworld_and_end_on(app);
        queue_stone_column(&server, 0, 0);
        let overworld = server.dim;
        let dim = host_app::label_of(&server.app, case.died_in);
        for world in [
            overworld,
            host_app::label_of(&server.app, "minecraft:the_end"),
        ] {
            server.at_tick_start_in(world, move |world| {
                world.insert_resource(RespawnsIn(overworld));
            });
        }
        let refused = case.refused;
        server.at_tick_start_in(dim, move |world| {
            world.resource_mut::<Reviews>().refused = refused;
        });
        let (anchor, _, player) = server.join_in_to(dim, PLAYER, "player", |_, player| player);
        let _ = server.ticks_all(2);
        server.at_tick_start_in(dim, move |world| {
            world.entity_mut(player).insert((
                PlayerGameMode(GameMode::Survival),
                HurtBy {
                    attacker: EntityUuid(PLAYER),
                    tick: u64::MAX,
                },
            ));
        });
        server.queue(
            anchor,
            &ServerboundChatCommand {
                command: Bounded("kill @s"),
            },
        );
        let mut seen = None;
        for _ in 0..5 {
            let answer = reviews_seen(&server, dim);
            let _ = server.ticks_all(1);
            seen = answer.take().or(seen);
        }
        let session = server.session_of(anchor).unwrap();
        let answer = reviews_seen(&server, dim);
        let (_, life) = server.ticks_all_to(1, move |world| {
            let player = host_app::player_of(world, session).unwrap();
            let state = host_app::health_view(world, player).unwrap().health;
            NewLife {
                effects: world
                    .get::<ActiveEffects>(player)
                    .into_iter()
                    .flat_map(ActiveEffects::iter)
                    .map(|effect| effect.kind)
                    .collect(),
                health: state.health,
                absorption: state.absorption,
                air: *world.get(player).unwrap(),
                hurt_by: world.get(player).copied(),
            }
        });

        assert_eq!(
            answer.take().or(seen).expect("the dimension ran a tick"),
            [MobEffect::Haste, MobEffect::NightVision, MobEffect::Speed],
            "{} {:?}: one edit gives one review",
            case.died_in,
            case.refused
        );
        assert_eq!(life, case.expected, "{} {:?}", case.died_in, case.refused);
    }
}

fn fly_in_creative(world: &mut World, player: Entity) {
    world
        .entity_mut(player)
        .insert((PlayerGameMode(GameMode::Creative), PlayerFlying(true)));
}

#[test]
fn the_login_shows_the_death_screen_unless_immediate_respawn_is_on() {
    for immediate_respawn in [false, true] {
        let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
        server.at_tick_start(move |world| {
            world
                .resource_mut::<GameRules>()
                .set(GameRule::ImmediateRespawn, i32::from(immediate_respawn));
        });
        let (_, packets) = server.join(PLAYER, "player");
        let shown = packets.iter().find_map(|packet| match packet {
            PacketPayload::PlayerLogin(login) => Some(login.show_death_screen),
            _ => None,
        });
        assert_eq!(
            shown,
            Some(!immediate_respawn),
            "the death screen flag of the login is the negation of immediate_respawn={immediate_respawn}"
        );
    }
}

struct HoldCase {
    name: &'static str,
    spawn_x: i32,
    radius: i32,
    first: &'static [[i32; 2]],
    rest: &'static [[i32; 2]],
    entered: DVec3,
}

fn ticks_with_joins(
    server: &mut PlayServer,
    ticks: usize,
) -> (Vec<OutboundPlayerPacket>, Vec<JoinPrepared>) {
    let mut packets = Vec::new();
    let mut joins = Vec::new();
    for _ in 0..ticks {
        packets.extend(server.ticks_all(1));
        joins.extend(
            server
                .app
                .world_mut()
                .resource_mut::<Messages<JoinPrepared>>()
                .drain(),
        );
    }
    (packets, joins)
}

#[test]
fn a_player_without_a_saved_position_waits_for_the_spawn_columns_and_enters_on_the_surface() {
    for case in [
        HoldCase {
            name: "one spawn column",
            spawn_x: 0,
            radius: 0,
            first: &[],
            rest: &[
                [-1, -1],
                [0, -1],
                [1, -1],
                [-1, 0],
                [0, 0],
                [1, 0],
                [-1, 1],
                [0, 1],
                [1, 1],
            ],
            entered: DVec3::new(0.5, 64.0, 0.5),
        },
        HoldCase {
            name: "spawn column between loaded corners",
            spawn_x: 1,
            radius: 15,
            first: &[[-1, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1]],
            rest: &[[0, -1], [0, 0]],
            entered: DVec3::new(1.5, 64.0, 0.5),
        },
    ] {
        let mut app = host_app::make_host_app();
        app.add_plugins((
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaRespawnPlugin {
                join_distance: 0,
                ..VanillaRespawnPlugin::default()
            },
        ));
        let mut server = PlayServer::start(app, &[], 0);
        let dim = server.dim;
        let (radius, spawn_x) = (case.radius, case.spawn_x);
        server.at_tick_start(move |world| {
            world
                .resource_mut::<GameRules>()
                .set(GameRule::RespawnRadius, radius);
            world.insert_resource(SavedSpawn(RespawnData {
                pos: [spawn_x, 0, 0],
                ..RespawnData::default()
            }));
        });
        server.leave_missing_columns_unanswered(dim);
        let arrival = Arrival {
            uuid: PLAYER,
            name: "player",
            position: DVec3::ZERO,
            view_distance: 2,
        };
        let anchor = host_app::prepare_unplaced(&mut server.app, dim, &arrival);
        let session = server.session_of(anchor).unwrap();
        for [x, z] in case.first {
            queue_stone_column(&server, *x, *z);
        }
        let (mut sent, before_columns) = ticks_with_joins(&mut server, 3);

        for [x, z] in case.rest {
            queue_stone_column(&server, *x, *z);
        }
        let (packets, after_columns) = ticks_with_joins(&mut server, 3);
        sent.extend(packets);
        let entering = Arrival {
            position: case.entered,
            ..arrival
        };
        host_app::enter_prepared(&mut server.app, dim, &entering, anchor);
        let (packets, at) = server.ticks_all_to(3, move |world| {
            host_app::player_of(world, session)
                .map(|player| world.get::<Transform>(player).unwrap().translation)
        });
        sent.extend(packets);
        let first_told = sent_to(session, sent)
            .into_iter()
            .find_map(|packet| match packet {
                PacketPayload::PlayerPosition(position) => Some(position.position),
                _ => None,
            });
        assert_eq!(
            (before_columns, after_columns, at, first_told),
            (
                vec![],
                vec![JoinPrepared {
                    dim,
                    session,
                    pose: JoinPose::At(Transform::from_translation(case.entered)),
                }],
                Some(case.entered),
                Some(case.entered)
            ),
            "{}: SAVE-PLAYER-001 and PLD-RSP-007: the join waits for every spawn column, then enters on the stone and sends no earlier position",
            case.name
        );
    }
}

fn fail_generation(server: &mut PlayServer, dim: Entity) {
    let mut cells = server.app.world_mut().resource_mut::<DimCells>();
    let asked: Vec<ColumnPos> = cells
        .take_generation_asks(dim)
        .map(|ask| ask.column)
        .collect();
    for column in asked {
        let outcome = GenerationOutcome::Failed;
        cells.deliver_generated(dim, GenerationAnswer { column, outcome });
    }
}

#[test]
fn a_player_enters_an_empty_dimension_by_the_blocks_of_its_spawn_columns() {
    for (failed, y, rule) in [
        (
            true,
            64.0,
            "PLD-DEV-010: a column with no blocks gives the bottom centre of the world spawn",
        ),
        (
            false,
            -63.0,
            "PLD-RSP-006: a generated column of air takes the height fix",
        ),
    ] {
        let mut server = PlayServer::start(respawn_app(), &[], 0);
        let dim = server.dim;
        server.at_tick_start(|world| {
            world.insert_resource(SavedSpawn(RespawnData {
                pos: [0, 64, 0],
                ..RespawnData::default()
            }));
        });
        if failed {
            server.leave_missing_columns_unanswered(dim);
        }
        let arrival = Arrival {
            uuid: PLAYER,
            name: "player",
            position: DVec3::ZERO,
            view_distance: 2,
        };
        let anchor = host_app::prepare_unplaced(&mut server.app, dim, &arrival);
        let session = server.session_of(anchor).unwrap();
        if failed {
            let (_, before) = ticks_with_joins(&mut server, 3);
            assert_eq!(before, [], "the join waits for the spawn columns");
        } else {
            server.land_stored_columns(SPAWN_COLUMNS);
        }

        let mut prepared = Vec::new();
        for _ in 0..10 {
            if failed {
                fail_generation(&mut server, dim);
            }
            prepared.extend(ticks_with_joins(&mut server, 1).1);
        }

        assert_eq!(
            prepared,
            [JoinPrepared {
                dim,
                session,
                pose: JoinPose::At(Transform::from_translation(DVec3::new(0.5, y, 0.5))),
            }],
            "{rule}"
        );
    }
}

#[test]
fn a_join_and_a_respawn_leave_the_columns_of_a_player_live_only_with_the_live_columns_plugin() {
    for (name, app, live) in [
        ("live columns", host_app::make_host_app(), true),
        ("no live columns", host_app::make_bare_host_app(), false),
    ] {
        let mut server = PlayServer::start(respawn_app_on(app), &[(PLAYER, 2)], 0);
        let dim = server.dim;
        server.at_tick_start(|world| {
            world.insert_resource(SavedSpawn(RespawnData {
                pos: [0, 64, 0],
                ..RespawnData::default()
            }));
        });
        let arrival = Arrival {
            uuid: PLAYER,
            name: "player",
            position: DVec3::new(0.5, 64.0, 0.5),
            view_distance: 2,
        };
        let anchor = host_app::prepare_unplaced(&mut server.app, dim, &arrival);
        server.land_stored_columns(SPAWN_COLUMNS);
        let prepared = server.at_tick_start(holds);

        host_app::enter_prepared(&mut server.app, dim, &arrival, anchor);
        let session = server.session_of(anchor).unwrap();
        let entered: Vec<(Holds, bool)> = (0..6)
            .map(|_| {
                server
                    .ticks_all_to(1, move |world| {
                        let present = host_app::player_of(world, session).is_some();
                        (holds(world), present)
                    })
                    .1
            })
            .collect();
        let prepared = prepared.take().unwrap();

        assert!(
            entered.last().is_some_and(|&(_, present)| present),
            "{name}"
        );
        assert_eq!(
            (
                prepared,
                entered.iter().all(|(held, _)| held.spawn_loaded),
                entered.last().map(|(held, _)| held),
            ),
            (
                Holds {
                    tickets: 1,
                    spawn_loaded: true
                },
                live,
                Some(&Holds {
                    tickets: usize::from(live),
                    spawn_loaded: live
                }),
            ),
            "{name}: the hold of the join passes to the player without a gap, or ends"
        );

        kill_and_respawn(&mut server, dim, anchor);
        server.ticks_all(1);
        server.land_stored_columns(SPAWN_COLUMNS);
        let (_, after) = server.ticks_all_to(6, move |world| {
            let player = host_app::player_of(world, session).unwrap();
            let at = world.get::<Transform>(player).unwrap().translation;
            (at, holds(world))
        });

        assert_eq!(
            after,
            (
                DVec3::new(0.5, -63.0, 0.5),
                Holds {
                    tickets: usize::from(live),
                    spawn_loaded: live
                }
            ),
            "{name}: PLD-RSP-004: the search loads the spawn columns, places the player and lets them go"
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holds {
    tickets: usize,
    spawn_loaded: bool,
}

fn holds(world: &mut World) -> Holds {
    Holds {
        tickets: world.query::<&HotTicket>().iter(world).count(),
        spawn_loaded: world
            .query::<&ColumnLoading>()
            .single(world)
            .unwrap()
            .is_column_loaded(ColumnPos::new(0, 0)),
    }
}

#[test]
fn a_resident_spawn_keeps_the_entry_columns_loaded_with_no_player_and_follows_the_world_spawn() {
    let mut app = host_app::make_host_app();
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin {
            join_distance: 1,
            residency: SpawnResidency::Resident,
        },
    ));
    let mut server = PlayServer::start(app, &[], 0);
    server.at_tick_start(|world| {
        world.insert_resource(SavedSpawn(RespawnData {
            pos: [8, 0, 8],
            ..RespawnData::default()
        }));
    });
    let loaded = |columns: [ColumnPos; 3]| {
        move |world: &mut World| {
            let loading = world.query::<&ColumnLoading>().single(world).unwrap();
            columns.map(|column| loading.is_column_loaded(column))
        }
    };
    let (_, at_spawn) = server.ticks_all_to(
        3,
        loaded([
            ColumnPos::new(0, 0),
            ColumnPos::new(1, 1),
            ColumnPos::new(10, 10),
        ]),
    );
    server.at_tick_start(|world| {
        world.insert_resource(SavedSpawn(RespawnData {
            pos: [168, 0, 168],
            ..RespawnData::default()
        }));
    });
    let (_, moved) = server.ticks_all_to(
        3,
        loaded([
            ColumnPos::new(0, 0),
            ColumnPos::new(10, 10),
            ColumnPos::new(11, 11),
        ]),
    );
    assert_eq!(
        (at_spawn, moved),
        ([true, true, false], [false, true, true]),
        "LOGIN-JOIN-002: the entry columns around the world spawn stay loaded with no player online"
    );
}

#[derive(Resource, Default)]
struct Acks(Vec<BlockActionAck>);

fn capture_acks(mut acks: MessageReader<BlockActionAck>, mut captured: ResMut<Acks>) {
    captured.0.extend(acks.read().copied());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dying {
    Killed,
    KilledInJoinWindow,
    JoinsWithNoHealth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Acted {
    moved: bool,
    used: bool,
}

const IGNORED: Acted = Acted {
    moved: false,
    used: false,
};

const APPLIED: Acted = Acted {
    moved: true,
    used: true,
};

fn accept_pending(server: &mut PlayServer, anchor: Entity, now: Pose) -> DVec3 {
    let Some(id) = now.pending else {
        return now.position;
    };
    server.queue(
        anchor,
        &ServerboundAcceptTeleportation {
            teleport_id: VarInt(id),
            position: now.position.into(),
            look: Look::default(),
        },
    );
    ticks_to_translation(server, anchor, 2)
}

fn pose_after(server: &mut PlayServer, anchor: Entity, ticks: usize) -> Pose {
    let session = server.session_of(anchor).unwrap();
    server
        .ticks_all_to(ticks, move |world| {
            let player = host_app::player_of(world, session).unwrap();
            pose(world, player)
        })
        .1
}

fn ticks_to_translation(server: &mut PlayServer, anchor: Entity, ticks: usize) -> DVec3 {
    pose_after(server, anchor, ticks).position
}

fn act(server: &mut PlayServer, anchor: Entity, from: DVec3) -> Acted {
    let session = server.session_of(anchor).unwrap();
    server.at_tick_start(|world| world.resource_mut::<Acks>().0.clear());
    server.queue(
        anchor,
        &ServerboundMovePlayerPos {
            position: (from + DVec3::X).into(),
            flags: MoveFlags::new().with_on_ground(true),
        },
    );
    server.queue(
        anchor,
        &ServerboundUseItemOn {
            hand: Hand::Main,
            block_pos: BlockPos::new(8, 63, 8),
            face: Direction::Up,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside_block: false,
            world_border_hit: false,
            sequence: VarInt(1),
        },
    );
    let (_, acted) = server.ticks_all_to(2, move |world| {
        let player = host_app::player_of(world, session).unwrap();
        let at = world.get::<Transform>(player).unwrap().translation;
        let acks = &world.resource::<Acks>().0;
        Acted {
            moved: at != from,
            used: acks.iter().any(|ack| ack.session == session),
        }
    });
    acted
}

fn join_dying(server: &mut PlayServer, dying: Dying) -> (Entity, DVec3) {
    let anchor = match dying {
        Dying::Killed | Dying::KilledInJoinWindow => server.join(PLAYER, "player").0,
        Dying::JoinsWithNoHealth => {
            let mut dat = PlayerDat::default();
            dat.root.insert("Health", 0.0_f32);
            let registry = server.app.world().resource::<PersistedRegistry>();
            let file = PersistedSnapshot::from_dat(dat, registry, Path::new("player.dat")).unwrap();
            let arrival = Arrival {
                uuid: PLAYER,
                name: "player",
                position: DVec3::new(8.5, 64.0, 8.5),
                view_distance: 2,
            };
            let anchor = host_app::admit_with_file(&mut server.app, server.dim, &arrival, &file);
            let _ = server.ticks_all(3);
            anchor
        }
    };
    if dying != Dying::KilledInJoinWindow {
        server.load(anchor);
    }
    let now = pose_after(server, anchor, 2);
    let mut at = accept_pending(server, anchor, now);
    if let Dying::Killed | Dying::KilledInJoinWindow = dying {
        server.queue(
            anchor,
            &ServerboundChatCommand {
                command: Bounded("kill @s"),
            },
        );
        at = ticks_to_translation(server, anchor, 2);
    }
    (anchor, at)
}

#[test]
fn a_dead_player_cannot_act_until_its_respawn_and_the_load_window_after_it() {
    let rows = [
        Dying::Killed,
        Dying::KilledInJoinWindow,
        Dying::JoinsWithNoHealth,
    ];
    let mut seen = Vec::new();
    for dying in rows {
        let mut app = host_app::make_host_app();
        app.add_plugins(CommandPlugin::<VanillaCommands>::new());
        app.add_plugins(VanillaCommandsPlugin);
        app.add_plugins((
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaRespawnPlugin::default(),
        ));
        let mut server = PlayServer::start(app, &[(PLAYER, 2)], 0);
        queue_stone_column(&server, 0, 0);
        let sub_app = host_app::sub_app(&mut server.app, server.dim);
        sub_app.init_resource::<Acks>();
        sub_app.add_systems(Last, capture_acks.before(TickEndJobs));
        let (anchor, _) = join_dying(&mut server, dying);
        let session = server.session_of(anchor).unwrap();
        let health = server.at_tick_start(move |world| {
            let player = host_app::player_of(world, session).unwrap();
            host_app::health_view(world, player).unwrap().health.health
        });

        server.load(anchor);
        let at = ticks_to_translation(&mut server, anchor, 61);
        assert_eq!(health.take(), Some(0.0), "{dying:?}: the player is dead");
        let dead = act(&mut server, anchor, at);

        server.queue(
            anchor,
            &ServerboundClientCommand {
                action: ClientCommandAction::PerformRespawn,
            },
        );
        let now = pose_after(&mut server, anchor, 2);
        let at = accept_pending(&mut server, anchor, now);
        let window = act(&mut server, anchor, at);

        server.load(anchor);
        let at = ticks_to_translation(&mut server, anchor, 1);
        let loaded = act(&mut server, anchor, at);

        seen.push((dying, [dead, window, loaded]));
    }
    assert_eq!(
        seen,
        rows.map(|dying| (dying, [IGNORED, IGNORED, APPLIED])),
        "dead after player_loaded and 60 ticks, then the load window after the respawn, then player_loaded"
    );
}

#[test]
fn the_respawn_ends_a_sprint_and_a_sneak_whose_release_came_while_dead() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin::default(),
    ));
    let mut server = PlayServer::start(app, &[(PLAYER, 2)], 0);
    queue_stone_column(&server, 0, 0);
    let (anchor, _) = server.join(PLAYER, "player");
    server.load(anchor);
    let _ = server.ticks_all(2);
    let entity_id = player_network_id(server.session_of(anchor).unwrap());
    server.queue(
        anchor,
        &ServerboundPlayerCommand {
            entity_id: VarInt(entity_id),
            action: PlayerCommandAction::StartSprinting,
            data: VarInt(0),
        },
    );
    server.queue(
        anchor,
        &ServerboundPlayerInput {
            input: PlayerInputFlags::new().with_shift(true),
        },
    );
    let session = server.session_of(anchor).unwrap();
    let sprint_and_sneak = move |world: &mut World| {
        let player = host_app::player_of(world, session).unwrap();
        (
            world.get::<PlayerSprinting>(player).unwrap().0,
            *world.get::<ShiftKey>(player).unwrap(),
        )
    };
    let (_, held) = server.ticks_all_to(2, sprint_and_sneak);
    server.queue(
        anchor,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    let _ = server.ticks_all(2);
    server.queue(
        anchor,
        &ServerboundPlayerCommand {
            entity_id: VarInt(entity_id),
            action: PlayerCommandAction::StopSprinting,
            data: VarInt(0),
        },
    );
    server.queue(
        anchor,
        &ServerboundPlayerInput {
            input: PlayerInputFlags::new(),
        },
    );
    server.queue(
        anchor,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
    let (_, respawned) = server.ticks_all_to(2, sprint_and_sneak);

    assert_eq!(
        [held, respawned],
        [(true, ShiftKey(true)), (false, ShiftKey(false))],
        "PLD-DTH-003 drops the releases of a dead player, so the accepted respawn ends the sprint and the sneak"
    );
}

fn loaded_alive(world: &mut World, session: PlayerSession) -> bool {
    let Some(player) = host_app::player_of(world, session) else {
        return false;
    };
    host_app::health_view(world, player).is_some_and(|view| view.death_time.is_none())
        && world.get::<UnloadedClient>(player).is_none()
}

#[test]
fn the_load_window_after_a_respawn_ends_60_ticks_after_the_accepted_request() {
    let mut seen = Vec::new();
    let rows = [
        ("minecraft:overworld", Dying::Killed),
        ("minecraft:overworld", Dying::KilledInJoinWindow),
        ("minecraft:the_end", Dying::Killed),
    ];
    for (died_in, dying) in rows {
        let mut app = host_app::make_host_app();
        app.add_plugins(CommandPlugin::<VanillaCommands>::new());
        app.add_plugins(VanillaCommandsPlugin);
        app.add_plugins((
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaRespawnPlugin::default(),
        ));
        let mut server = PlayServer::start_in(
            app,
            &[
                ("minecraft:overworld", "minecraft:overworld"),
                ("minecraft:the_end", "minecraft:the_end"),
            ],
            &[(PLAYER, 2)],
            0,
        );
        queue_stone_column(&server, 0, 0);
        let dims = [
            server.dim,
            host_app::label_of(&server.app, "minecraft:the_end"),
        ];
        server.at_tick_start_in(dims[0], |world| {
            world
                .resource_mut::<GameRules>()
                .set(GameRule::RespawnRadius, 0);
        });
        let death_dim = host_app::label_of(&server.app, died_in);
        let (anchor, _) = server.join_in(death_dim, PLAYER, "player");
        if dying != Dying::KilledInJoinWindow {
            server.load(anchor);
        }
        let _ = server.ticks_all(10);
        kill_and_respawn(&mut server, death_dim, anchor);

        let session = server.session_of(anchor).unwrap();
        let loaded_at = (0..80).find(|_| {
            let answers = dims
                .map(|dim| server.at_tick_end_in(dim, move |world| loaded_alive(world, session)));
            let _ = server.ticks_all(1);
            answers
                .into_iter()
                .any(|answer| answer.take() == Some(true))
        });
        seen.push((died_in, dying, loaded_at));
    }
    assert_eq!(
        seen,
        rows.map(|(died_in, dying)| (died_in, dying, Some(60))),
        "PLD-DTH-003: a respawn in the same or in another dimension opens a fresh load window, and without player_loaded the window ends 60 ticks after the tick of the request"
    );
}

fn first_join() -> Vec<PacketPayload> {
    let mut server = overworld_and_end();
    queue_stone_column(&server, 0, 0);
    server.join(PLAYER, "player").1
}

fn respawn_in_the_same_dimension() -> Vec<PacketPayload> {
    let mut server = overworld_and_end();
    queue_stone_column(&server, 0, 0);
    let (anchor, _) = server.join(PLAYER, "player");
    let session = server.session_of(anchor).unwrap();
    let dim = server.dim;
    kill_and_respawn(&mut server, dim, anchor);
    sent_to(session, server.ticks_all(2))
}

fn respawn_in_another_dimension() -> Vec<PacketPayload> {
    let mut server = overworld_and_end();
    queue_stone_column(&server, 0, 0);
    respawn_from_the_end(&mut server, |_, _| ()).1
}

fn dimension_change() -> Vec<PacketPayload> {
    let mut server = overworld_and_end();
    queue_stone_column(&server, 0, 0);
    let (anchor, _, player) = server.join_to(PLAYER, "player", |_, player| player);
    let session = server.session_of(anchor).unwrap();
    server.at_tick_start(move |world| {
        let transform = *world.get::<Transform>(player).unwrap();
        host_app::travel(world, player, "minecraft:the_end", transform);
    });
    sent_to(session, server.ticks_all(2))
}

fn enter_steps(sent: &[PacketPayload]) -> Vec<LevelStep> {
    level_steps(sent)
        .into_iter()
        .skip_while(|step| !matches!(step, LevelStep::Login | LevelStep::Respawn { .. }))
        .skip(1)
        .filter(|step| {
            matches!(
                step,
                LevelStep::Login
                    | LevelStep::Respawn { .. }
                    | LevelStep::Position
                    | LevelStep::ChunkLoadStart
            )
        })
        .take(2)
        .collect()
}

#[test]
fn the_position_packet_comes_between_the_enter_packet_and_the_wait_for_chunks() {
    let cases: [(&str, fn() -> Vec<PacketPayload>); 4] = [
        ("first join", first_join),
        (
            "respawn in the same dimension",
            respawn_in_the_same_dimension,
        ),
        ("respawn in another dimension", respawn_in_another_dimension),
        ("dimension change", dimension_change),
    ];
    for (name, run) in cases {
        assert_eq!(
            enter_steps(&run()),
            [LevelStep::Position, LevelStep::ChunkLoadStart],
            "{name}: MVC-PKT-013, PLD-NET-001 and DIM-CHG-003 send the position before the wait for chunks"
        );
    }
}
