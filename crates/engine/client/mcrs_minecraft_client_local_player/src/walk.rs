use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_attribute_key::{AttributeModifier, HomeSlot, Modifier, fold};
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_collision_query::{NoEntities, Scratch, View};
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::{AttributeInstances, Instance, InstanceModifier};
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_value::{FallFlying, SleepingPosition, SpinAttacking};
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::{
    FallDistance, FluidContact, MotionAttributes, OnGround, OrientationState,
    Transform as PhysicsTransform, Velocity,
};
use mcrs_minecraft_player_motion_state::{
    MoveRules, PlayerState, SneakingSpeed, SprintSpeed, WalkingSpeed,
};
use mcrs_minecraft_player_tick::Keys;
use mcrs_minecraft_player_tick::PlayerFacts;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAbilities;

use mcrs_minecraft_client_column_cache::{ClientBlocks, ColumnStore};
use mcrs_minecraft_client_player::{LocalMotion, MovementInput, Sprint};
use mcrs_minecraft_client_session::{ClientPhysicsTables, LocalPlayer};
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;

#[derive(Default)]
pub(crate) struct WalkBuffers {
    scratch: Scratch,
    actions: Vec<BlockAction>,
}

pub(crate) fn walk(
    input: Res<MovementInput>,
    scripted: Res<ScriptedInput>,
    columns: Res<ColumnStore>,
    tables: Res<ClientPhysicsTables>,
    mut buffers: Local<WalkBuffers>,
    player: Single<
        (
            &mut LocalMotion,
            &mut PhysicsTransform,
            &mut Velocity,
            &mut OnGround,
            &mut FallDistance,
            &mut FluidContact,
            &mut Sprint,
            Option<(&Attributes, &Abilities, &AbilitySpeeds)>,
            Option<&PlayerGameMode>,
            Option<&FallFlying>,
            Option<&SleepingPosition>,
            Option<&SpinAttacking>,
            Option<&Health>,
            Option<&MoveRules>,
        ),
        With<LocalPlayer>,
    >,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
) {
    let (
        mut motion,
        mut transform,
        mut velocity,
        mut on_ground,
        mut fall_distance,
        mut fluid,
        mut sprint,
        inputs,
        game_mode,
        fall_flying,
        sleeping,
        spinning,
        health,
        rules,
    ) = player.into_inner();
    let tables = tables.tables();
    let world = ClientBlocks::new(&*columns, tables);
    let player_input = PlayerInput {
        keys: keys(held(input.or(scripted.movement), health)),
        rotation: OrientationState::facing(transform.rotation.yaw(), transform.rotation.pitch()),
        facts: PlayerFacts {
            spectator: game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator),
            sleeping: sleeping.is_some_and(|position| position.0.is_some()),
            fall_flying: fall_flying.is_some_and(|flying| flying.0),
            spin_attack: spinning.is_some_and(|spinning| spinning.0),
            ..PlayerFacts::default()
        },
        push: DVec3::ZERO,
        rules: rules.copied().unwrap_or_default(),
    };
    let mut start = motion.state(
        transform.translation,
        *velocity,
        *on_ground,
        *fall_distance,
        *fluid,
        *sprint,
    );
    if let Some((attributes, abilities, speeds)) = inputs {
        set_motion_inputs(&mut start, attributes, abilities, speeds);
    }
    let mut next = start;
    let WalkBuffers { scratch, actions } = &mut *buffers;
    let ticked = tick_player(
        View::new(&world, &NoEntities, tables),
        Side::OwnClient,
        &start,
        &player_input,
        &mut next,
        actions,
        scratch,
    );
    actions.clear();
    if let Some(mut connection) = connection.and_then(|connection| connection.into_inner().writer())
    {
        let mut told = start.flight0;
        for flying in [ticked.flight1, next.flight0] {
            if flying != told {
                connection.write_packet(&ServerboundPlayerAbilities { flying });
                told = flying;
            }
        }
    }
    motion.set_if_neq(LocalMotion::of(&next));
    if transform.translation != next.body.position {
        transform.translation = next.body.position;
    }
    velocity.set_if_neq(Velocity(next.body.velocity));
    on_ground.set_if_neq(OnGround(next.body.flags.on_ground));
    fall_distance.set_if_neq(FallDistance(next.body.fall_distance));
    fluid.set_if_neq(next.body.fluid);
    sprint.set_if_neq(Sprint {
        active: next.sprint0,
    });
}

