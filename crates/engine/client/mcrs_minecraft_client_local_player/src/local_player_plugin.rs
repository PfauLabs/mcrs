use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform, Velocity};
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::{
    AttributeInstances, InstanceChange, InstanceEdit, InstanceModifier,
};
use mcrs_minecraft_motion_state::Orientation;
use mcrs_minecraft_network::ConnectionState;
use mcrs_minecraft_network::client::{ClientConnection, ClientNetworkSystems};
use mcrs_minecraft_player_motion_state::{PlayerState, Relative, Teleport, apply_teleport};
use mcrs_minecraft_protocol::{VarInt, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundLogin, ClientboundRespawn};
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerInputFlags, ServerboundAcceptTeleportation, ServerboundClientTickEnd,
    ServerboundMovePlayerPos, ServerboundMovePlayerPosRot, ServerboundMovePlayerRot,
    ServerboundPlayerInput,
};

use crate::attribute_packets;
use crate::player_loading;
use crate::walk::walk;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{
    LastSentInput, LastSentMovement, LocalMotion, LocalPlayerTick, LookOverride, MovePacket,
    MovementInput, PlayerLoad, PositionOverride, PreviousPosition, Sprint,
    capture_previous_position, write_motion_inputs,
};
use mcrs_minecraft_client_session::{
    ClientPhysicsTables, PendingTeleports, Player, PlayerViewPlugin, ServerTeleport,
};
use mcrs_minecraft_client_world::hotbar_sync::SendSelectedSlot;
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;

pub struct LocalPlayerPlugin;

impl Plugin for LocalPlayerPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<PlayerViewPlugin>() {
            app.add_plugins(PlayerViewPlugin);
        }
        app.init_resource::<MovementInput>()
            .init_resource::<ScriptedInput>()
            .add_observer(attribute_packets::on_login)
            .add_observer(attribute_packets::on_respawn)
            .add_observer(attribute_packets::on_update_attributes)
            .add_observer(player_loading::start_load::<ClientboundLogin>)
            .add_observer(player_loading::start_load::<ClientboundRespawn>)
            .add_observer(player_loading::on_game_event)
            .add_systems(
                FixedUpdate,
                (
                    player_loading::end_player_load
                        .run_if(player_loading::player_loading)
                        .before(SendSelectedSlot)
                        .before(LocalPlayerTick),
                    (
                        capture_previous_position,
                        (
                            write_motion_inputs,
                            walk.run_if(resource_exists::<ColumnStore>)
                                .run_if(resource_exists::<ClientPhysicsTables>),
                            give_sprint_modifier,
                        )
                            .chain()
                            .run_if(not(player_loading::player_loading)),
                    )
                        .chain()
                        .in_set(LocalPlayerTick),
                    send_movement.after(LocalPlayerTick),
                ),
            )
            .add_systems(
                Update,
                accept_teleports
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush),
            );
    }
}

fn apply_server_teleport(
    state: &mut PlayerState,
    transform: &mut PhysicsTransform,
    velocity: &mut Velocity,
    teleport: &ServerTeleport,
) {
    let mut rotation = Orientation::facing(transform.rotation.yaw(), transform.rotation.pitch());
    let packet = Teleport {
        position: teleport.position,
        velocity: teleport.velocity,
        yaw: teleport.look.yaw,
        pitch: teleport.look.pitch,
        relative: Relative::from_bits_truncate(teleport.flags.bits()),
    };
    apply_teleport(state, &mut rotation, &packet);
    transform.translation = state.body.position;
    transform.rotation = Rotation::new(rotation.yaw, rotation.pitch);
    velocity.0 = state.body.velocity;
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "`apply_server_teleport` has already marked the motion and the transform changed, so a comparison saves nothing"
    )
)]
fn accept_teleports(
    mut commands: Commands,
    player: Single<
        (
            &mut PhysicsTransform,
            &mut Velocity,
            &mut LastSentMovement,
            &mut LocalMotion,
            &mut PreviousPosition,
        ),
        With<Player>,
    >,
    connection: Option<Single<(&mut ClientConnection, &mut PendingTeleports)>>,
    look: Option<Res<LookOverride>>,
    position: Option<Res<PositionOverride>>,
) {
    let Some(connection) = connection else { return };
    let (mut connection, mut pending) = connection.into_inner();
    if pending.0.is_empty() {
        return;
    }
    let (mut transform, mut velocity, mut last_sent, mut motion, mut previous) =
        player.into_inner();
    let mut position = position.map(|position| position.0);
    for teleport in pending.0.drain(..) {
        apply_server_teleport(&mut motion.0, &mut transform, &mut velocity, &teleport);
        if teleport.flags.is_empty() {
            if let Some(position) = position.take() {
                motion.0.body.position = position;
                transform.translation = position;
                commands.remove_resource::<PositionOverride>();
            }
            if let Some(look) = look.as_deref() {
                transform.rotation = Rotation::new(look.yaw, look.pitch);
            }
        }
        connection.write_packet(&ServerboundAcceptTeleportation {
            teleport_id: VarInt(teleport.teleport_id),
            position: transform.translation.into(),
            look: transform.rotation.into(),
        });
        last_sent.place(transform.translation, transform.rotation);
    }
    previous.set_if_neq(PreviousPosition::new(transform.translation));
}

