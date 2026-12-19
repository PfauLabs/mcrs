use bevy::math::DVec3;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundRespawn, ClientboundSetEntityData, ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};

use crate::support::session;
use mcrs_minecraft_client_player::{FoodLevel, HealthHurtCooldown};
use mcrs_minecraft_client_session_fixtures::{OWN_PLAYER, TestSession, spawn_info};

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
        .get::<HealthHurtCooldown>(session.player)
        .unwrap()
        .ticks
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

#[test]
fn the_health_and_absorption_indices_and_damage_event_update_own_player() {
    let mut session = session(DVec3::ZERO);
    let data = |entity_id: i32, entries: Vec<MetadataEntry<'static>>| ClientboundSetEntityData {
        entity_id: VarInt(entity_id),
        metadata: Metadata(entries),
    };
    let entry = |index: u8, value: f32| MetadataEntry {
        index,
        value: MetaDataValue::Float(value),
    };

    receive(
        &mut session,
        data(OWN_PLAYER + 1, vec![entry(9, 4.0), entry(17, 6.0)]),
    );
    assert_eq!(self::health(&session).health, 20.0, "another entity");
    assert_eq!(self::health(&session).absorption, 0.0, "another entity");

    receive(
        &mut session,
        data(OWN_PLAYER, vec![entry(9, 12.0), entry(17, 4.0)]),
    );
    assert_eq!(self::health(&session).health, 12.0);
    assert_eq!(self::health(&session).absorption, 4.0);
    assert_eq!(hurt_cooldown(&session), 0);

    receive(
        &mut session,
        ClientboundDamageEvent {
            entity_id: VarInt(OWN_PLAYER),
            damage_type: VarInt(0),
            cause_entity_id: VarInt(0),
            direct_entity_id: VarInt(0),
            source_position: Some(DVec3::ZERO),
        },
    );
    assert_eq!(hurt_cooldown(&session), 20);

    receive(&mut session, data(OWN_PLAYER, vec![entry(9, 0.0)]));
    assert_eq!(self::health(&session).health, 0.0);
    assert_eq!(death_time(&session), Some(0));
    assert_eq!(hurt_cooldown(&session), 20);
}

#[test]
fn a_respawn_resets_the_health_and_the_food_unless_it_keeps_the_entity_data() {
    for (data_to_keep, expected) in [
        (0x00, (20.0, 0.0, 20, 0)),
        (
            ClientboundRespawn::KEEP_ATTRIBUTE_MODIFIERS,
            (20.0, 0.0, 20, 0),
        ),
        (
            ClientboundRespawn::KEEP_ATTRIBUTE_MODIFIERS | ClientboundRespawn::KEEP_ENTITY_DATA,
            (6.0, 4.0, 3, 0),
        ),
    ] {
        let mut session = session(DVec3::ZERO);
        receive(&mut session, set_health(20.0, 20, 5.0));
        receive(&mut session, set_health(6.0, 3, 0.5));
        receive(
            &mut session,
            ClientboundSetEntityData {
                entity_id: VarInt(OWN_PLAYER),
                metadata: Metadata(vec![MetadataEntry {
                    index: 17,
                    value: MetaDataValue::Float(4.0),
                }]),
            },
        );
        assert_eq!(hurt_cooldown(&session), 20);
        receive(
            &mut session,
            ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                data_to_keep,
            },
        );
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
            "data to keep {data_to_keep:#04x}"
        );
    }
}
