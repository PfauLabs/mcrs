use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::change_detection::Mut;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_mob_control::BodyData;
use mcrs_minecraft_mob_control::BodyFlags;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::LookDefaults;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_minecraft_pathfind::MobFlags;
use mcrs_voxel::BlockPos;

use crate::MobBlocks;
use crate::walker::WalkerBody;

pub(crate) fn steer(
    blocks: &MobBlocks<'_>,
    tick: u64,
    walker: &WalkerBody<'_>,
    navigation: &mut Navigation,
    walk: &mut PathWalk,
    control: &mut MobControl,
    mut steering: Mut<'_, Steering>,
) {
    let input = control_input(blocks, tick, walker, &steering);
    let limits = walker.head_limits;
    let defaults = LookDefaults {
        turn_speed: limits.turn_speed,
        pitch_limit: limits.pitch_limit,
    };
    let out = control.before_travel(
        navigation,
        walk,
        &input,
        &defaults,
        |at| blocks.holds(at, BlockFlags::WATER),
        |at| blocks.floor_level(at),
    );
    let mut next = *steering;
    if let Some(set) = out.steering {
        next = Steering {
            input: MoveInput {
                sideways: set.sideways,
                vertical: set.vertical,
                forward: set.forward,
            },
            jump: set.jump,
            speed: set.speed,
            ..next
        };
    }
    let current = input.rotations;
    next.wanted = WantedRotation {
        yaw: out.yaw.unwrap_or(current.yaw),
        pitch: out.pitch.unwrap_or(current.pitch),
        head_yaw: out.head_yaw.unwrap_or(current.head_yaw),
    };
    steering.set_if_neq(next);
}

pub(crate) fn control_input(
    blocks: &MobBlocks<'_>,
    tick: u64,
    walker: &WalkerBody<'_>,
    steering: &Steering,
) -> ControlInput {
    let position = walker.body.position;
    let feet = BlockPos::from(position);
    let feet_block = blocks.state(feet);
    let has_step_top = !feet_block
        .flags
        .intersects(BlockFlags::DOOR | BlockFlags::FENCE);
    let marks = [
        (walker.body.flags.on_ground, BodyFlags::ON_GROUND),
        (walker.in_liquid(), BodyFlags::IN_LIQUID),
        (
            walker.path_flags.contains(MobFlags::FLOAT) && walker.body.fluid.in_water(),
            BodyFlags::FLOATS,
        ),
    ];
    ControlInput {
        tick,
        position,
        rotations: walker.orientation,
        body: BodyData {
            width: walker.size.width,
            eye_height: walker.size.eye_height,
            step_height: walker.step_height,
            head_yaw_limit: walker.head_limits.head_yaw_limit,
        },
        flags: marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(BodyFlags::NONE, |flags, (_, flag)| flags.union(flag)),
        sideways: steering.input.sideways,
        speed: steering.speed,
        movement_speed: walker.movement_speed,
        feet_block_top: has_step_top
            .then(|| f64::from(feet.y) + blocks.table.top_without_context(feet_block.class)),
    }
}
