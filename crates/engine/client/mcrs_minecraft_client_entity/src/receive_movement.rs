use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use bevy_ecs::query::Without;
use glam::DVec3;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LocalMotion, teleport_local_player};
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_entity_motion::{Contacts, OrbTarget};
use mcrs_minecraft_engine_entity_visual::{SNAP_DISTANCE, in_ticking_area};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    KindData, Living, Motion, OrbTurn, PacketPath, PathStep, Placement, interpolation_length,
};
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform, Velocity};
use mcrs_minecraft_player_motion_state::teleported;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntityMotion, ClientboundEntityPositionSync, ClientboundMoveEntityPos,
    ClientboundMoveEntityPosRot, ClientboundMoveEntityRot, ClientboundSetEntityMotion,
    ClientboundTeleportEntity, PositionPath, VecDelta,
};
use mcrs_minecraft_protocol_field::position_delta;

use crate::network_entities::NetworkEntities;
use crate::passengers::teleport_of;
use crate::remembered_vehicle::RememberedVehicle;
use crate::velocity_approach::VelocityApproach;

pub(crate) fn add_observers(app: &mut bevy_app::App) {
    app.add_observer(on_move_entity_pos)
        .add_observer(on_move_entity_pos_rot)
        .add_observer(on_move_entity_rot)
        .add_observer(on_position_sync)
        .add_observer(on_teleport_entity)
        .add_observer(on_set_entity_motion)
        .add_observer(on_add_entity_motion);
}

fn relative_move(
    network_id: i32,
    motion_delta: Option<&VecDelta>,
    rotation: Option<Look>,
    on_ground: bool,
    entities: &NetworkEntities,
    mut query: Query<'_, '_, MovedEntity>,
) {
    let Some(entity) = entities.get(network_id) else {
        return;
    };
    let Ok(mut moved) = query.get_mut(entity) else {
        return;
    };
    let path = motion_delta.map(|motion_delta| motion_path(moved.motion.delta_base, motion_delta));
    if let Some(end) = path.as_ref().and_then(PacketPath::end)
        && moved.motion.delta_base != end
    {
        moved.motion.delta_base = end;
    }
    moved.update(path, rotation);
    moved.set_on_ground(on_ground);
}

fn on_move_entity_pos(
    event: On<Received<ClientboundMoveEntityPos>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
) {
    if let Some(packet) = event.packet() {
        relative_move(
            packet.entity_id.0,
            Some(&packet.delta),
            None,
            packet.on_ground,
            &entities,
            query.reborrow(),
        );
    }
}

fn on_move_entity_pos_rot(
    event: On<Received<ClientboundMoveEntityPosRot>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
) {
    if let Some(packet) = event.packet() {
        let rotation = Look {
            yaw: packet.y_rot.to_degrees(),
            pitch: packet.x_rot.to_degrees(),
        };
        relative_move(
            packet.entity_id.0,
            Some(&packet.delta),
            Some(rotation),
            packet.on_ground,
            &entities,
            query.reborrow(),
        );
    }
}

fn on_move_entity_rot(
    event: On<Received<ClientboundMoveEntityRot>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
) {
    if let Some(packet) = event.packet() {
        let rotation = Look {
            yaw: packet.y_rot.to_degrees(),
            pitch: packet.x_rot.to_degrees(),
        };
        relative_move(
            packet.entity_id.0,
            None,
            Some(rotation),
            packet.on_ground,
            &entities,
            query.reborrow(),
        );
    }
}

fn snaps(from: DVec3, to: DVec3) -> bool {
    from.distance_squared(to) > SNAP_DISTANCE * SNAP_DISTANCE
}

fn on_position_sync(
    event: On<Received<ClientboundEntityPositionSync>>,
    entities: Res<NetworkEntities>,
    columns: Option<Res<ColumnStore>>,
    connections: Query<&JoinedGame>,
    mut living: Query<&mut Living>,
    mut query: Query<MovedEntity>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(entity) = entities.get(packet.entity_id.0) else {
        return;
    };
    let controlled = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.entity_id.0);
    if !controlled && let Ok(mut living) = living.get_mut(entity) {
        living.head_turn.start(packet.head_yaw);
    }
    let Ok(mut moved) = query.get_mut(entity) else {
        return;
    };
    let path = sync_path(&packet.position);
    let Some(end) = path.end() else {
        return;
    };
    if moved.motion.delta_base != end {
        moved.motion.delta_base = end;
    }
    let current = moved.transform.translation;
    let rotation = packet.look.finite_or(moved.transform.rotation.into());
    let ticks_here =
        *moved.kind == EntityType::Player || in_ticking_area(columns.as_deref(), current);
    if !ticks_here || snaps(current, end) {
        let landed = Transform {
            translation: end,
            rotation: moved.transform.rotation.store(rotation),
        };
        moved.snap(landed, landed);
    } else {
        moved.update(Some(path), Some(rotation));
    }
    moved.set_on_ground(packet.on_ground);
}

