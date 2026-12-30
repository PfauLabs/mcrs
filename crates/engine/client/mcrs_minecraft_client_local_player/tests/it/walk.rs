use crate::support::session;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LocalMotion, MovementInput, PlayerLoad};
use mcrs_minecraft_client_session_fixtures::{FLOOR_TOP, OWN_PLAYER, TestSession, login, receive};
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_entity_attribute::AttributeSnapshot;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_player_motion_state::MoveRules;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerAbilities, ClientboundSetHealth, ClientboundUpdateAttributes,
};

fn logged_in(position: DVec3, game_mode: GameMode) -> Option<TestSession> {
    let mut session = session(position);
    session.receive(login(game_mode).ok()?).ok()?;
    session.insert(PlayerLoad::Loaded);
    Some(session)
}

const FORWARD: MovementInput = MovementInput {
    forward: true,
    ..MovementInput::EMPTY
};

fn walked(input: MovementInput, base: f64) -> Option<f64> {
    let mut session = logged_in(DVec3::new(8.5, FLOOR_TOP, 2.5), GameMode::Survival)?;
    session
        .receive(ClientboundUpdateAttributes {
            entity_id: VarInt(OWN_PLAYER),
            attributes: vec![AttributeSnapshot {
                attribute: Attribute::MovementSpeed.into(),
                base,
                modifiers: Vec::new(),
            }],
        })
        .ok()?;
    session.ticks(MovementInput::EMPTY, 3);
    assert!(
        session.component::<LocalMotion>()?.0.body.flags.on_ground,
        "the player stands"
    );
    let start = session.position()?;
    session.ticks(input, 20);
    let end = session.position()?;
    assert_eq!(end.y, FLOOR_TOP, "the player stays on the floor");
    Some(end.z - start.z)
}

#[test]
fn the_speed_entry_and_the_sprint_key_lengthen_a_walk() {
    let base = f64::from(0.1_f32);
    let walking = walked(FORWARD, base).unwrap();
    let faster = walked(FORWARD, 0.2).unwrap();
    let sprinting = walked(
        MovementInput {
            sprint: true,
            ..FORWARD
        },
        base,
    )
    .unwrap();
    assert!(walking > 0.0, "{walking}");
    assert!(faster > walking, "{faster} > {walking}");
    assert!(sprinting > walking, "{sprinting} > {walking}");
}

#[test]
fn the_first_step_on_stone_adds_the_input_times_the_movement_speed_and_the_speed_factor() {
    for (factor, scale) in [
        (None, 1.0),
        (Some(0.5), 0.5),
        (Some(2.0), 1.0),
        (Some(-1.0), 0.0),
    ] {
        let mut session = logged_in(DVec3::new(8.5, FLOOR_TOP, 2.5), GameMode::Survival).unwrap();
        if let Some(speed_factor) = factor {
            session.insert(MoveRules {
                speed_factor,
                ..MoveRules::default()
            });
        }
        session.ticks(MovementInput::EMPTY, 3);
        let start = session.position().unwrap();
        session.ticks(FORWARD, 1);
        let step = session.position().unwrap().z - start.z;
        let expected = f64::from(0.98_f32) * f64::from(0.1_f32) * scale;
        assert_eq!(
            step.to_bits(),
            expected.to_bits(),
            "factor {factor:?}: {step} != {expected}"
        );
    }
}

#[test]
fn a_player_with_no_health_ignores_the_move_and_jump_keys_until_it_heals() {
    let mut session = logged_in(DVec3::new(8.5, FLOOR_TOP, 2.5), GameMode::Survival).unwrap();
    session.ticks(MovementInput::EMPTY, 3);
    let health = |health| ClientboundSetHealth {
        health,
        food: VarInt(20),
        saturation: 5.0,
    };
    let held = MovementInput {
        jump: true,
        ..FORWARD
    };
    session.receive(health(0.0)).unwrap();
    session.app.world_mut().run_schedule(Update);
    let start = session.position().unwrap();
    session.ticks(held, 10);
    assert_eq!(
        session.position().unwrap(),
        start,
        "a dead player stays in place"
    );

    session.receive(health(20.0)).unwrap();
    session.app.world_mut().run_schedule(Update);
    session.ticks(FORWARD, 1);
    assert!(
        session.position().unwrap().z > start.z,
        "a healed player walks: {}",
        session.position().unwrap()
    );
}

