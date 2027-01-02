use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::change_detection::Mut;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::LookDefaults;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::MobShape;
use mcrs_minecraft_mob_control::MobStateFlags;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_motion_state::Steering;
use mcrs_voxel::BlockPos;

use crate::MobBlocks;
use crate::walker::WalkerFacts;

pub(crate) fn steer(
    blocks: &MobBlocks<'_>,
    tick: u64,
    walker: &WalkerFacts<'_>,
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
    steering.set_if_neq(out);
}

pub(crate) fn control_input(
    blocks: &MobBlocks<'_>,
    tick: u64,
    walker: &WalkerFacts<'_>,
    steering: &Steering,
) -> ControlInput {
    let position = walker.state.position;
    let feet = BlockPos::from(position);
    let feet_block = blocks.state(feet);
    let has_step_top = !feet_block
        .flags
        .intersects(BlockFlags::DOOR | BlockFlags::FENCE);
    let mut flags = MobStateFlags::empty();
    flags.set(MobStateFlags::ON_GROUND, walker.state.flags.on_ground);
    flags.set(
        MobStateFlags::IN_LIQUID,
        walker.state.fluid.in_water() || walker.state.fluid.in_lava(),
    );
    flags.set(MobStateFlags::FLOATS, walker.floats);
    ControlInput {
        tick,
        position,
        rotations: walker.orientation,
        shape: MobShape {
            width: walker.size.width,
            eye_height: walker.size.eye_height,
            step_height: walker.step_height,
            head_yaw_limit: walker.head_limits.head_yaw_limit,
        },
        flags,
        sideways: steering.input.sideways,
        speed: steering.speed,
        movement_speed: walker.movement_speed,
        feet_block_top: has_step_top
            .then(|| f64::from(feet.y) + blocks.table.top_without_context(feet_block.class)),
    }
}