fn base_of_change(sent: Look, reference: Look, current: Look) -> Look {
    let base = |sent: f32, reference, current| {
        if sent.is_finite() { reference } else { current }
    };
    Look {
        yaw: base(sent.yaw, reference.yaw, current.yaw),
        pitch: base(sent.pitch, reference.pitch, current.pitch),
    }
}

fn on_teleport_entity(
    event: On<Received<ClientboundTeleportEntity>>,
    entities: Res<NetworkEntities>,
    remembered: Res<RememberedVehicle>,
    mut local_player: Query<(&mut Transform, &mut Velocity, &mut LocalMotion), With<LocalPlayer>>,
    mut query: Query<MovedEntity, Without<LocalPlayer>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(entity) = entities.get(packet.entity_id.0) else {
        if remembered.is(packet.entity_id.0)
            && let Ok((transform, velocity, motion)) = local_player.single_mut()
        {
            teleport_local_player(&teleport_of(&packet), motion, transform, velocity);
        }
        return;
    };
    let Ok(mut moved) = query.get_mut(entity) else {
        return;
    };
    let current = *moved.transform;
    let reference = moved.reference();
    let landed = teleported(
        reference.position,
        moved.velocity.0,
        base_of_change(packet.look, reference.look, current.rotation.into()),
        &teleport_of(&packet),
    );
    let position = landed.position;
    if snaps(current.translation, position) {
        let previous = moved.motion.previous;
        let moved_by = position - current.translation;
        let turned = packet
            .relatives
            .resolve_look(previous.rotation.into(), packet.look)
            .finite_or(landed.rotation.into());
        moved.snap(
            Transform {
                translation: position,
                rotation: landed.rotation,
            },
            Transform {
                translation: packet
                    .relatives
                    .select_position(previous.translation + moved_by, position),
                rotation: Rotation::from_look(turned),
            },
        );
    } else {
        moved.update(
            Some(PacketPath::Linear(position)),
            Some(landed.rotation.into()),
        );
    }
    moved.velocity.set_if_neq(Velocity(landed.velocity));
    moved.set_on_ground(packet.on_ground);
}

fn on_set_entity_motion(
    event: On<Received<ClientboundSetEntityMotion>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    mut query: Query<MovedEntity>,
) {
    if let Some(packet) = event.packet() {
        apply_motion(
            event.entity,
            packet.entity_id.0,
            MotionChange::Set(packet.velocity.0),
            &entities,
            &connections,
            query.reborrow(),
        );
    }
}

fn on_add_entity_motion(
    event: On<Received<ClientboundAddEntityMotion>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    mut query: Query<MovedEntity>,
) {
    if let Some(packet) = event.packet() {
        apply_motion(
            event.entity,
            packet.entity_id.0,
            MotionChange::Add(packet.impulse.0),
            &entities,
            &connections,
            query.reborrow(),
        );
    }
}

#[derive(Clone, Copy, Debug)]
enum MotionChange {
    Set(DVec3),
    Add(DVec3),
}

