use crate::ai_panic_causes::AiPanicCauses;
use bevy_ecs::component::Component;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_control::BodyData;
use mcrs_minecraft_mob_control::BodyFlags;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::LookDefaults;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::DamageCause;
use mcrs_minecraft_mob_view::DamageRecord;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_minecraft_motion_state::fluid_jump_threshold;
use mcrs_voxel::BlockPos;

use crate::BlockGoalWorld;
use crate::ai_players::AiPlayers;
use crate::sensed::Sensed;

pub(crate) struct Observed {
    pub(crate) view: MobView,
    pub(crate) step: AiStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AiStep {
    Run { tick_count: u64 },
    Skip,
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct AiMemory {
    control: MobControl,
    idle_time: u32,
    seen: HitRecordState,
    panic: Panic,
}

impl AiMemory {
    pub(crate) fn observe<A>(
        &mut self,
        panic_causes: &AiPanicCauses<A>,
        players: &AiPlayers<'_, '_, '_>,
        rules: &AiRules,
        step: AiStep,
        sensed: Sensed<'_>,
    ) -> Observed {
        let position = sensed.body.position;
        let hits = sensed.hits.copied().unwrap_or_default();
        let struck_now = hits.strikes() != self.seen.strikes();
        self.seen = hits;
        let damage = hits.last().map(|hit| DamageRecord {
            tick: hit.tick,
            cause: if panic_causes.contains(u32::from(hit.damage_type)) {
                DamageCause::Panic
            } else {
                DamageCause::Other
            },
        });
        self.idle_time = if struck_now || players.qualified_within(position, rules.idle_reset_range)
        {
            0
        } else if step == AiStep::Skip {
            self.idle_time
        } else {
            self.idle_time.saturating_add(1)
        };
        let marks = [
            (sensed.is_alive(), MobFlags::ALIVE),
            (sensed.body.flags.on_ground, MobFlags::ON_GROUND),
            (self.panic == Panic::Panicking, MobFlags::IN_PANIC),
            (sensed.body.fluid.in_water(), MobFlags::IN_WATER),
            (sensed.body.fluid.in_lava(), MobFlags::IN_LAVA),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(MobFlags::NONE, |flags, (_, flag)| flags.union(flag));
        Observed {
            view: MobView {
                mob: sensed.id,
                key: sensed.key,
                position,
                eye_height: sensed.size.eye_height,
                water_height: sensed.body.fluid.water_height,
                jump_threshold: fluid_jump_threshold(sensed.size.eye_height),
                flags,
                idle_time: self.idle_time,
                damage,
                disabled: ControlFlags::NONE,
                path: self.control.applied(),
            },
            step,
        }
    }

    pub(crate) fn apply(&mut self, intents: &Intents) {
        self.control.apply(intents);
        if let Some(panic) = intents.panic {
            self.panic = panic;
        }
    }

    pub(crate) fn steer(
        &mut self,
        world: &BlockGoalWorld<'_>,
        rules: &AiRules,
        tick: u64,
        sensed: Sensed<'_>,
        holds_jump: bool,
        steering: &mut Steering,
    ) {
        let Some(&current) = sensed.orientation.filter(|_| sensed.is_alive()) else {
            return;
        };
        let limits = sensed.head_limits;
        let position = sensed.body.position;
        let fluid = &sensed.body.fluid;
        let marks = [
            (sensed.body.flags.on_ground, BodyFlags::ON_GROUND),
            (fluid.in_water() || fluid.in_lava(), BodyFlags::IN_LIQUID),
            (rules.floats, BodyFlags::CAN_FLOAT),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(BodyFlags::NONE, |flags, (_, flag)| flags.union(flag));
        let input = ControlInput {
            tick,
            position,
            rotations: current,
            body: BodyData {
                width: sensed.size.width,
                eye_height: sensed.size.eye_height,
                step_height: sensed.attributes.value_or_default(Attribute::StepHeight) as f32,
                head_yaw_limit: limits.head_yaw_limit,
            },
            flags,
            sideways: steering.input.sideways,
            speed: steering.speed,
            movement_speed: sensed.attributes.value_or_default(Attribute::MovementSpeed),
            feet_block_top: world.feet_top(BlockPos::from(position)),
        };
        let defaults = LookDefaults {
            turn_speed: limits.turn_speed,
            pitch_limit: limits.pitch_limit,
        };
        let out = self
            .control
            .before_travel(&input, &defaults, |at| world.has_floatable_fluid(at));
        if let Some(set) = out.steering {
            *steering = Steering {
                input: MoveInput {
                    sideways: set.sideways,
                    vertical: set.vertical,
                    forward: set.forward,
                },
                jump: set.jump || holds_jump,
                speed: set.speed,
                ..*steering
            };
        }
        steering.wanted = WantedRotation {
            yaw: out.yaw.unwrap_or(current.yaw),
            pitch: out.pitch.unwrap_or(current.pitch),
            head_yaw: out.head_yaw.unwrap_or(current.head_yaw),
        };
    }
}