fn set_motion_inputs(
    state: &mut PlayerState,
    attributes: &Attributes,
    abilities: &Abilities,
    ability_speeds: &AbilitySpeeds,
) {
    let instances = attributes.instances();
    state.attributes = MotionAttributes::of(instances);
    if let (Some(current), Some(other)) = (
        instances.value(Attribute::MovementSpeed),
        movement_speed_with(instances, (!state.sprint0).then_some(SPRINT_MODIFIER)),
    ) {
        let [walking, sprinting] = if state.sprint0 {
            [other, current]
        } else {
            [current, other]
        };
        state.walking_speed = WalkingSpeed(walking);
        state.sprint_speed = SprintSpeed(sprinting);
    }
    if let Some(sneaking) = instances.value(Attribute::SneakingSpeed) {
        state.sneaking_speed = SneakingSpeed(sneaking);
    }
    state.may_fly = abilities.may_fly;
    state.flight_speed = ability_speeds.flying;
}

fn movement_speed_with(
    instances: &AttributeInstances,
    sprint_modifier: Option<AttributeModifier<'static>>,
) -> Option<f64> {
    let attribute = Attribute::MovementSpeed;
    let base = instances.base(attribute)?;
    let modifiers: &[InstanceModifier] = instances
        .set()
        .instance(attribute)
        .map_or(&[], Instance::modifiers);
    let kept = modifiers
        .iter()
        .filter(|kept| kept.id() != SPRINT_MODIFIER.id)
        .map(|kept| Modifier {
            operation: kept.operation(),
            amount: kept.amount(),
            slot: HomeSlot::from(kept.id()),
        });
    let value = fold(base, kept.chain(sprint_modifier.map(Modifier::from)));
    Some(attribute.definition().range.clamp(value))
}

fn held(input: MovementInput, health: Option<&Health>) -> MovementInput {
    if health.is_none_or(Health::has_health) {
        return input;
    }
    MovementInput {
        shift: input.shift,
        sprint: input.sprint,
        ..MovementInput::EMPTY
    }
}

fn keys(input: MovementInput) -> Keys {
    Keys {
        forward: input.forward,
        back: input.backward,
        left: input.left,
        right: input.right,
        jump: input.jump,
        shift: input.shift,
        sprint: input.sprint,
        auto_jump: false,
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::local_player_plugin::LocalPlayerPlugin;
    use mcrs_minecraft_client_player::{ClientPlayerPlugin, PlayerLoad, player_at};
    use mcrs_minecraft_client_session_fixtures::{
        FLOOR_TOP, OWN_PLAYER, TestSession, login, spawn_info, stone_floor,
    };
    use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
    use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
    use mcrs_minecraft_entity::attribute_bases;
    use mcrs_minecraft_entity_attribute::AttributeSnapshot;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundPlayerAbilities, ClientboundRespawn, ClientboundUpdateAttributes,
    };
    use mcrs_minecraft_volume::ColumnLayout;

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
        let mut session = TestSession::new(
            (ClientPlayerPlugin, LocalPlayerPlugin, ClientWorldPlugin),
            player_at(DVec3::new(8.5, FLOOR_TOP + 4.0, 8.5), 0.0, 0.0),
        );
        spawn_attributes(
            session.app.world_mut().commands().entity(session.player),
            AttributeInstances::new(attribute_bases(EntityType::Player)?),
        );
        session.app.world_mut().flush();
        stone_floor(&mut session.app, ColumnLayout::new(0, 2)?);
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
            FluidContact::default(),
            *session.component::<Sprint>()?,
        );
        set_motion_inputs(
            &mut state,
            session.component::<Attributes>()?,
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
}