fn apply_motion(
    connection: Entity,
    network_id: i32,
    change: MotionChange,
    entities: &NetworkEntities,
    connections: &Query<&JoinedGame>,
    mut query: Query<MovedEntity>,
) {
    let Some(entity) = entities.get(network_id) else {
        return;
    };
    let own = connections
        .get(connection)
        .is_ok_and(|joined| joined.player_id == network_id);
    if own {
        return;
    }
    let Ok(mut moved) = query.get_mut(entity) else {
        return;
    };
    let velocity = match change {
        MotionChange::Set(velocity) => velocity,
        MotionChange::Add(impulse) => moved.velocity.0 + impulse,
    };
    if let Some(approach) = moved.approach.as_mut() {
        approach.set_if_neq(VelocityApproach::toward(velocity));
    } else {
        moved.velocity.set_if_neq(Velocity(velocity));
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct MovedEntity {
    pub(crate) kind: &'static EntityType,
    transform: &'static mut Transform,
    pub(crate) motion: &'static mut Motion,
    on_ground: &'static mut OnGround,
    kind_data: Option<&'static KindData>,
    simulated: Has<Contacts>,
    orb: Option<(&'static mut OrbTarget, &'static mut OrbTurn)>,
    velocity: &'static mut Velocity,
    approach: Option<&'static mut VelocityApproach>,
}

impl MovedEntityItem<'_, '_> {
    fn reference(&self) -> Placement {
        let current = *self.transform;
        match (self.simulated, &self.orb) {
            (true, Some((orb, turn))) => Placement {
                position: orb.reference(current.translation),
                look: turn.reference(current.rotation),
            },
            (true, None) => current.into(),
            (false, _) => self.motion.interpolation.reference(current),
        }
    }

    fn start_orb(&mut self, end: Option<DVec3>, rotation: Option<Look>) {
        let current = *self.transform;
        if let Some((orb, turn)) = self.orb.as_mut() {
            let position = end.unwrap_or(orb.reference(current.translation));
            let rotation = rotation.unwrap_or(turn.reference(current.rotation));
            let unchanged = orb.is_active()
                && orb.reference(current.translation) == position
                && turn.reference(current.rotation) == rotation;
            if unchanged {
                return;
            }
            orb.start(current.translation, position);
            turn.start(current.rotation, rotation);
        }
    }

    fn start_motion(&mut self, path: Option<PacketPath>, rotation: Option<Look>) {
        let length = interpolation_length(*self.kind, self.kind_data);
        let current = *self.transform;
        let landed = if let Some(KindData::TeleportDuration(_)) = self.kind_data {
            self.motion.replace_target(current, path, rotation, length)
        } else {
            self.motion.start(current, path, rotation, length)
        };
        self.transform.set_if_neq(landed);
    }

    fn place(&mut self, end: Option<DVec3>, rotation: Option<Look>) {
        let current = *self.transform;
        self.transform.set_if_neq(Transform {
            translation: end.unwrap_or(current.translation),
            rotation: rotation.map_or(current.rotation, |look| {
                current.rotation.store(look.remainder_yaw())
            }),
        });
    }

    fn update(&mut self, path: Option<PacketPath>, rotation: Option<Look>) {
        let end = path.as_ref().and_then(PacketPath::end);
        match (self.simulated, self.orb.is_some()) {
            (true, true) => self.start_orb(end, rotation),
            (true, false) => self.place(end, rotation),
            (false, _) => self.start_motion(path, rotation),
        }
    }

    fn snap(&mut self, landed: Transform, previous: Transform) {
        self.transform.set_if_neq(landed);
        self.motion
            .reborrow()
            .map_unchanged(|motion| &mut motion.previous)
            .set_if_neq(previous);
    }

    pub(crate) fn set_on_ground(&mut self, on_ground: bool) {
        self.on_ground.set_if_neq(OnGround(on_ground));
    }
}

#[must_use]
fn motion_path(base: DVec3, motion: &VecDelta) -> PacketPath {
    match motion {
        VecDelta::Linear(delta) => PacketPath::Linear(position_delta::decode(base, *delta)),
        VecDelta::Stepped {
            steps,
            start_immediately,
        } => {
            let mut at = base;
            let steps = steps
                .iter()
                .map(|step| {
                    at = position_delta::decode(at, step.delta);
                    PathStep {
                        position: at,
                        ticks: tick_count(step.ticks.0),
                    }
                })
                .collect();
            PacketPath::Stepped {
                steps,
                start_immediately: *start_immediately,
            }
        }
    }
}

#[must_use]
fn sync_path(path: &PositionPath) -> PacketPath {
    match path {
        PositionPath::Linear(position) => PacketPath::Linear(*position),
        PositionPath::Stepped {
            steps,
            start_immediately,
        } => PacketPath::Stepped {
            steps: steps
                .iter()
                .map(|step| PathStep {
                    position: step.position,
                    ticks: tick_count(step.tick_offset.0),
                })
                .collect(),
            start_immediately: *start_immediately,
        },
    }
}

fn tick_count(wire: i32) -> u32 {
    u32::try_from(wire).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol_clientbound::clientbound::DeltaStep;

    #[test]
    fn stepped_deltas_chain_from_the_previous_step() {
        let steps = [[0, 0, 4096], [0, 0, 2048]]
            .map(|delta| DeltaStep {
                ticks: VarInt(1),
                delta,
            })
            .to_vec();
        let path = motion_path(
            DVec3::ZERO,
            &VecDelta::Stepped {
                steps,
                start_immediately: false,
            },
        );
        let PacketPath::Stepped { steps, .. } = path else {
            panic!("a stepped delta gives a stepped path");
        };
        let zs: Vec<f64> = steps.iter().map(|step| step.position.z).collect();
        assert_eq!(zs, [1.0, 1.5]);
    }
}
