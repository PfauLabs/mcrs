use crate::ai_panic_causes::AiPanicCauses;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::change_detection::Mut;
use bevy_ecs::component::Component;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_control::BodyData;
use mcrs_minecraft_mob_control::BodyFlags;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::LookDefaults;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::SearchRequest;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::DamageCause;
use mcrs_minecraft_mob_view::DamageRecord;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_minecraft_path::Path;
use mcrs_voxel::BlockPos;

use crate::BlockGoalWorld;
use crate::ai_players::AiPlayers;
use crate::path_targets::PathTargets;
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
    navigation: Navigation,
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
                flags,
                idle_time: self.idle_time,
                damage,
                disabled: ControlFlags::NONE,
                path: self.navigation.progress(),
            },
            step,
        }
    }

    pub(crate) fn apply(&mut self, intents: &Intents, tick: u64) {
        if let Some(path) = &intents.path {
            self.navigation.apply(path, tick);
        }
        if let Some(look) = &intents.look {
            self.control.look(look);
        }
        if let Some(panic) = intents.panic {
            self.panic = panic;
        }
    }

    pub(crate) fn notice_changes(&mut self, body: &BodyState, changed: &[BlockPos], tick: u64) {
        self.navigation.notice_changes(body.position, changed, tick);
    }

    pub(crate) fn search_request(
        &mut self,
        world: &BlockGoalWorld<'_>,
        targets: &PathTargets<'_>,
        tick: u64,
        sensed: Sensed<'_>,
    ) -> Option<SearchRequest> {
        if !sensed.is_alive() || !can_update_path(world, sensed.body) {
            return None;
        }
        let navigation = &mut self.navigation;
        navigation.notice_position(sensed.body.position, sensed.size.width, tick);
        let target = navigation.target_to_compare(tick)?;
        navigation.compare(targets.locate(target), tick)
    }

    pub(crate) fn accept_path(
        &mut self,
        found: Option<&mut Path>,
        world: &BlockGoalWorld<'_>,
        tick: u64,
        sensed: Sensed<'_>,
        steering: &Steering,
    ) {
        let Some(input) = control_input(world, tick, sensed, steering) else {
            return;
        };
        self.navigation.accept(
            found,
            &input,
            |at| world.holds(at, BlockFlags::CAULDRON),
            |at| world.holds(at, BlockFlags::WATER),
        );
    }

    pub(crate) fn steer(
        &mut self,
        world: &BlockGoalWorld<'_>,
        tick: u64,
        sensed: Sensed<'_>,
        mut steering: Mut<'_, Steering>,
    ) {
        let Some(input) = control_input(world, tick, sensed, &steering) else {
            return;
        };
        let limits = sensed.head_limits;
        let defaults = LookDefaults {
            turn_speed: limits.turn_speed,
            pitch_limit: limits.pitch_limit,
        };
        let out = self.control.before_travel(
            &mut self.navigation,
            &input,
            &defaults,
            |at| world.holds(at, BlockFlags::WATER),
            |at| world.floor_level(at),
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
}

fn can_update_path(world: &BlockGoalWorld<'_>, body: &BodyState) -> bool {
    body.flags.on_ground || world.holds(BlockPos::from(body.position), BlockFlags::FLUID)
}

fn control_input(
    world: &BlockGoalWorld<'_>,
    tick: u64,
    sensed: Sensed<'_>,
    steering: &Steering,
) -> Option<ControlInput> {
    if !sensed.is_alive() {
        return None;
    }
    let position = sensed.body.position;
    let feet = BlockPos::from(position);
    let marks = [
        (sensed.body.flags.on_ground, BodyFlags::ON_GROUND),
        (world.holds(feet, BlockFlags::FLUID), BodyFlags::IN_LIQUID),
    ];
    Some(ControlInput {
        tick,
        position,
        rotations: *sensed.orientation,
        body: BodyData {
            width: sensed.size.width,
            eye_height: sensed.size.eye_height,
            step_height: sensed.attributes.value_or_default(Attribute::StepHeight) as f32,
            head_yaw_limit: sensed.head_limits.head_yaw_limit,
        },
        flags: marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(BodyFlags::NONE, |flags, (_, flag)| flags.union(flag)),
        sideways: steering.input.sideways,
        speed: steering.speed,
        movement_speed: sensed.attributes.value_or_default(Attribute::MovementSpeed),
        feet_block_top: world.feet_top(feet),
    })
}
