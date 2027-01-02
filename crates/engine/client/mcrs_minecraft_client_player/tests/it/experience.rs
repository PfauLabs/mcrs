use bevy::math::DVec3;
use mcrs_minecraft_experience::Experience;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetExperience,
};
use mcrs_minecraft_wire::VarInt;

use crate::support::{receive, receive_undecodable_login, session};
use mcrs_minecraft_client_session_fixtures::{TestSession, login, spawn_info};

fn set_experience(progress: f32, level: i32, total: i32) -> ClientboundSetExperience {
    ClientboundSetExperience {
        experience_progress: progress,
        experience_level: VarInt(level),
        total_experience: VarInt(total),
    }
}

fn current(session: &TestSession) -> Experience {
    *session
        .app
        .world()
        .get::<Experience>(session.player)
        .unwrap()
}

#[test]
fn set_experience_stores_the_level_and_total_and_normalizes_the_progress() {
    let mut session = session(DVec3::ZERO);
    assert_eq!(current(&session), Experience::default());

    let cases = [
        (0.625, 12, 999, 0.625),
        (0.25, -3, 0, 0.25),
        (f32::NAN, 1, 7, 0.0),
        (f32::NEG_INFINITY, 1, 7, 0.0),
        (-0.5, 1, 7, 0.0),
        (1.5, 1, 7, 1.0),
        (f32::INFINITY, 1, 7, 1.0),
    ];
    for (received, level, total, progress) in cases {
        receive(&mut session, set_experience(received, level, total));
        assert_eq!(
            current(&session),
            Experience {
                progress,
                level,
                total,
            },
            "{received}"
        );
    }
}

#[derive(Clone, Copy, Debug)]
enum Boundary {
    Respawn(KeptPlayerData),
    Login,
    Configuration,
    UndecodableLogin,
}

#[test]
fn session_boundaries_reset_experience_even_when_keep_entity_data_is_set() {
    let populated = Experience {
        progress: 0.75,
        level: 20,
        total: 550,
    };
    let cases = [
        (
            Boundary::Respawn(KeptPlayerData::new()),
            Experience::default(),
        ),
        (
            Boundary::Respawn(KeptPlayerData::new().with_entity_data(true)),
            Experience::default(),
        ),
        (
            Boundary::Respawn(
                KeptPlayerData::new()
                    .with_attribute_modifiers(true)
                    .with_entity_data(true),
            ),
            Experience::default(),
        ),
        (Boundary::Login, Experience::default()),
        (Boundary::Configuration, Experience::default()),
        (Boundary::UndecodableLogin, populated),
    ];
    for (boundary, expected) in cases {
        let mut session = session(DVec3::ZERO);
        receive(&mut session, set_experience(0.75, 20, 550));
        assert_eq!(current(&session), populated);

        match boundary {
            Boundary::Respawn(data_to_keep) => receive(
                &mut session,
                ClientboundRespawn {
                    player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                    data_to_keep,
                },
            ),
            Boundary::Login => receive(&mut session, login(GameMode::Survival).unwrap()),
            Boundary::Configuration => {
                *session
                    .app
                    .world_mut()
                    .get_mut::<ConnectionState>(session.connection)
                    .unwrap() = ConnectionState::Configuration;
                session.app.update();
            }
            Boundary::UndecodableLogin => receive_undecodable_login(&mut session),
        }
        assert_eq!(current(&session), expected, "{boundary:?}");
    }
}
