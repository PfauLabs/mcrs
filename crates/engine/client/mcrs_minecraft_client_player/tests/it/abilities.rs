use crate::support::session;
use bevy::math::DVec3;
use mcrs_minecraft_client_player::LocalMotion;
use mcrs_minecraft_client_session_fixtures::{login, spawn_info};
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode};
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundGameEvent, ClientboundPlayerAbilities, ClientboundRespawn,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;

fn change(mode: GameMode) -> ClientboundGameEvent {
    ClientboundGameEvent {
        game_event: GameEventKind::ChangeGameMode(mode),
    }
}

enum Step {
    Login(GameMode),
    Respawn(GameMode),
    Change(GameMode),
    Packet(ClientboundPlayerAbilities),
}

const SURVIVAL: Abilities = Abilities {
    invulnerable: false,
    may_fly: false,
    instant_build: false,
    may_build: true,
};
const FAST: AbilitySpeeds = AbilitySpeeds {
    flying: 0.1,
    walking: 0.2,
};
const CREATIVE: Abilities = Abilities {
    invulnerable: true,
    may_fly: true,
    instant_build: true,
    ..SURVIVAL
};
const ADVENTURE: Abilities = Abilities {
    may_build: false,
    ..SURVIVAL
};
const SPECTATOR: Abilities = Abilities {
    invulnerable: true,
    may_fly: true,
    may_build: false,
    ..SURVIVAL
};

struct Row {
    step: Step,
    abilities: Abilities,
    speeds: AbilitySpeeds,
    flight0: bool,
}

fn rows() -> [Row; 12] {
    let flying_creative = ClientboundPlayerAbilities {
        invulnerable: true,
        flying: true,
        may_fly: true,
        instant_build: true,
        flying_speed: 0.1_f32,
        walking_speed: 0.2_f32,
    };
    [
        Row {
            step: Step::Login(GameMode::Survival),
            abilities: SURVIVAL,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Login(GameMode::Creative),
            abilities: CREATIVE,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Change(GameMode::Survival),
            abilities: SURVIVAL,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Change(GameMode::Creative),
            abilities: CREATIVE,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Change(GameMode::Spectator),
            abilities: SPECTATOR,
            speeds: AbilitySpeeds::default(),
            flight0: true,
        },
        Row {
            step: Step::Change(GameMode::Creative),
            abilities: CREATIVE,
            speeds: AbilitySpeeds::default(),
            flight0: true,
        },
        Row {
            step: Step::Change(GameMode::Survival),
            abilities: SURVIVAL,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Change(GameMode::Adventure),
            abilities: ADVENTURE,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Packet(flying_creative),
            abilities: Abilities {
                may_build: false,
                ..CREATIVE
            },
            speeds: FAST,
            flight0: true,
        },
        Row {
            step: Step::Change(GameMode::Creative),
            abilities: CREATIVE,
            speeds: FAST,
            flight0: true,
        },
        Row {
            step: Step::Respawn(GameMode::Creative),
            abilities: CREATIVE,
            speeds: AbilitySpeeds::default(),
            flight0: false,
        },
        Row {
            step: Step::Respawn(GameMode::Spectator),
            abilities: SPECTATOR,
            speeds: AbilitySpeeds::default(),
            flight0: true,
        },
    ]
}

#[test]
fn login_and_mode_changes_set_abilities_and_flight_state() {
    let rows = rows();

    let mut session = session(DVec3::new(8.5, 16.0, 8.5));
    session.receive(change(GameMode::Creative)).unwrap();
    assert_eq!(session.app.world().get::<Abilities>(session.player), None);

    for (index, row) in rows.into_iter().enumerate() {
        match row.step {
            Step::Login(mode) => session.receive(login(mode).unwrap()).unwrap(),
            Step::Respawn(mode) => session
                .receive(ClientboundRespawn {
                    player_spawn_info: spawn_info(mode).unwrap(),
                    data_to_keep: KeptPlayerData::new(),
                })
                .unwrap(),
            Step::Change(mode) => session.receive(change(mode)).unwrap(),
            Step::Packet(packet) => session.receive(packet).unwrap(),
        }
        assert_eq!(
            session.app.world().get::<Abilities>(session.player),
            Some(&row.abilities),
            "step {index}"
        );
        assert_eq!(
            session.app.world().get::<AbilitySpeeds>(session.player),
            Some(&row.speeds),
            "step {index}"
        );
        assert_eq!(
            session.component::<LocalMotion>().unwrap().flight0,
            row.flight0,
            "step {index}"
        );
    }
}