fn send_movement(
    input: Res<MovementInput>,
    scripted: Res<ScriptedInput>,
    player: Single<
        (
            &PhysicsTransform,
            &LocalMotion,
            &mut LastSentMovement,
            &mut LastSentInput,
            &mut PlayerLoad,
        ),
        With<Player>,
    >,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
) {
    let Some(connection) = connection else { return };
    let (mut connection, state) = connection.into_inner();
    if *state != ConnectionState::Game {
        return;
    }

    let (transform, motion, mut last_sent, mut last_input, mut load) = player.into_inner();
    let input = input.or(scripted.movement);
    if *load == PlayerLoad::Loaded && last_input.set_if_neq(LastSentInput::sent(input)) {
        connection.write_packet(&ServerboundPlayerInput {
            input: input_flags(input),
        });
    }
    let body_flags = motion.0.body.flags;
    let flags = MoveFlags::new()
        .with_on_ground(body_flags.on_ground)
        .with_horizontal_collision(body_flags.horizontal_collision);
    if let Some(packet) = last_sent.tick(transform.translation, transform.rotation) {
        let position = transform.translation.into();
        let look = transform.rotation.into();
        match packet {
            MovePacket::PosRot => connection.write_packet(&ServerboundMovePlayerPosRot {
                position,
                look,
                flags,
            }),
            MovePacket::Pos => {
                connection.write_packet(&ServerboundMovePlayerPos { position, flags });
            }
            MovePacket::Rot => connection.write_packet(&ServerboundMovePlayerRot { look, flags }),
        }
    }
    connection.write_packet(&ServerboundClientTickEnd);
    if let PlayerLoad::Loading(progress) = &mut *load {
        progress.record_tick_end();
    }
}

fn input_flags(input: MovementInput) -> PlayerInputFlags {
    PlayerInputFlags::new()
        .with_forward(input.forward)
        .with_backward(input.backward)
        .with_left(input.left)
        .with_right(input.right)
        .with_jump(input.jump)
        .with_shift(input.shift)
        .with_sprint(input.sprint)
}

