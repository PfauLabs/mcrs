use crate::support::session;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::AttributeModifier;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_local_player::set_motion_inputs;
use mcrs_minecraft_client_player::{LocalMotion, MovementInput, PlayerLoad, Sprint};
use mcrs_minecraft_client_session_fixtures::{
    FLOOR_TOP, OWN_PLAYER, TestSession, login, spawn_info,
};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::AttributeSnapshot;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode};
use mcrs_minecraft_motion_state::{FallDistance, MotionAttributes, OnGround, Velocity};
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerAbilities, ClientboundRespawn, ClientboundUpdateAttributes,
};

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

fn movement_speed(base: f64, sprinting: bool) -> AttributeSnapshot<'static> {
    AttributeSnapshot {
        attribute: Attribute::MovementSpeed.into(),
        base,
        modifiers: if sprinting {
            vec![SPRINT_MODIFIER]
        } else {
            Vec::new()
        },
    }
}

fn entry(attribute: Attribute, base: f64) -> AttributeSnapshot<'static> {
    AttributeSnapshot {
        attribute: attribute.into(),
        base,
        modifiers: Vec::new(),
    }
}

fn after_two_ticks(
    input: MovementInput,
    entries: &[AttributeSnapshot<'static>],
    abilities: Option<ClientboundPlayerAbilities>,
    respawn: Option<ClientboundRespawn>,
) -> Option<PlayerState> {
    let mut session = session(DVec3::new(8.5, FLOOR_TOP + 4.0, 8.5));
    session.receive(login(GameMode::Survival).ok()?).ok()?;
    session.insert(PlayerLoad::Loaded);
    session.ticks(input, 1);
    session
        .receive(ClientboundUpdateAttributes {
            entity_id: VarInt(OWN_PLAYER),
            attributes: entries.to_vec(),
        })
        .ok()?;
    if let Some(abilities) = abilities {
        session.receive(abilities).ok()?;
    }
    if let Some(respawn) = respawn {
        session.receive(respawn).ok()?;
        session.insert(PlayerLoad::Loaded);
    }
    session.app.world_mut().run_schedule(Update);
    session.ticks(input, 1);
    let mut state = session.component::<LocalMotion>()?.state(
        DVec3::ZERO,
        Velocity::default(),
        OnGround::default(),
        FallDistance::default(),
    );
    set_motion_inputs(
        &mut state,
        session.component::<Attributes>()?,
        *session.component::<Sprint>()?,
        session.component::<Abilities>()?,
        session.component::<AbilitySpeeds>()?,
    );
    Some(state)
}

struct Case {
    name: &'static str,
    input: MovementInput,
    entries: Vec<AttributeSnapshot<'static>>,
    abilities: Option<ClientboundPlayerAbilities>,
    respawn: Option<ClientboundRespawn>,
    attributes: MotionAttributes,
    walking_speed: f64,
    sprint_speed: f64,
    may_fly: bool,
    flight_speed: f32,
    flight0: bool,
}

fn cases() -> Option<[Case; 6]> {
    let walking = f64::from(0.1_f32);
    let with_sprint = |speed: f64| speed * (1.0 + f64::from(0.3_f32));
    let sprinting = MovementInput {
        forward: true,
        sprint: true,
        ..MovementInput::EMPTY
    };
    let base = || Case {
        name: "a new player",
        input: MovementInput::EMPTY,
        entries: Vec::new(),
        abilities: None,
        respawn: None,
        attributes: MotionAttributes::default(),
        walking_speed: walking,
        sprint_speed: with_sprint(walking),
        may_fly: false,
        flight_speed: 0.05_f32,
        flight0: false,
    };
    Some([
        Case {
            name: "an entry drops the modifier of a sprinting player",
            input: sprinting,
            entries: vec![movement_speed(walking, false)],
            sprint_speed: walking,
            ..base()
        },
        Case {
            name: "an entry gives the modifier to a player that does not sprint",
            entries: vec![movement_speed(walking, true)],
            walking_speed: with_sprint(walking),
            sprint_speed: with_sprint(walking),
            ..base()
        },
        Case {
            name: "the sprint speed of a player that does not sprint replaces a sprint modifier \
                   of another amount",
            entries: vec![AttributeSnapshot {
                modifiers: vec![AttributeModifier {
                    amount: 0.5,
                    ..SPRINT_MODIFIER
                }],
                ..movement_speed(walking, false)
            }],
            walking_speed: walking * 1.5,
            sprint_speed: with_sprint(walking),
            ..base()
        },
        Case {
            name: "gravity and step height",
            entries: vec![
                entry(Attribute::Gravity, 0.05),
                entry(Attribute::StepHeight, 1.0),
            ],
            attributes: MotionAttributes {
                gravity: 0.05,
                step_height: 1.0,
                ..MotionAttributes::default()
            },
            ..base()
        },
        Case {
            name: "player_abilities",
            abilities: Some(ClientboundPlayerAbilities {
                invulnerable: true,
                flying: true,
                may_fly: true,
                instant_build: true,
                flying_speed: 0.1_f32,
                walking_speed: 0.2_f32,
            }),
            may_fly: true,
            flight_speed: 0.1_f32,
            flight0: true,
            ..base()
        },
        Case {
            name: "a base of 0.2 before a respawn",
            entries: vec![movement_speed(0.2, false)],
            respawn: Some(ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Survival).ok()?,
                data_to_keep: KeptPlayerData::new(),
            }),
            walking_speed: 0.2,
            sprint_speed: with_sprint(0.2),
            ..base()
        },
    ])
}

#[test]
fn attribute_entries_the_sprint_state_and_abilities_reach_the_kernel_state() {
    for case in cases().unwrap() {
        let state =
            after_two_ticks(case.input, &case.entries, case.abilities, case.respawn).unwrap();
        let name = case.name;
        assert_eq!(state.attributes, case.attributes, "{name}");
        assert_eq!(
            state.walking_speed.0.to_bits(),
            case.walking_speed.to_bits(),
            "{name}"
        );
        assert_eq!(
            state.sprint_speed.0.to_bits(),
            case.sprint_speed.to_bits(),
            "{name}"
        );
        assert_eq!(
            (state.may_fly, state.flight_speed.to_bits(), state.flight0),
            (case.may_fly, case.flight_speed.to_bits(), case.flight0),
            "{name}"
        );
    }
}