#[test]
fn a_player_without_health_walks() {
    let mut session = logged_in(DVec3::new(8.5, FLOOR_TOP, 2.5), GameMode::Survival).unwrap();
    session.ticks(MovementInput::EMPTY, 3);
    session
        .app
        .world_mut()
        .entity_mut(session.player)
        .remove::<Health>();
    let start = session.position().unwrap();
    session.ticks(FORWARD, 1);
    assert!(
        session.position().unwrap().z > start.z,
        "{} > {}",
        session.position().unwrap().z,
        start.z
    );
}

#[test]
fn a_flying_creative_player_holds_its_height_where_a_survival_player_falls() {
    let above = DVec3::new(8.5, FLOOR_TOP + 4.0, 8.5);
    let mut creative = logged_in(above, GameMode::Creative).unwrap();
    creative
        .receive(ClientboundPlayerAbilities {
            invulnerable: true,
            flying: true,
            may_fly: true,
            instant_build: true,
            flying_speed: 0.05_f32,
            walking_speed: 0.1_f32,
        })
        .unwrap();
    creative.ticks(MovementInput::EMPTY, 10);
    assert_eq!(creative.position().unwrap(), above);
    assert!(creative.component::<LocalMotion>().unwrap().0.flight0);

    let mut survival = logged_in(above, GameMode::Survival).unwrap();
    survival.ticks(MovementInput::EMPTY, 10);
    assert!(
        survival.position().unwrap().y < above.y,
        "{}",
        survival.position().unwrap()
    );
    assert!(!survival.component::<LocalMotion>().unwrap().0.flight0);
}

