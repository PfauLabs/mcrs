use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity_data::{ReceivedData, ReceivedEntity, ReceivedTarget};
use mcrs_minecraft_engine_mob_attributes::{Attributes, attribute_value};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::{
    BodyState, FallDistance, FluidContact, MoveFlags, OnGround, Transform as PhysicsTransform,
    Velocity,
};
use mcrs_minecraft_player_motion_state::{PlayerState, Teleport, teleported};
use mcrs_minecraft_pose::{Dimensions, Pose};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;
use mcrs_voxel::BlockPos;

use crate::local_player::{LastSentInput, LastSentMovement, Sprint};
use mcrs_minecraft_client_session::{
    AcceptedEntityData, JoinedGame, LocalPlayer, LocalPlayerSpawned, initial_entity_data,
};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct LocalMotion {
    pub pose: Pose,
    pub jump_delay: u8,
    pub sprint_timer: u8,
    pub jump_timer: u8,
    pub shift0: bool,
    pub jump0: bool,
    pub forward0: f32,
    pub flight0: bool,
    pub crouching: bool,
    pub swimming: bool,
    pub in_powder_snow0: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub below_collision: bool,
    pub minor_collision: bool,
    pub support: Option<BlockPos>,
    pub support_missed: bool,
    pub stuck: DVec3,
}

impl LocalMotion {
    #[must_use]
    pub fn of(state: &PlayerState) -> Self {
        let PlayerState {
            key: _,
            body:
                BodyState {
                    position: _,
                    velocity: _,
                    flags:
                        MoveFlags {
                            on_ground: _,
                            horizontal_collision,
                            vertical_collision,
                            below_collision,
                            minor_collision,
                        },
                    support,
                    support_missed,
                    fall_distance: _,
                    stuck,
                    fluid: _,
                },
            pose,
            jump_delay,
            sprint_timer,
            jump_timer,
            shift0,
            jump0,
            forward0,
            sprint0: _,
            flight0,
            crouching,
            swimming,
            item_use: _,
            attributes: _,
            walking_speed: _,
            sneaking_speed: _,
            sprint_speed: _,
            effects: _,
            may_fly: _,
            flight_speed: _,
            in_powder_snow0,
        } = *state;
        Self {
            pose,
            jump_delay,
            sprint_timer,
            jump_timer,
            shift0,
            jump0,
            forward0,
            flight0,
            crouching,
            swimming,
            in_powder_snow0,
            horizontal_collision,
            vertical_collision,
            below_collision,
            minor_collision,
            support,
            support_missed,
            stuck,
        }
    }

    #[must_use]
    pub fn state(
        &self,
        position: DVec3,
        velocity: Velocity,
        on_ground: OnGround,
        fall_distance: FallDistance,
        fluid: FluidContact,
        sprint: Sprint,
    ) -> PlayerState {
        PlayerState {
            body: BodyState {
                position,
                velocity: velocity.0,
                flags: MoveFlags {
                    on_ground: on_ground.0,
                    horizontal_collision: self.horizontal_collision,
                    vertical_collision: self.vertical_collision,
                    below_collision: self.below_collision,
                    minor_collision: self.minor_collision,
                },
                support: self.support,
                support_missed: self.support_missed,
                fall_distance: fall_distance.0,
                stuck: self.stuck,
                fluid,
            },
            pose: self.pose,
            jump_delay: self.jump_delay,
            sprint_timer: self.sprint_timer,
            jump_timer: self.jump_timer,
            shift0: self.shift0,
            jump0: self.jump0,
            forward0: self.forward0,
            sprint0: sprint.active,
            flight0: self.flight0,
            crouching: self.crouching,
            swimming: self.swimming,
            in_powder_snow0: self.in_powder_snow0,
            ..PlayerState::new(position)
        }
    }

    pub(crate) fn spawned(mode: GameMode) -> Self {
        Self {
            flight0: mode.always_flies(),
            ..Self::default()
        }
    }
}

#[must_use]
pub fn local_dimensions(
    motion: Option<&LocalMotion>,
    attributes: Option<&Attributes>,
) -> Dimensions {
    motion
        .map_or(Pose::Standing, |motion| motion.pose)
        .player_dimensions()
        .scaled(attribute_value(attributes, Attribute::Scale) as f32)
}

pub fn teleport_local_player(
    teleport: &Teleport,
    mut transform: Mut<PhysicsTransform>,
    mut velocity: Mut<Velocity>,
) {
    let landed = teleported(
        transform.translation,
        velocity.0,
        transform.rotation.into(),
        teleport,
    );
    transform.set_if_neq(PhysicsTransform {
        translation: landed.position,
        rotation: landed.rotation,
    });
    velocity.set_if_neq(Velocity(landed.velocity));
}

pub(crate) fn on_set_entity_data(
    event: On<AcceptedEntityData>,
    connections: Query<&JoinedGame>,
    received: Res<ReceivedData>,
    mut player: Query<(Entity, &mut LocalMotion), With<LocalPlayer>>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let own = JoinedGame::is_own_player(&connections, event.entity, packet.entity_id.0);
    if !own {
        return;
    }
    let Ok((id, motion)) = player.single_mut() else {
        return;
    };
    let entries = &packet.metadata.0;
    received.receive(
        EntityType::Player,
        entries,
        &mut ReceivedEntity::new(ReceivedTarget::Own, commands.entity(id)),
    );
    let sent_pose = entries
        .iter()
        .rev()
        .find_map(|entry| match (entry.index, &entry.value) {
            (POSE, MetaDataValue::Pose(pose)) => Some(*pose),
            _ => None,
        });
    if let Some(pose) = sent_pose {
        motion
            .map_unchanged(|motion| &mut motion.pose)
            .set_if_neq(pose);
    }
}

pub(crate) fn on_local_player_spawned(
    event: On<LocalPlayerSpawned>,
    player: Query<&PlayerGameMode>,
    mut commands: Commands,
) {
    if let Ok(mode) = player.get(event.entity) {
        let mut player = commands.entity(event.entity);
        player.insert((
            LocalMotion::spawned(mode.0),
            Velocity::default(),
            OnGround::default(),
            FallDistance::default(),
            FluidContact::default(),
            LastSentInput::default(),
            LastSentMovement::default(),
        ));
        if !event.spawn.kept().entity_data() {
            player.insert(initial_entity_data());
        }
    }
}
