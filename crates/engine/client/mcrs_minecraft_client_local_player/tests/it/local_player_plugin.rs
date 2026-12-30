use crate::support::session;
use bevy::math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_player::{MovementInput, PlayerLoad};
use mcrs_minecraft_client_session_fixtures::{FLOOR_TOP, TestSession, login, spawn_info};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundRespawn;

#[test]
fn a_held_sprint_key_sprints_again_after_a_respawn_and_a_login() {
    let sprinting = (f64::from(0.1_f32) * (1.0 + f64::from(0.3_f32))).to_bits();
    let held = MovementInput {
        forward: true,
        sprint: true,
        ..MovementInput::EMPTY
    };
    let mut session = session(DVec3::new(8.5, FLOOR_TOP, 2.5));
    let speed = |session: &TestSession| {
        session
            .app
            .world()
            .get::<Attributes>(session.player)
            .and_then(|attributes| attributes.instances().value(Attribute::MovementSpeed))
            .map(f64::to_bits)
    };

    session.receive(login(GameMode::Survival).unwrap()).unwrap();
    session.insert(PlayerLoad::Loaded);
    session.ticks(held, 1);
    assert_eq!(speed(&session), Some(sprinting));

    session
        .receive(ClientboundRespawn {
            player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
            data_to_keep: KeptPlayerData::new(),
        })
        .unwrap();
    session.insert(PlayerLoad::Loaded);
    session.ticks(held, 1);
    assert_eq!(speed(&session), Some(sprinting), "after the respawn");

    session.receive(login(GameMode::Survival).unwrap()).unwrap();
    session.insert(PlayerLoad::Loaded);
    session.ticks(held, 1);
    assert_eq!(speed(&session), Some(sprinting), "after the second login");
}
