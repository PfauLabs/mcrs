use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_connection::{PlayConnection, PlayConnectionItem};
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, AttributeEditPlugin, Attributes};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity::SPRINT_MODIFIER;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier};
use mcrs_minecraft_entity_visual::ClientEntityTick;
use mcrs_minecraft_motion_state::{Rotation, Transform as PhysicsTransform, Velocity};
use mcrs_minecraft_player_motion_state::Teleport;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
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
    capture_previous_position, local_player_death_ended, teleport_local_player,
    write_motion_inputs,
};
use mcrs_minecraft_client_session::{ClientPhysicsTables, LocalPlayer, PlayerViewPlugin};
use mcrs_minecraft_client_world::hotbar_sync::SendSelectedSlot;
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;

pub struct LocalPlayerPlugin;

impl Plugin for LocalPlayerPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<PlayerViewPlugin>() {
            app.add_plugins(PlayerViewPlugin);
        }
        if !app.is_plugin_added::<AttributeEditPlugin>() {
            app.add_plugins(AttributeEditPlugin);
        }
        app.init_resource::<MovementInput>()
            .init_resource::<ScriptedInput>()
            .add_observer(attribute_packets::renew_attributes)
            .add_observer(attribute_packets::reset_sprint)
            .add_observer(attribute_packets::on_update_attributes)
            .add_observer(on_player_position)
            .add_observer(player_loading::start_load)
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
                        .in_set(LocalPlayerTick)
                        .run_if(not(local_player_death_ended)),
                    (
                        send_movement
                            .before(ClientEntityTick)
                            .run_if(not(local_player_death_ended)),
                        send_tick_end,
                    )
                        .chain()
                        .after(LocalPlayerTick),
                )
                    .run_if(any_with_component::<JoinedGame>),
            );
    }
}

fn on_player_position(
    event: On<Received<ClientboundPlayerPosition>>,
    player: Single<
        (
            &mut PhysicsTransform,
            &mut Velocity,
            &mut LastSentMovement,
            &mut LocalMotion,
            &mut PreviousPosition,
            Has<Riding>,
        ),
        With<LocalPlayer>,
    >,
    mut connections: Query<PlayConnection, With<JoinedGame>>,
    look: Option<Res<LookOverride>>,
    position: Option<Res<PositionOverride>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let (mut transform, velocity, mut last_sent, mut motion, mut previous, rides) =
        player.into_inner();
    if !rides {
        teleport_local_player(
            &teleport_of(&packet),
            motion.reborrow(),
            transform.reborrow(),
            velocity,
        );
        if packet.flags.is_empty() {
            if let Some(position) = position {
                motion.0.body.position = position.0;
                transform.translation = position.0;
                commands.remove_resource::<PositionOverride>();
            }
            if let Some(look) = look {
                transform.rotation = Rotation::new(look.yaw, look.pitch);
            }
        }
        previous.set_if_neq(PreviousPosition::new(transform.translation));
    }
    if let Some(mut connection) = connections
        .get_mut(event.entity)
        .ok()
        .and_then(PlayConnectionItem::writer)
    {
        connection.write_packet(&ServerboundAcceptTeleportation {
            teleport_id: packet.teleport_id,
            position: transform.translation.into(),
            look: Look {
                yaw: transform.rotation.yaw(),
                pitch: transform.rotation.pitch(),
            },
        });
    }
    last_sent.place(transform.translation, transform.rotation);
}

fn teleport_of(packet: &ClientboundPlayerPosition) -> Teleport {
    Teleport {
        position: packet.position,
        velocity: packet.velocity,
        yaw: packet.look.yaw,
        pitch: packet.look.pitch,
        relative: packet.flags,
    }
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
            &PlayerLoad,
        ),
        With<LocalPlayer>,
    >,
    connection: Single<PlayConnection, With<JoinedGame>>,
) {
    let Some(mut connection) = connection.into_inner().writer() else {
        return;
    };

    let (transform, motion, mut last_sent, mut last_input, load) = player.into_inner();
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
        let look = Look {
            yaw: transform.rotation.yaw(),
            pitch: transform.rotation.pitch(),
        };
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
}

fn send_tick_end(
    mut load: Single<&mut PlayerLoad, With<LocalPlayer>>,
    connection: Single<PlayConnection, With<JoinedGame>>,
) {
    let Some(mut connection) = connection.into_inner().writer() else {
        return;
    };
    connection.write_packet(&ServerboundClientTickEnd);
    if let PlayerLoad::Loading(progress) = &mut **load {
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
    players: Populated<(Entity, &Sprint), (With<LocalPlayer>, With<Attributes>, Changed<Sprint>)>,
    mut commands: Commands,
) {
    for (player, sprint) in &players {
        let edit = if sprint.active {
            InstanceEdit::Put(InstanceModifier::transient(&SPRINT_MODIFIER))
        } else {
            InstanceEdit::Remove(SPRINT_MODIFIER.id.to_buf())
        };
        commands.trigger(AttributeEdit::instance(
            player,
            Attribute::MovementSpeed,
            edit,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use mcrs_minecraft_engine_mob_attributes::{AttributeEditKind, spawn_attributes};
    use mcrs_minecraft_entity_attribute::{
        AttributeInstances, AttributeSnapshot, ReceivedInstance,
    };
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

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
        app.add_plugins(AttributeEditPlugin);
        app.add_systems(Update, give_sprint_modifier);
        let bases = mcrs_minecraft_entity::attribute_bases(EntityType::Player)
            .expect("a player has attributes");
        let player = app.world_mut().spawn((LocalPlayer, Sprint::default())).id();
        spawn_attributes(
            app.world_mut().commands().entity(player),
            AttributeInstances::new(bases),
        );
        app.world_mut().flush();
        let speed = |app: &App| {
            app.world()
                .get::<Attributes>(player)
                .and_then(|attributes| attributes.instances().value(Attribute::MovementSpeed))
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

        app.world_mut().trigger(AttributeEdit {
            target: player,
            kind: AttributeEditKind::Replace(
                ReceivedInstance::of(&AttributeSnapshot {
                    attribute: Attribute::MovementSpeed.into(),
                    base,
                    modifiers: Vec::new(),
                })
                .expect("movement speed is a known attribute"),
            ),
        });
        app.update();
        assert_eq!(
            speed(&app),
            Some(base.to_bits()),
            "an entry drops the modifier"
        );

        set_sprint(&mut app, false);
        assert_eq!(speed(&app), Some(base.to_bits()));
    }
}
