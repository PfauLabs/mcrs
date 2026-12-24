use glam::DVec3;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::BodyData;
use mcrs_minecraft_mob_control::BodyFlags;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::Follower;
use mcrs_minecraft_mob_control::FollowerStep;
use mcrs_minecraft_mob_control::LookDefaults;
use mcrs_minecraft_mob_control::PathResult;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_voxel::BlockPos;

pub(super) const PIG_LOOK: LookDefaults = LookDefaults {
    turn_speed: HeadLimits::DEFAULT.turn_speed,
    pitch_limit: HeadLimits::DEFAULT.pitch_limit,
};

const PIG: BodyData = BodyData {
    width: EntitySize::of(EntityType::Pig).width,
    eye_height: EntitySize::of(EntityType::Pig).eye_height,
    step_height: 0.6,
    head_yaw_limit: HeadLimits::DEFAULT.head_yaw_limit,
};

pub(super) fn input(position: DVec3) -> ControlInput {
    ControlInput {
        tick: 0,
        position,
        rotations: OrientationState::default(),
        body: PIG,
        flags: BodyFlags::ON_GROUND,
        sideways: 0.0,
        speed: 0.0,
        movement_speed: 0.25,
        feet_block_top: None,
    }
}

pub(super) fn path(positions: impl IntoIterator<Item = BlockPos>) -> Path {
    let mut path = Path::default();
    path.status = PathStatus::Reached;
    for position in positions {
        let mut node = Node::new(position);
        node.kind = PathType::Walkable;
        path.target = position;
        path.nodes.push(node);
    }
    path
}

pub(super) fn following(mut route: Path, input: &ControlInput) -> Follower {
    let mut follower = Follower::default();
    follower.accept(
        PathResult::Search(&mut route),
        1.0,
        input,
        |_| false,
        |_| false,
    );
    follower
}

pub(super) fn step(follower: &mut Follower, input: &ControlInput) -> FollowerStep {
    follower.step(input, |_| false, |_| None)
}
