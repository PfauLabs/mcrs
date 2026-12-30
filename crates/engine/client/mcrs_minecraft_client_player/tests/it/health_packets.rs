use bevy::app::FixedUpdate;
use bevy::math::DVec3;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_health::{Dying, Health, HurtTimers};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_environment_damage::Air;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundLogin, ClientboundRespawn, ClientboundSetEntityData,
    ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{AIR_SUPPLY, HEALTH, PLAYER_ABSORPTION};

use crate::support::session;
use mcrs_minecraft_client_player::FoodLevel;
use mcrs_minecraft_client_session_fixtures::{OWN_PLAYER, TestSession, login, spawn_info};

fn set_health(health: f32, food: i32, saturation: f32) -> ClientboundSetHealth {
    ClientboundSetHealth {
        health,
        food: VarInt(food),
        saturation,
    }
}

fn health(session: &TestSession) -> HealthState {
    *session
        .app
        .world()
        .get::<Health>(session.player)
        .unwrap()
        .state()
}

fn death_time(session: &TestSession) -> Option<u8> {
    let dying = session.app.world().get::<Dying>(session.player);
    dying.map(|dying| dying.state().death_time)
}

fn hurt_cooldown(session: &TestSession) -> u8 {
    session
        .app
        .world()
        .get::<HurtTimers>(session.player)
        .unwrap()
        .state()
        .damage_cooldown
}

fn receive<P: Packet + Encode>(session: &mut TestSession, packet: P) {
    session.receive(packet).unwrap();
    session.app.update();
}

#[test]
fn set_health_writes_the_health_and_the_food_level_of_the_own_player() {
    let mut session = session(DVec3::ZERO);

    receive(&mut session, set_health(0.0, 3, 0.5));
    assert_eq!(health(&session).health, 0.0);
    assert_eq!(death_time(&session), Some(0));
    assert_eq!(hurt_cooldown(&session), 0);
    assert_eq!(
        session.app.world().get::<FoodLevel>(session.player),
        Some(&FoodLevel {
            food: 3,
            saturation: 0.5,
        })
    );

    receive(&mut session, set_health(20.0, 18, 2.5));
    assert_eq!(health(&session).health, 20.0);
    assert_eq!(death_time(&session), None);
    assert_eq!(hurt_cooldown(&session), 10);
    assert_eq!(
        session.app.world().get::<FoodLevel>(session.player),
        Some(&FoodLevel {
            food: 18,
            saturation: 2.5,
        })
    );
}

