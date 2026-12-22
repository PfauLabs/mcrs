use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::LocalMotion;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_engine_entity::{Transform, Velocity};
use mcrs_minecraft_engine_entity_motion::{Body, OrbTarget, PendingBodies};
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyTeleport, BodyWrite};
use mcrs_minecraft_engine_entity_visual::{SNAP_DISTANCE, in_ticking_area};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    BodyData, ClientEntity, Living, Motion, OrbTurn, PacketPath, PathStep, Placement, Rotation,
    SyncedData,
};
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::{Relative, apply_teleport};
use mcrs_minecraft_protocol_clientbound::PositionFlag;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntityMotion, ClientboundEntityPositionSync, ClientboundMoveEntityPos,
    ClientboundMoveEntityPosRot, ClientboundMoveEntityRot, ClientboundSetEntityMotion,
    ClientboundTeleportEntity, PositionPath, VecDelta,
};
use mcrs_minecraft_protocol_field::position_delta;

use crate::network_entities::NetworkEntities;
use crate::passengers::{teleport_local_player, teleport_of};
use crate::remembered_vehicle::RememberedVehicle;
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
    bodies: &mut BodyRequests,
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
    moved.update(path, rotation, bodies);
    moved.set_on_ground(on_ground, bodies);
}

fn on_move_entity_pos(
    event: On<Received<ClientboundMoveEntityPos>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
    mut bodies: BodyRequests,
) {
    if let Some(packet) = event.packet() {
        relative_move(
            packet.entity_id.0,
            Some(&packet.delta),
            None,
            packet.on_ground,
            &entities,
            query.reborrow(),
            &mut bodies,
        );
    }
}

fn on_move_entity_pos_rot(
    event: On<Received<ClientboundMoveEntityPosRot>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
    mut bodies: BodyRequests,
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
            &mut bodies,
        );
    }
}

fn on_move_entity_rot(
    event: On<Received<ClientboundMoveEntityRot>>,
    entities: Res<NetworkEntities>,
    mut query: Query<MovedEntity>,
    mut bodies: BodyRequests,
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
            &mut bodies,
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
    mut bodies: BodyRequests,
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
    let current = moved.current(&bodies).position;
    if !in_ticking_area(columns.as_deref(), current) || snaps(current, end) {
        moved.snap(
            Placement::new(end, rotation.yaw, rotation.pitch),
            end,
            BodyWrite::Position(end),
            &mut bodies,
        );
    } else {
        moved.update(Some(path), Some(rotation), &mut bodies);
    }
    moved.set_on_ground(packet.on_ground, &mut bodies);
}

fn on_teleport_entity(
    event: On<Received<ClientboundTeleportEntity>>,
    entities: Res<NetworkEntities>,
    remembered: Res<RememberedVehicle>,
    mut local_player: Query<(&mut Transform, &mut Velocity, &mut LocalMotion), With<LocalPlayer>>,
    mut query: Query<MovedEntity>,
    mut bodies: BodyRequests,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(entity) = entities.get(packet.entity_id.0) else {
        if remembered.is(packet.entity_id.0) {
            teleport_local_player(&packet, local_player.reborrow());
        }
        return;
    };
    let Ok(mut moved) = query.get_mut(entity) else {
        return;
    };
    let current = moved.current(&bodies);
    let reference = moved.reference(&bodies);
    let mut body = BodyState {
        position: reference.position,
        velocity: moved.velocity(),
        ..BodyState::default()
    };
    let rotation = OrientationState::facing(reference.yaw, reference.pitch);
    let mut orientation = rotation;
    let teleport = teleport_of(&packet);
    apply_teleport(&mut body, &mut orientation, &teleport);
    let request = BodyTeleport { teleport, rotation };
    let position = body.position;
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
        moved.snap(
            placement,
            previous_position,
            moved.teleport_write(position, request),
            &mut bodies,
        );
        if moved.orb.is_some() {
            moved.request(teleport_velocity(request), &mut bodies);
        }
    } else {
        moved.teleport_along(placement, request, &mut bodies);
    }
    if !moved.is_simulated() {
        moved.set_velocity(body.velocity);
    }
    moved.set_on_ground(packet.on_ground, &mut bodies);
}

