use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use glam::DVec3;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_visual::{SNAP_DISTANCE, in_ticking_area};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    ClientEntity, Living, Motion, PacketPath, PathStep, Placement, Rotation,
};
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::{PlayerState, Relative, Teleport, apply_teleport};
use mcrs_minecraft_protocol_clientbound::PositionFlag;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntityMotion, ClientboundEntityPositionSync, ClientboundMoveEntityPos,
    ClientboundMoveEntityPosRot, ClientboundMoveEntityRot, ClientboundSetEntityMotion,
    ClientboundTeleportEntity, PositionPath, VecDelta,
};
use mcrs_minecraft_protocol_field::position_delta;

use crate::network_entities::NetworkEntities;
use crate::orb_interpolation::OrbInterpolation;
use crate::tracked_velocity::TrackedVelocity;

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
    rotation: Option<Rotation>,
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
        let rotation = Rotation {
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
        let rotation = Rotation {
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
    let rotation = Rotation {
        yaw: packet.look.yaw,
        pitch: packet.look.pitch,
    };
    let current = moved.current().position;
    if !in_ticking_area(columns.as_deref(), current) || snaps(current, end) {
        moved.snap(Placement::new(end, rotation.yaw, rotation.pitch), end);
    } else {
        moved.update(Some(path), Some(rotation));
    }
    moved.set_on_ground(packet.on_ground);
}

fn on_teleport_entity(
    event: On<Received<ClientboundTeleportEntity>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(entity) = entities.get(packet.entity_id.0) else {
        return;
    };
    let Ok(mut moved) = query.get_mut(entity) else {
        return;
    };
    let current = moved.current();
    let reference = moved.reference();
    let mut state = PlayerState::default();
    state.body.position = reference.position;
    state.body.velocity = moved.velocity();
    let mut orientation = OrientationState::facing(reference.yaw, reference.pitch);
    let teleport = Teleport {
        position: packet.position,
        velocity: packet.velocity,
        yaw: packet.look.yaw,
        pitch: packet.look.pitch,
        relative: Relative::from_bits_truncate(packet.relatives.bits()),
    };
    apply_teleport(&mut state, &mut orientation, &teleport);
    let position = state.body.position;
    let velocity = state.body.velocity;
    let placement = Placement::new(position, orientation.yaw, orientation.pitch);
    if snaps(current.position, position) {
        let previous = moved.motion.previous.position;
        let moved_by = position - current.position;
        let previous_axis = |flag: PositionFlag, previous: f64, moved_by: f64, new: f64| {
            if packet.relatives.contains(flag) {
                previous + moved_by
            } else {
                new
            }
        };
        let previous_position = DVec3::new(
            previous_axis(PositionFlag::X, previous.x, moved_by.x, position.x),
            previous_axis(PositionFlag::Y, previous.y, moved_by.y, position.y),
            previous_axis(PositionFlag::Z, previous.z, moved_by.z, position.z),
        );
        moved.snap(placement, previous_position);
    } else {
        moved.update(
            Some(PacketPath::Linear(position)),
            Some(placement.rotation()),
        );
    }
    moved.set_velocity(velocity);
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
            |_| packet.velocity.0,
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
            |current| current + packet.impulse.0,
            &entities,
            &connections,
            query.reborrow(),
        );
    }
}

fn apply_motion(
    connection: Entity,
    network_id: i32,
    next: impl FnOnce(DVec3) -> DVec3,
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
    let velocity = next(moved.velocity());
    if moved.client.kind == EntityType::Player {
        moved.approach_velocity(velocity);
    } else {
        moved.set_velocity(velocity);
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct MovedEntity {
    pub(crate) client: &'static ClientEntity,
    pub(crate) motion: &'static mut Motion,
    simulated: Option<&'static mut MotionState>,
    orb: Option<&'static mut OrbInterpolation>,
    velocity: Option<&'static mut TrackedVelocity>,
}

fn set_field<T, V: PartialEq>(
    component: Mut<'_, T>,
    field: impl FnOnce(&mut T) -> &mut V,
    value: V,
) {
    component.map_unchanged(field).set_if_neq(value);
}

impl MovedEntityItem<'_, '_> {
    pub(crate) fn current(&self) -> Placement {
        let mut current = self.motion.current;
        if let Some(state) = &self.simulated {
            current.position = state.0.body.position;
        }
        current
    }

    pub(crate) fn reference(&self) -> Placement {
        let current = self.current();
        match (&self.simulated, &self.orb) {
            (Some(_), Some(orb)) => orb.reference(current),
            (Some(_), None) => current,
            (None, _) => self.motion.interpolation.reference(current),
        }
    }

    pub(crate) fn update(&mut self, path: Option<PacketPath>, rotation: Option<Rotation>) {
        let current = self.current();
        let end = path.as_ref().and_then(PacketPath::end);
        match (self.simulated.as_mut(), self.orb.as_mut()) {
            (Some(_), Some(orb)) => orb.start(current, end, rotation),
            (Some(state), None) => {
                if let Some(end) = end {
                    set_field(state.reborrow(), |state| &mut state.0.body.position, end);
                }
                if let Some(rotation) = rotation {
                    set_field(
                        self.motion.reborrow(),
                        |motion| &mut motion.current.yaw,
                        rotation.yaw,
                    );
                    set_field(
                        self.motion.reborrow(),
                        |motion| &mut motion.current.pitch,
                        rotation.pitch,
                    );
                }
            }
            (None, _) => {
                let length = self.client.update_interval();
                self.motion.start(path, rotation, length);
            }
        }
    }

    pub(crate) fn snap(&mut self, placement: Placement, previous_position: DVec3) {
        if let Some(state) = self.simulated.as_mut() {
            set_field(
                state.reborrow(),
                |state| &mut state.0.body.position,
                placement.position,
            );
            set_field(
                self.motion.reborrow(),
                |motion| &mut motion.current.yaw,
                placement.yaw,
            );
            set_field(
                self.motion.reborrow(),
                |motion| &mut motion.current.pitch,
                placement.pitch,
            );
        } else {
            set_field(
                self.motion.reborrow(),
                |motion| &mut motion.current,
                placement,
            );
        }
        set_field(
            self.motion.reborrow(),
            |motion| &mut motion.previous,
            Placement::new(previous_position, placement.yaw, placement.pitch),
        );
    }

    pub(crate) fn set_on_ground(&mut self, on_ground: bool) {
        match self.simulated.as_mut() {
            Some(state) => set_field(
                state.reborrow(),
                |state| &mut state.0.body.flags.on_ground,
                on_ground,
            ),
            None => set_field(
                self.motion.reborrow(),
                |motion| &mut motion.on_ground,
                on_ground,
            ),
        }
    }

    pub(crate) fn velocity(&self) -> DVec3 {
        match (&self.simulated, &self.velocity) {
            (Some(state), _) => state.0.body.velocity,
            (None, Some(velocity)) => velocity.value,
            (None, None) => DVec3::ZERO,
        }
    }

    pub(crate) fn set_velocity(&mut self, value: DVec3) {
        match (self.simulated.as_mut(), self.velocity.as_mut()) {
            (Some(state), _) => {
                set_field(state.reborrow(), |state| &mut state.0.body.velocity, value);
            }
            (None, Some(velocity)) => {
                set_field(velocity.reborrow(), |velocity| &mut velocity.value, value);
            }
            (None, None) => {}
        }
    }

    pub(crate) fn approach_velocity(&mut self, target: DVec3) {
        if let Some(velocity) = self.velocity.as_mut() {
            let next = velocity.approaching(target);
            velocity.set_if_neq(next);
        }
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