mod wire {
    use super::*;
    use mcrs_minecraft_client_fixtures::Server;
    use mcrs_minecraft_client_player::{LastSentMovement, LocalPlayerAvatar, PreviousPosition};
    use mcrs_minecraft_client_session_fixtures::{Joined, joined, take_column};
    use mcrs_minecraft_core::{Look, RelativeFlags};
    use mcrs_minecraft_engine_entity::Rotation;
    use mcrs_minecraft_entity_visual::Living;
    use mcrs_minecraft_pose::Pose;
    use mcrs_minecraft_protocol::Packet;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundGameEvent, ClientboundPlayerPosition,
    };
    use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
    use mcrs_minecraft_protocol_serverbound::serverbound::{
        ServerboundAcceptTeleportation, ServerboundClientTickEnd, ServerboundMovePlayerPos,
        ServerboundMovePlayerPosRot, ServerboundPlayerAbilities, ServerboundPlayerInput,
        ServerboundPlayerLoaded,
    };
    use mcrs_voxel::ColumnPos;

    const LEVEL_CHUNKS_LOAD_START: ClientboundGameEvent = ClientboundGameEvent {
        game_event: GameEventKind::LevelChunksLoadStart,
    };

    #[derive(Debug, PartialEq)]
    struct SentFrame {
        tick_end: u8,
        id: i32,
        body: Vec<u8>,
    }

    fn frames_before_tick_ends(
        server: &mut Server,
        tick_ends: u8,
        ids: &[i32],
    ) -> Option<Vec<SentFrame>> {
        let mut sent = Vec::new();
        let mut tick_end = 0;
        while tick_end < tick_ends {
            let frame = server.next_frame().ok()?;
            if frame.id == ServerboundClientTickEnd::ID {
                tick_end += 1;
            } else if ids.contains(&frame.id) {
                sent.push(SentFrame {
                    tick_end,
                    id: frame.id,
                    body: frame.body.to_vec(),
                });
            }
        }
        Some(sent)
    }

    #[test]
    fn a_player_whose_death_ended_sends_only_the_ends_of_the_ticks() {
        for (death_time, moves) in [(19, 3), (20, 0)] {
            let above = DVec3::new(8.5, FLOOR_TOP + 10.0, 2.5);
            let session = session(above);
            let player = session.player;
            let Joined {
                mut app,
                mut server,
                connection,
            } = joined(session.app).unwrap();
            receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
            receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
            app.world_mut().run_schedule(FixedUpdate);
            app.world_mut()
                .get_mut::<LastSentMovement>(player)
                .unwrap()
                .place(DVec3::ZERO, Rotation::default());
            app.world_mut().spawn((
                LocalPlayerAvatar,
                Living {
                    death_time,
                    ..Living::default()
                },
            ));
            let before = app
                .world()
                .get::<PhysicsTransform>(player)
                .unwrap()
                .translation;
            app.insert_resource(MovementInput {
                shift: true,
                ..MovementInput::EMPTY
            });
            for _ in 0..3 {
                app.world_mut().run_schedule(FixedUpdate);
            }
            app.update();
            let after = app
                .world()
                .get::<PhysicsTransform>(player)
                .unwrap()
                .translation;
            assert_eq!(before != after, moves > 0, "death time {death_time}");
            let sent = frames_before_tick_ends(
                &mut server,
                4,
                &[
                    ServerboundMovePlayerPos::ID,
                    ServerboundMovePlayerPosRot::ID,
                    ServerboundPlayerInput::ID,
                ],
            )
            .unwrap();
            let sent = sent.iter().filter(|frame| frame.tick_end > 0).count();
            assert_eq!(
                sent,
                moves + usize::from(moves > 0),
                "death time {death_time}"
            );
        }
    }

    #[test]
    fn a_held_shift_key_goes_to_the_server_once_and_crouches_the_local_player() {
        let session = session(DVec3::new(8.5, FLOOR_TOP, 2.5));
        let player = session.player;
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        app.insert_resource(MovementInput {
            shift: true,
            ..MovementInput::EMPTY
        });
        for _ in 0..3 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        app.update();
        let pose = app.world().get::<LocalMotion>(player).unwrap().0.pose;
        assert_eq!(pose, Pose::Crouching);

        assert_eq!(
            frames_before_tick_ends(&mut server, 3, &[ServerboundPlayerInput::ID]).unwrap(),
            vec![SentFrame {
                tick_end: 0,
                id: ServerboundPlayerInput::ID,
                body: vec![0x20],
            }],
            "only the first tick has a change"
        );
    }

    #[test]
    fn phy_inp_018_each_flight_that_the_player_starts_or_ends_goes_to_the_server_before_the_input()
    {
        let session = session(DVec3::new(8.5, FLOOR_TOP, 2.5));
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        receive(&mut app, connection, &login(GameMode::Creative).unwrap()).unwrap();
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        let jump = MovementInput {
            jump: true,
            ..MovementInput::EMPTY
        };
        let descend = MovementInput {
            shift: true,
            ..MovementInput::EMPTY
        };
        let mut ticks = 0;
        for input in [MovementInput::EMPTY, jump, MovementInput::EMPTY, jump]
            .into_iter()
            .chain(std::iter::repeat_n(descend, 20))
        {
            app.insert_resource(input);
            app.world_mut().run_schedule(FixedUpdate);
            ticks += 1;
        }
        app.update();

        let sent = frames_before_tick_ends(
            &mut server,
            ticks,
            &[ServerboundPlayerAbilities::ID, ServerboundPlayerInput::ID],
        )
        .unwrap();
        let abilities: Vec<&SentFrame> = sent
            .iter()
            .filter(|frame| frame.id == ServerboundPlayerAbilities::ID)
            .collect();
        assert_eq!(
            abilities
                .iter()
                .map(|frame| &frame.body[..])
                .collect::<Vec<_>>(),
            [[2_u8], [0]],
            "one packet for the start and one for the landing: {sent:?}"
        );
        assert_eq!(
            abilities[0].tick_end, 3,
            "the second press starts the flight"
        );
        let in_takeoff: Vec<i32> = sent
            .iter()
            .filter(|frame| frame.tick_end == 3)
            .map(|frame| frame.id)
            .collect();
        assert_eq!(
            in_takeoff,
            [ServerboundPlayerAbilities::ID, ServerboundPlayerInput::ID],
            "MVC-PKT-010"
        );
    }

    #[test]
    fn phy_inp_018_a_flight_that_starts_and_ends_in_one_tick_goes_to_the_server() {
        let session = session(DVec3::new(8.5, FLOOR_TOP, 2.5));
        let player = session.player;
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        receive(&mut app, connection, &login(GameMode::Creative).unwrap()).unwrap();
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        app.world_mut().run_schedule(FixedUpdate);
        let mut motion = app.world_mut().get_mut::<LocalMotion>(player).unwrap();
        motion.0.body.position.y = FLOOR_TOP + 0.3;
        motion.0.body.velocity.y = -1.0;
        motion.0.body.flags.on_ground = false;
        motion.0.jump0 = false;
        motion.0.jump_timer = 5;
        app.insert_resource(MovementInput {
            jump: true,
            ..MovementInput::EMPTY
        });
        app.world_mut().run_schedule(FixedUpdate);
        app.update();

        assert!(!app.world().get::<LocalMotion>(player).unwrap().0.flight0);
        assert_eq!(
            frames_before_tick_ends(&mut server, 2, &[ServerboundPlayerAbilities::ID]).unwrap(),
            [[2_u8], [0]].map(|body| SentFrame {
                tick_end: 1,
                id: ServerboundPlayerAbilities::ID,
                body: body.to_vec(),
            })
        );
    }

    #[test]
    fn a_shift_key_held_through_the_load_goes_out_after_player_loaded() {
        let session = session(DVec3::new(8.5, FLOOR_TOP, 2.5));
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        let spawn_column = ColumnPos::new(0, 0);
        let column = take_column(&mut app, spawn_column).unwrap();
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        app.insert_resource(MovementInput {
            shift: true,
            ..MovementInput::EMPTY
        });
        app.world_mut().run_schedule(FixedUpdate);
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut()
            .resource_mut::<ColumnStore>()
            .insert(spawn_column, column);
        app.world_mut().run_schedule(FixedUpdate);
        app.update();

        assert_eq!(
            frames_before_tick_ends(
                &mut server,
                3,
                &[ServerboundPlayerLoaded::ID, ServerboundPlayerInput::ID],
            )
            .unwrap(),
            vec![
                SentFrame {
                    tick_end: 2,
                    id: ServerboundPlayerLoaded::ID,
                    body: Vec::new(),
                },
                SentFrame {
                    tick_end: 2,
                    id: ServerboundPlayerInput::ID,
                    body: vec![0x20],
                },
            ],
            "the load ends in the tick in which the spawn column arrives"
        );
    }

    #[test]
    fn the_player_stays_in_place_until_its_column_arrives_and_then_stands_on_it() {
        let start = DVec3::new(8.5, FLOOR_TOP, 2.5);
        let session = session(start);
        let player = session.player;
        let Joined {
            mut app,
            server: _server,
            connection,
        } = joined(session.app).unwrap();
        let spawn_column = ColumnPos::new(0, 0);
        let column = take_column(&mut app, spawn_column).unwrap();
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        for _ in 0..5 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let position = |app: &App| {
            app.world()
                .get::<PhysicsTransform>(player)
                .unwrap()
                .translation
        };
        assert_eq!(position(&app), start, "the player waits for its column");

        app.world_mut()
            .resource_mut::<ColumnStore>()
            .insert(spawn_column, column);
        for _ in 0..3 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        assert_eq!(position(&app), start, "the player stands on the floor");
        assert!(
            app.world()
                .get::<LocalMotion>(player)
                .unwrap()
                .0
                .body
                .flags
                .on_ground
        );
    }

    #[test]
    fn a_dropped_player_lands_and_its_move_packet_carries_the_ground_flag() {
        let session = session(DVec3::ZERO);
        let player = session.player;
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        receive(
            &mut app,
            connection,
            &ClientboundPlayerPosition {
                teleport_id: VarInt(1),
                position: DVec3::new(8.5, FLOOR_TOP + 1.0, 8.5),
                velocity: DVec3::ZERO,
                look: Look {
                    yaw: 0.0,
                    pitch: 0.0,
                },
                flags: RelativeFlags::default(),
            },
        )
        .unwrap();
        app.update();
        let mut ticks = 0;
        while ticks < 40 {
            app.world_mut().run_schedule(FixedUpdate);
            ticks += 1;
            let motion = app.world().get::<LocalMotion>(player).unwrap().0;
            if motion.body.flags.on_ground {
                break;
            }
        }
        app.update();
        let landed_at = app.world().get::<PhysicsTransform>(player).unwrap();
        assert_eq!(landed_at.translation.y, FLOOR_TOP, "the player lands");

        let mut ground_flags = Vec::new();
        let mut tick_ends = 0;
        while tick_ends < ticks {
            let frame = server.next_frame().unwrap();
            if frame.id == ServerboundMovePlayerPos::ID {
                let flags = *frame.body.last().unwrap();
                ground_flags.push(flags & 0x01 != 0);
            } else if frame.id == ServerboundClientTickEnd::ID {
                tick_ends += 1;
            }
        }
        let (landed, falling) = ground_flags.split_last().expect("the player moves");
        assert!(*landed, "the landing move has the ground flag");
        assert!(!falling.is_empty() && falling.iter().all(|ground| !ground));
    }

    #[test]
    fn a_teleport_lands_and_is_accepted_in_a_frame_without_a_world_tick() {
        let session = session(DVec3::ZERO);
        let player = session.player;
        let Joined {
            mut app,
            mut server,
            connection,
        } = joined(session.app).unwrap();
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        let target = DVec3::new(8.5, FLOOR_TOP + 1.0, 8.5);
        receive(
            &mut app,
            connection,
            &ClientboundPlayerPosition {
                teleport_id: VarInt(7),
                position: target,
                velocity: DVec3::ZERO,
                look: Look {
                    yaw: 0.0,
                    pitch: 0.0,
                },
                flags: RelativeFlags::default(),
            },
        )
        .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .get::<PhysicsTransform>(player)
                .unwrap()
                .translation,
            target,
            "the teleport lands in the frame of its packet"
        );
        assert_eq!(
            **app.world().get::<PreviousPosition>(player).unwrap(),
            target,
            "the frame draws the player at the teleport target"
        );
        let accepted = (0..16)
            .map(|_| server.next_frame().unwrap())
            .find(|frame| frame.id == ServerboundAcceptTeleportation::ID)
            .expect("the client accepts the teleport");
        assert_eq!(accepted.body.first(), Some(&7), "the accepted teleport id");
    }

    #[test]
    fn the_previous_position_is_the_teleport_target_and_then_the_start_of_each_tick() {
        let session = session(DVec3::ZERO);
        let player = session.player;
        let Joined {
            mut app,
            server: _server,
            connection,
        } = joined(session.app).unwrap();
        let spawn_column = ColumnPos::new(0, 0);
        let column = take_column(&mut app, spawn_column).unwrap();
        let target = DVec3::new(8.5, FLOOR_TOP + 1.0, 8.5);
        receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
        receive(&mut app, connection, &LEVEL_CHUNKS_LOAD_START).unwrap();
        receive(
            &mut app,
            connection,
            &ClientboundPlayerPosition {
                teleport_id: VarInt(1),
                position: target,
                velocity: DVec3::ZERO,
                look: Look {
                    yaw: 30.0,
                    pitch: 10.0,
                },
                flags: RelativeFlags::default(),
            },
        )
        .unwrap();
        let positions = |app: &App| {
            let world = app.world();
            (
                world.get::<PhysicsTransform>(player).unwrap().translation,
                **world.get::<PreviousPosition>(player).unwrap(),
            )
        };

        app.update();
        app.world_mut().run_schedule(FixedUpdate);
        let (current, previous) = positions(&app);
        assert_eq!(current, target, "the teleport lands");
        assert_eq!(previous, current, "a teleport while loading leaves no gap");

        app.world_mut()
            .resource_mut::<ColumnStore>()
            .insert(spawn_column, column);
        let mut start = current;
        for _ in 0..3 {
            app.world_mut().run_schedule(FixedUpdate);
            let (current, previous) = positions(&app);
            assert_eq!(previous, start, "the previous position is the tick start");
            start = current;
        }
        assert!(start.y < target.y, "the player falls");
    }
}
