use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_pose::Pose;

use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::QueryEntity;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoseInputs {
    pub current: Pose,
    pub entity: QueryEntity,
    pub scale: f32,
    pub sleeping: bool,
    pub swimming: bool,
    pub fall_flying: bool,
    pub spin_attack: bool,
    pub shift: bool,
    pub flight: bool,
    pub spectator: bool,
    pub passenger: bool,
}

pub fn select_pose<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    inputs: &PoseInputs,
    scratch: &mut Scratch,
) -> Pose {
    let desired = desired_pose(inputs);
    let has_room = !collides(view, inputs, desired, scratch);
    if has_room && holds_swimming(desired) {
        return desired;
    }
    if collides(view, inputs, Pose::Swimming, scratch) {
        return inputs.current;
    }
    if has_room || inputs.spectator || inputs.passenger {
        return desired;
    }
    if !collides(view, inputs, Pose::Crouching, scratch) {
        return Pose::Crouching;
    }
    Pose::Swimming
}

fn holds_swimming(pose: Pose) -> bool {
    let [pose, swimming] = [pose, Pose::Swimming].map(Pose::player_dimensions);
    pose.width >= swimming.width && pose.height >= swimming.height
}

fn desired_pose(inputs: &PoseInputs) -> Pose {
    if inputs.sleeping {
        Pose::Sleeping
    } else if inputs.swimming {
        Pose::Swimming
    } else if inputs.fall_flying {
        Pose::FallFlying
    } else if inputs.spin_attack {
        Pose::SpinAttack
    } else if inputs.shift && !inputs.flight {
        Pose::Crouching
    } else {
        Pose::Standing
    }
}

fn collides<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    inputs: &PoseInputs,
    pose: Pose,
    scratch: &mut Scratch,
) -> bool {
    let dimensions = pose.player_dimensions().scaled(inputs.scale);
    pose_box_collides(view, &inputs.entity, dimensions, scratch)
}

pub(crate) fn pose_box_collides<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    entity: &QueryEntity,
    dimensions: Dimensions,
    scratch: &mut Scratch,
) -> bool {
    let bounds = pose_bounds(entity, dimensions);
    intersects(view, entity, bounds, &mut scratch.entities)
}

pub(crate) fn pose_bounds(entity: &QueryEntity, dimensions: Dimensions) -> Aabb {
    Aabb::of_entity(entity.position, dimensions.width, dimensions.height).deflate(COLLISION)
}