fn on_set_entity_motion(
    event: On<Received<ClientboundSetEntityMotion>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    mut query: Query<MovedEntity>,
    mut bodies: BodyRequests,
) {
    if let Some(packet) = event.packet() {
        apply_motion(
            event.entity,
            packet.entity_id.0,
            MotionChange::Set(packet.velocity.0),
            &entities,
            &connections,
            query.reborrow(),
            &mut bodies,
        );
    }
}

fn on_add_entity_motion(
    event: On<Received<ClientboundAddEntityMotion>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    mut query: Query<MovedEntity>,
    mut bodies: BodyRequests,
) {
    if let Some(packet) = event.packet() {
        apply_motion(
            event.entity,
            packet.entity_id.0,
            MotionChange::Add(packet.impulse.0),
            &entities,
            &connections,
            query.reborrow(),
            &mut bodies,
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
    bodies: &mut BodyRequests,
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
    if moved.is_simulated() {
        let write = match change {
            MotionChange::Set(velocity) => BodyWrite::Velocity(velocity),
            MotionChange::Add(impulse) => BodyWrite::Impulse(impulse),
        };
        moved.request(write, bodies);
        return;
    }
    let velocity = match change {
        MotionChange::Set(velocity) => velocity,
        MotionChange::Add(impulse) => moved.velocity() + impulse,
    };
    if moved.client.kind == EntityType::Player {
        moved.approach_velocity(velocity);
    } else {
        moved.set_velocity(velocity);
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct MovedEntity {
    entity: Entity,
    pub(crate) client: &'static ClientEntity,
    pub(crate) motion: &'static mut Motion,
    data: &'static SyncedData,
    body: Option<&'static Body>,
    orb: Option<(&'static mut OrbTarget, &'static mut OrbTurn)>,
    velocity: Option<&'static mut TrackedVelocity>,
}

fn set_field<T, V: PartialEq>(
    component: Mut<'_, T>,
    field: impl FnOnce(&mut T) -> &mut V,
    value: V,
) {
    component.map_unchanged(field).set_if_neq(value);
}

#[derive(SystemParam)]
pub(crate) struct BodyRequests<'w> {
    messages: MessageWriter<'w, BodyRequest>,
    pending: ResMut<'w, PendingBodies>,
}

impl MovedEntityItem<'_, '_> {
    fn is_simulated(&self) -> bool {
        self.body.is_some()
    }

    fn request(&self, write: BodyWrite, bodies: &mut BodyRequests) {
        if let Some(body) = self.body {
            bodies.pending.push(self.entity, *body.state(), write);
        }
        bodies.messages.write(BodyRequest::new(self.entity, write));
    }

    pub(crate) fn current(&self, bodies: &BodyRequests) -> Placement {
        let current = self.motion.current;
        self.body.map_or(current, |body| {
            let body = bodies.pending.body(self.entity, *body.state());
            Placement::new(body.position, current.yaw, current.pitch)
        })
    }

    pub(crate) fn reference(&self, bodies: &BodyRequests) -> Placement {
        let current = self.current(bodies);
        match (self.is_simulated(), &self.orb) {
            (true, Some((orb, turn))) => {
                let rotation = turn.reference(current.rotation());
                Placement::new(
                    orb.reference(current.position),
                    rotation.yaw,
                    rotation.pitch,
                )
            }
            (true, None) => current,
            (false, _) => self.motion.interpolation.reference(current),
        }
    }

    fn teleport_write(&self, position: DVec3, request: BodyTeleport) -> BodyWrite {
        if self.orb.is_some() {
            BodyWrite::Position(position)
        } else {
            BodyWrite::Teleport(request)
        }
    }

    fn start_orb(&mut self, end: Option<DVec3>, rotation: Option<Rotation>, bodies: &BodyRequests) {
        let current = self.current(bodies);
        if let Some((orb, turn)) = self.orb.as_mut() {
            let position = end.unwrap_or(orb.reference(current.position));
            let rotation = rotation.unwrap_or(turn.reference(current.rotation()));
            let unchanged = orb.is_active()
                && orb.reference(current.position) == position
                && turn.reference(current.rotation()) == rotation;
            if unchanged {
                return;
            }
            orb.start(current.position, position);
            turn.start(current.rotation(), rotation);
        }
    }

    fn start_motion(&mut self, path: Option<PacketPath>, rotation: Option<Rotation>) {
        let length = self.client.interpolation_length(self.data);
        if let BodyData::TeleportDuration(_) = self.data.body {
            self.motion.replace_target(path, rotation, length);
        } else {
            self.motion.start(path, rotation, length);
        }
    }

    fn set_rotation(&mut self, rotation: Rotation) {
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

    pub(crate) fn update(
        &mut self,
        path: Option<PacketPath>,
        rotation: Option<Rotation>,
        bodies: &mut BodyRequests,
    ) {
        let end = path.as_ref().and_then(PacketPath::end);
        match (self.is_simulated(), self.orb.is_some()) {
            (true, true) => self.start_orb(end, rotation, bodies),
            (true, false) => {
                if let Some(end) = end {
                    self.request(BodyWrite::Position(end), bodies);
                }
                if let Some(rotation) = rotation {
                    self.set_rotation(rotation);
                }
            }
            (false, _) => {
                self.start_motion(path, rotation);
            }
        }
    }

    fn teleport_along(
        &mut self,
        placement: Placement,
        request: BodyTeleport,
        bodies: &mut BodyRequests,
    ) {
        match (self.is_simulated(), self.orb.is_some()) {
            (true, true) => {
                self.start_orb(Some(placement.position), Some(placement.rotation()), bodies);
                self.request(teleport_velocity(request), bodies);
            }
            (true, false) => {
                self.request(BodyWrite::Teleport(request), bodies);
                self.set_rotation(placement.rotation());
            }
            (false, _) => {
                self.start_motion(
                    Some(PacketPath::Linear(placement.position)),
                    Some(placement.rotation()),
                );
            }
        }
    }

    pub(crate) fn snap(
        &mut self,
        placement: Placement,
        previous_position: DVec3,
        body: BodyWrite,
        bodies: &mut BodyRequests,
    ) {
        if self.is_simulated() {
            self.request(body, bodies);
            self.set_rotation(placement.rotation());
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

    pub(crate) fn set_on_ground(&mut self, on_ground: bool, bodies: &mut BodyRequests) {
        if self.is_simulated() {
            self.request(BodyWrite::OnGround(on_ground), bodies);
        } else {
            set_field(
                self.motion.reborrow(),
                |motion| &mut motion.on_ground,
                on_ground,
            );
        }
    }

    pub(crate) fn velocity(&self) -> DVec3 {
        self.velocity
            .as_ref()
            .map_or(DVec3::ZERO, |velocity| velocity.value)
    }

    pub(crate) fn set_velocity(&mut self, value: DVec3) {
        if let Some(velocity) = self.velocity.as_mut() {
            set_field(velocity.reborrow(), |velocity| &mut velocity.value, value);
        }
    }

    pub(crate) fn approach_velocity(&mut self, target: DVec3) {
        if let Some(velocity) = self.velocity.as_mut() {
            let next = velocity.approaching(target);
            velocity.set_if_neq(next);
        }
    }
}

fn teleport_velocity(request: BodyTeleport) -> BodyWrite {
    let turns = Relative::VELOCITY_X
        | Relative::VELOCITY_Y
        | Relative::VELOCITY_Z
        | Relative::ROTATE_VELOCITY;
    if request.teleport.relative.intersects(turns) {
        BodyWrite::TeleportVelocity(request)
    } else {
        BodyWrite::Velocity(request.teleport.velocity)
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
