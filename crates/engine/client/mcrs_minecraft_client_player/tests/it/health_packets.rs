use bevy::math::DVec3;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetEntityData, ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};

use crate::support::session;
use mcrs_minecraft_client_player::FoodLevel;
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
    assert_eq!(
        session.app.world().get::<FoodLevel>(session.player),
        Some(&FoodLevel {
            food: 18,
            saturation: 2.5,
        })
    );
}

#[test]
fn the_health_index_of_the_own_player_sets_its_health() {
    let mut session = session(DVec3::ZERO);
    let health = |entity_id: i32, health: f32| ClientboundSetEntityData {
        entity_id: VarInt(entity_id),
        metadata: Metadata(vec![MetadataEntry {
            index: 9,
            value: MetaDataValue::Float(health),
        }]),
    };

    receive(&mut session, health(OWN_PLAYER + 1, 4.0));
    assert_eq!(self::health(&session).health, 20.0, "another entity");

    receive(&mut session, health(OWN_PLAYER, 0.0));
    assert_eq!(self::health(&session).health, 0.0);
    assert_eq!(death_time(&session), Some(0));
}

#[test]
fn a_respawn_resets_the_health_and_the_food_unless_it_keeps_the_entity_data() {
    for (data_to_keep, expected) in [
        (0x00, (20.0, 20)),
        (ClientboundRespawn::KEEP_ATTRIBUTE_MODIFIERS, (20.0, 20)),
        (
            ClientboundRespawn::KEEP_ATTRIBUTE_MODIFIERS | ClientboundRespawn::KEEP_ENTITY_DATA,
            (6.0, 3),
        ),
    ] {
        let mut session = session(DVec3::ZERO);
        receive(&mut session, set_health(6.0, 3, 0.5));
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
        assert_eq!(
            (health(&session).health, food.food),
            expected,
            "data to keep {data_to_keep:#04x}"
        );
    }
}
