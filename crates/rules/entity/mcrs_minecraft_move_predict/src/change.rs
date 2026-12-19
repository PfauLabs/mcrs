use glam::DVec3;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_motion_state::SneakingSpeed;
use mcrs_minecraft_player_motion_state::SprintSpeed;
use mcrs_minecraft_player_motion_state::WalkingSpeed;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Change {
    Motion(DVec3),
    Impulse(DVec3),
    Abilities {
        may_fly: bool,
        flying: bool,
        flight_speed: f32,
    },
    Attributes {
        attributes: MotionAttributes,
        walking_speed: WalkingSpeed,
        sneaking_speed: SneakingSpeed,
        sprint_speed: SprintSpeed,
    },
    Effects(MotionEffects),
    Block {
        at: BlockPos,
        old: BlockStateId,
        new: BlockStateId,
    },
    BlockAck,
}

impl Change {
    pub(crate) fn apply(&self, state: &mut PlayerState) {
        match *self {
            Change::Motion(velocity) => state.body.velocity = velocity,
            Change::Impulse(impulse) => state.body.velocity += impulse,
            Change::Abilities {
                may_fly,
                flying,
                flight_speed,
            } => {
                state.may_fly = may_fly;
                state.flight0 = flying;
                state.flight_speed = flight_speed;
            }
            Change::Attributes {
                attributes,
                walking_speed,
                sneaking_speed,
                sprint_speed,
            } => {
                state.attributes = attributes;
                state.walking_speed = walking_speed;
                state.sneaking_speed = sneaking_speed;
                state.sprint_speed = sprint_speed;
            }
            Change::Effects(effects) => state.effects = effects,
            Change::Block { .. } | Change::BlockAck => {}
        }
    }
}