#[derive(Clone, Copy)]
enum Step {
    Health(&'static [f32]),
    Data(i32, &'static [(u8, f32)]),
    Damage(i32),
    Ticks(u8),
    Respawn,
}

fn apply(session: &mut TestSession, step: Step) {
    match step {
        Step::Health(values) => {
            for &value in values {
                session.receive(set_health(value, 20, 5.0)).unwrap();
            }
        }
        Step::Data(entity_id, entries) => session
            .receive(ClientboundSetEntityData {
                entity_id: VarInt(entity_id),
                metadata: Metadata(
                    entries
                        .iter()
                        .map(|&(index, value)| MetadataEntry {
                            index,
                            value: MetaDataValue::Float(value),
                        })
                        .collect(),
                ),
            })
            .unwrap(),
        Step::Damage(entity_id) => session
            .receive(ClientboundDamageEvent {
                entity_id: VarInt(entity_id),
                damage_type: VarInt(0),
                cause_entity_id: VarInt(0),
                direct_entity_id: VarInt(0),
                source_position: Some(DVec3::ZERO),
            })
            .unwrap(),
        Step::Ticks(count) => {
            for _ in 0..count {
                session.app.world_mut().run_schedule(FixedUpdate);
            }
        }
        Step::Respawn => session
            .receive(ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                data_to_keep: KeptPlayerData::new(),
            })
            .unwrap(),
    }
    session.app.update();
}

#[test]
fn chh_src_001_003_and_chh_blk_001_the_packets_write_health_absorption_and_hurt_cooldown() {
    let other = OWN_PLAYER + 1;
    let rows = [
        (
            Step::Health(&[15.0]),
            (15.0, 0.0, 0),
            "the first packet keeps K",
        ),
        (
            Step::Health(&[15.0]),
            (15.0, 0.0, 0),
            "the same health keeps K",
        ),
        (Step::Health(&[12.0]), (12.0, 0.0, 20), "a loss"),
        (Step::Health(&[18.0]), (18.0, 0.0, 10), "a gain"),
        (
            Step::Health(&[10.0, 16.0]),
            (16.0, 0.0, 10),
            "two packets in one frame",
        ),
        (
            Step::Data(other, &[(HEALTH, 4.0), (PLAYER_ABSORPTION, 6.0)]),
            (16.0, 0.0, 10),
            "another entity",
        ),
        (
            Step::Data(
                OWN_PLAYER,
                &[(HEALTH, 1.0), (HEALTH, 12.0), (PLAYER_ABSORPTION, 4.0)],
            ),
            (12.0, 4.0, 20),
            "the last entry of an index",
        ),
        (
            Step::Data(OWN_PLAYER, &[(HEALTH, 14.0)]),
            (14.0, 4.0, 10),
            "a gain by the index",
        ),
        (
            Step::Damage(other),
            (14.0, 4.0, 10),
            "a damage event of another entity",
        ),
        (
            Step::Ticks(3),
            (14.0, 4.0, 7),
            "the count of the client ticks",
        ),
        (Step::Damage(OWN_PLAYER), (14.0, 4.0, 20), "a damage event"),
        (Step::Ticks(25), (14.0, 4.0, 0), "the count stops at 0"),
        (Step::Damage(OWN_PLAYER), (14.0, 4.0, 20), "a damage event"),
        (Step::Respawn, (20.0, 0.0, 0), "a respawn"),
        (
            Step::Health(&[10.0]),
            (10.0, 0.0, 0),
            "the first packet after a respawn",
        ),
        (
            Step::Data(OWN_PLAYER, &[(HEALTH, 0.0)]),
            (0.0, 0.0, 20),
            "a loss to 0",
        ),
    ];
    let mut session = session(DVec3::ZERO);
    for (step, expected, name) in rows {
        apply(&mut session, step);
        let state = health(&session);
        assert_eq!(
            (state.health, state.absorption, hurt_cooldown(&session)),
            expected,
            "{name}"
        );
    }
    assert_eq!(death_time(&session), Some(0));
}

#[test]
fn the_own_player_holds_the_air_supply_of_the_last_entry_until_a_respawn() {
    let mut session = session(DVec3::ZERO);
    let air = |ticks| MetadataEntry {
        index: AIR_SUPPLY,
        value: MetaDataValue::VarInt(VarInt(ticks)),
    };
    receive(
        &mut session,
        ClientboundSetEntityData {
            entity_id: VarInt(OWN_PLAYER),
            metadata: Metadata([air(120), air(-19)].into_iter().collect()),
        },
    );
    let held = |session: &TestSession| *session.app.world().get::<Air>(session.player).unwrap();
    assert_eq!(held(&session), Air::new(-19));

    apply(&mut session, Step::Respawn);
    assert_eq!(held(&session), Air::default());
}

#[derive(Clone, Copy, Debug)]
enum Renewal {
    Respawn(KeptPlayerData),
    Login,
    UndecodableLogin,
}

#[test]
fn a_login_or_a_respawn_resets_the_health_and_the_food_unless_it_keeps_the_entity_data() {
    for (renewal, expected) in [
        (Renewal::Respawn(KeptPlayerData::new()), (20.0, 0.0, 20, 0)),
        (
            Renewal::Respawn(KeptPlayerData::new().with_attribute_modifiers(true)),
            (20.0, 0.0, 20, 0),
        ),
        (
            Renewal::Respawn(
                KeptPlayerData::new()
                    .with_attribute_modifiers(true)
                    .with_entity_data(true),
            ),
            (6.0, 4.0, 20, 0),
        ),
        (Renewal::Login, (20.0, 0.0, 20, 0)),
        (Renewal::UndecodableLogin, (6.0, 4.0, 3, 20)),
    ] {
        let mut session = session(DVec3::ZERO);
        receive(&mut session, set_health(20.0, 20, 5.0));
        receive(&mut session, set_health(6.0, 3, 0.5));
        receive(
            &mut session,
            ClientboundSetEntityData {
                entity_id: VarInt(OWN_PLAYER),
                metadata: Metadata(vec![MetadataEntry {
                    index: PLAYER_ABSORPTION,
                    value: MetaDataValue::Float(4.0),
                }]),
            },
        );
        assert_eq!(hurt_cooldown(&session), 20);
        match renewal {
            Renewal::Respawn(data_to_keep) => receive(
                &mut session,
                ClientboundRespawn {
                    player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                    data_to_keep,
                },
            ),
            Renewal::Login => receive(&mut session, login(GameMode::Survival).unwrap()),
            Renewal::UndecodableLogin => {
                let connection = session.connection;
                session
                    .app
                    .world_mut()
                    .trigger(Received::<ClientboundLogin>::new(
                        connection,
                        vec![0xff].into(),
                    ));
                session.app.update();
            }
        }
        let food = session
            .app
            .world()
            .get::<FoodLevel>(session.player)
            .unwrap();
        let state = health(&session);
        assert_eq!(
            (
                state.health,
                state.absorption,
                food.food,
                hurt_cooldown(&session)
            ),
            expected,
            "{renewal:?}"
        );
    }
}