fn give_sprint_modifier(
    mut players: Populated<(&Sprint, &mut AttributeInstances), (With<Player>, Changed<Sprint>)>,
) {
    for (sprint, mut instances) in &mut players {
        let edit = if sprint.active {
            InstanceEdit::Put(InstanceModifier::transient(&SPRINT_MODIFIER))
        } else {
            InstanceEdit::Remove(SPRINT_MODIFIER.id.to_buf())
        };
        let change = instances
            .bypass_change_detection()
            .apply(Attribute::MovementSpeed, &edit);
        if change == InstanceChange::Changed {
            instances.set_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use mcrs_minecraft_attribute_key::AttributeModifier;
    use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, GameModePlugin, player_at};
    use mcrs_minecraft_client_session_fixtures::{
        FLOOR_TOP, OWN_PLAYER, TestSession, login, spawn_info, stone_floor,
    };
    use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_damage::Vitals;
    use mcrs_minecraft_entity_attribute::AttributeSnapshot;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_motion_state::MotionAttributes;
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol_clientbound::PositionFlag;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundPlayerAbilities, ClientboundRespawn, ClientboundUpdateAttributes,
    };

    fn session(position: DVec3) -> TestSession {
        let mut session = TestSession::new(
            (
                GameModePlugin,
                ClientPlayerPlugin,
                LocalPlayerPlugin,
                ClientWorldPlugin,
            ),
            (
                player_at(position, 0.0, 0.0),
                Vitals::new(20.0),
                FoodLevel {
                    food: 20,
                    saturation: 5.0,
                },
            ),
        );
        stone_floor(&mut session.app);
        session
    }

    #[test]
    fn no_move_is_sent_before_the_first_accepted_teleport() {
        let mut last_sent = LastSentMovement::default();
        let rotation = Rotation::new(0.0, 0.0);
        assert!(
            last_sent
                .tick(DVec3::new(0.5, 80.0, 0.5), rotation)
                .is_none()
        );

        last_sent.place(DVec3::new(0.5, -60.0, 5.5), rotation);
        assert!(
            last_sent
                .tick(DVec3::new(0.5, -60.0, 5.5), rotation)
                .is_none()
        );
        assert!(matches!(
            last_sent.tick(DVec3::new(0.5, -60.0, 6.5), rotation),
            Some(MovePacket::Pos)
        ));
    }

    #[test]
    fn the_sprint_state_puts_and_removes_the_sprint_modifier() {
        let base = f64::from(0.1_f32);
        let sprinting = base * (1.0 + f64::from(0.3_f32));
        let mut app = App::new();
        app.add_systems(Update, give_sprint_modifier);
        let bases = mcrs_minecraft_entity::attribute_bases(EntityType::Player)
            .expect("a player has attributes");
        let player = app
            .world_mut()
            .spawn((Player, Sprint::default(), AttributeInstances::new(bases)))
            .id();
        let speed = |app: &App| {
            app.world()
                .get::<AttributeInstances>(player)
                .and_then(|instances| instances.value(Attribute::MovementSpeed))
                .map(f64::to_bits)
        };
        let set_sprint = |app: &mut App, active: bool| {
            app.world_mut()
                .get_mut::<Sprint>(player)
                .expect("the player sprints")
                .map_unchanged(|sprint| &mut sprint.active)
                .set_if_neq(active);
            app.update();
        };

        set_sprint(&mut app, true);
        assert_eq!(speed(&app), Some(sprinting.to_bits()));

        let _change = app
            .world_mut()
            .get_mut::<AttributeInstances>(player)
            .expect("the player has instances")
            .receive(&AttributeSnapshot {
                attribute: Attribute::MovementSpeed.into(),
                base,
                modifiers: Vec::new(),
            })
            .expect("movement_speed is in the registry");
        app.update();
        assert_eq!(
            speed(&app),
            Some(base.to_bits()),
            "an entry drops the modifier"
        );

        set_sprint(&mut app, false);
        assert_eq!(speed(&app), Some(base.to_bits()));
    }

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
                .get::<AttributeInstances>(session.player)
                .and_then(|instances| instances.value(Attribute::MovementSpeed))
                .map(f64::to_bits)
        };

        session.receive(login(GameMode::Survival).unwrap()).unwrap();
        session.insert(PlayerLoad::Loaded);
        session.ticks(held, 1);
        assert_eq!(speed(&session), Some(sprinting));

        session
            .receive(ClientboundRespawn {
                player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                data_to_keep: 0,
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

    fn teleport(flags: &[PositionFlag], look: Look, velocity: DVec3) -> ServerTeleport {
        ServerTeleport {
            teleport_id: 1,
            position: DVec3::new(1.0, 2.0, 3.0),
            velocity,
            look,
            flags: flags.iter().copied().collect(),
        }
    }

    fn landing(teleport: &ServerTeleport) -> (PhysicsTransform, Velocity) {
        let mut transform = PhysicsTransform {
            translation: DVec3::ZERO,
            rotation: Rotation::new(45.0, 10.0),
        };
        let mut state = PlayerState::new(DVec3::new(10.0, 64.0, -5.0));
        state.body.velocity = DVec3::new(1.0, 0.0, -1.0);
        let mut velocity = Velocity(DVec3::ZERO);
        apply_server_teleport(&mut state, &mut transform, &mut velocity, teleport);
        (transform, velocity)
    }

    #[test]
    fn each_relative_flag_adds_to_its_own_component() {
        let look = Look {
            yaw: 90.0,
            pitch: -5.0,
        };
        let change = DVec3::new(0.5, 1.0, -0.5);
        let (transform, velocity) = landing(&teleport(&[], look, change));
        assert_eq!(transform.translation, DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(
            (transform.rotation.yaw(), transform.rotation.pitch()),
            (90.0, -5.0)
        );
        assert_eq!(velocity.0, change);

        let cases = [
            (PositionFlag::X, DVec3::new(11.0, 2.0, 3.0)),
            (PositionFlag::Y, DVec3::new(1.0, 66.0, 3.0)),
            (PositionFlag::Z, DVec3::new(1.0, 2.0, -2.0)),
        ];
        for (flag, expected) in cases {
            let (transform, _) = landing(&teleport(&[flag], look, change));
            assert_eq!(transform.translation, expected, "{flag:?}");
        }
        let (transform, _) = landing(&teleport(&[PositionFlag::YRot], look, change));
        assert_eq!(
            (transform.rotation.yaw(), transform.rotation.pitch()),
            (135.0, -5.0)
        );
        let (transform, _) = landing(&teleport(&[PositionFlag::XRot], look, change));
        assert_eq!(
            (transform.rotation.yaw(), transform.rotation.pitch()),
            (90.0, 5.0)
        );
        let cases = [
            (PositionFlag::DeltaX, DVec3::new(1.5, 1.0, -0.5)),
            (PositionFlag::DeltaY, DVec3::new(0.5, 1.0, -0.5)),
            (PositionFlag::DeltaZ, DVec3::new(0.5, 1.0, -1.5)),
        ];
        for (flag, expected) in cases {
            let (_, velocity) = landing(&teleport(&[flag], look, change));
            assert_eq!(velocity.0, expected, "{flag:?}");
        }
    }

    #[test]
    fn rotate_delta_turns_the_velocity_with_the_yaw_change() {
        let flags = [
            PositionFlag::YRot,
            PositionFlag::XRot,
            PositionFlag::RotateDelta,
            PositionFlag::DeltaX,
            PositionFlag::DeltaY,
            PositionFlag::DeltaZ,
        ];
        let look = Look {
            yaw: 90.0,
            pitch: 0.0,
        };
        let (_, velocity) = landing(&teleport(&flags, look, DVec3::ZERO));
        assert!(
            velocity.0.abs_diff_eq(DVec3::new(1.0, 0.0, 1.0), 1e-6),
            "{:?}",
            velocity.0
        );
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
    ) -> PlayerState {
        let mut session = session(DVec3::new(8.5, FLOOR_TOP + 4.0, 8.5));
        session.receive(login(GameMode::Survival).unwrap()).unwrap();
        session.insert(PlayerLoad::Loaded);
        session.ticks(input, 1);
        session
            .receive(ClientboundUpdateAttributes {
                entity_id: VarInt(OWN_PLAYER),
                attributes: entries.to_vec(),
            })
            .unwrap();
        if let Some(abilities) = abilities {
            session.receive(abilities).unwrap();
        }
        if let Some(respawn) = respawn {
            session.receive(respawn).unwrap();
            session.insert(PlayerLoad::Loaded);
        }
        session.ticks(input, 1);
        session.component::<LocalMotion>().unwrap().0
    }

    struct Case {
        name: &'static str,
        input: MovementInput,
        entries: Vec<AttributeSnapshot<'static>>,
        abilities: Option<ClientboundPlayerAbilities>,
        respawn: Option<ClientboundRespawn>,
        attributes: MotionAttributes,
        sprint_speed: f64,
        may_fly: bool,
        flight_speed: f32,
        flight0: bool,
    }

    fn cases() -> [Case; 6] {
        let walking = f64::from(0.1_f32);
        let with_sprint = |speed: f64| speed * (1.0 + f64::from(0.3_f32));
        let sprinting = MovementInput {
            forward: true,
            sprint: true,
            ..MovementInput::EMPTY
        };
        let attributes = |movement_speed: f64| MotionAttributes {
            movement_speed,
            ..MotionAttributes::default()
        };
        let base = || Case {
            name: "a new player",
            input: MovementInput::EMPTY,
            entries: Vec::new(),
            abilities: None,
            respawn: None,
            attributes: attributes(walking),
            sprint_speed: with_sprint(walking),
            may_fly: false,
            flight_speed: 0.05_f32,
            flight0: false,
        };
        [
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
                attributes: attributes(with_sprint(walking)),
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
                attributes: attributes(walking * 1.5),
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
                    ..attributes(walking)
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
                    player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                    data_to_keep: 0,
                }),
                attributes: attributes(0.2),
                sprint_speed: with_sprint(0.2),
                ..base()
            },
        ]
    }

    #[test]
    fn attribute_entries_the_sprint_state_and_abilities_reach_the_kernel_state() {
        for case in cases() {
            let state = after_two_ticks(case.input, &case.entries, case.abilities, case.respawn);
            let name = case.name;
            assert_eq!(state.attributes, case.attributes, "{name}");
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
