use crate::ai_panic_causes::AiPanicCauses;
use bevy_ecs::component::Component;
use mcrs_minecraft_damage::LastHit;
use mcrs_minecraft_engine_entity_motion_state::MobIntent;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_tick::EntityState;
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
use mcrs_minecraft_motion_state::Orientation;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_volume::BlockVolume;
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

#[derive(Component, Clone, Debug, PartialEq)]
pub struct AiBody {
    pub kind: &'static EntityTypeData,
    pub rules: &'static AiRules,
    pub control: MobControl,
    pub travelled: Option<ControlInput>,
    pub turned: Option<Orientation>,
    pub idle_time: u32,
    pub last_hit: Option<LastHit>,
    pub strikes: u16,
    pub hit_tick: Option<u64>,
    pub panic: Panic,
}

impl AiBody {
    #[must_use]
    pub fn new(kind: &'static EntityTypeData, rules: &'static AiRules) -> Option<Self> {
        let mob = kind.mob()?;
        Some(Self {
            kind,
            rules,
            control: MobControl::new(LookDefaults {
                turn_speed: mob.head_turn_speed,
                pitch_limit: mob.pitch_limit,
            }),
            travelled: None,
            turned: None,
            idle_time: 0,
            last_hit: None,
            strikes: 0,
            hit_tick: None,
            panic: Panic::Calm,
        })
    }

    pub(crate) fn observe<A>(
        &mut self,
        panic_causes: &AiPanicCauses<A>,
        players: &AiPlayers<'_, '_, '_>,
        tick: u64,
        id: EntityId,
        step: AiStep,
        sensed: Sensed<'_>,
    ) -> Observed {
        let state = sensed.state;
        let living = state.living.unwrap_or_default();
        let position = state.body.position;
        self.turned = self.travelled.take().map(|input| {
            self.control
                .after_travel(&input, position, living.orientation)
        });
        let hits = sensed.hits.copied().unwrap_or_default();
        let hit = hits.last();
        let strikes = hits.strikes();
        let hurt = hit.is_some() && hit != self.last_hit;
        self.last_hit = hit;
        let struck_now = strikes != self.strikes;
        self.strikes = strikes;
        if hurt {
            self.hit_tick = Some(tick.saturating_sub(1));
        }
        let damage = self.hit_tick.zip(hit).map(|(tick, hit)| DamageRecord {
            tick,
            cause: if panic_causes.contains(u32::from(hit.damage_type)) {
                DamageCause::Panic
            } else {
                DamageCause::Other
            },
        });
        let reach = self.rules.idle_reset_range;
        self.idle_time = if struck_now || players.qualified_within(position, reach) {
            0
        } else if step == AiStep::Skip {
            self.idle_time
        } else {
            self.idle_time.saturating_add(1)
        };
        let marks = [
            (sensed.is_alive(), MobFlags::ALIVE),
            (state.body.flags.on_ground, MobFlags::ON_GROUND),
            (self.panic == Panic::Panicking, MobFlags::IN_PANIC),
        ];
        let flags = marks
            .into_iter()
            .filter(|(set, _)| *set)
            .fold(MobFlags::NONE, |flags, (_, flag)| flags.union(flag));
        Observed {
            view: MobView {
                mob: id,
                key: state.key,
                position,
                eye_height: self.kind.eye_height,
                flags,
                idle_time: self.idle_time,
                damage,
                disabled: ControlFlags::NONE,
                path: self.control.applied(),
            },
            step,
        }
    }

    pub(crate) fn apply(&mut self, intents: &Intents, state: &EntityState) {
        self.control.apply(intents, state.body.position);
        if let Some(panic) = intents.panic {
            self.panic = panic;
        }
    }

    pub(crate) fn steer<V: BlockVolume>(
        &mut self,
        world: &BlockGoalWorld<'_, V>,
        tick: u64,
        sensed: Sensed<'_>,
    ) -> Option<MobIntent> {
        let state = sensed.state;
        let living = state.living.filter(|_| sensed.is_alive())?;
        let head_yaw_limit = self.kind.mob()?.head_yaw_limit;
        let position = state.body.position;
        let turned = self.turned.take();
        let on_ground = state.body.flags.on_ground;
        let input = ControlInput {
            tick,
            position,
            rotations: turned.unwrap_or(living.orientation),
            body: BodyData {
                width: self.kind.width,
                eye_height: self.kind.eye_height,
                step_height: living.attributes.step_height as f32,
                head_yaw_limit,
            },
            flags: if on_ground {
                BodyFlags::ON_GROUND
            } else {
                BodyFlags::NONE
            },
            sideways: living.input.sideways,
            speed: living.speed,
            movement_speed: living.attributes.movement_speed,
            feet_block_top: world.feet_top(BlockPos::from(position)),
        };
        let out = self.control.before_travel(&input);
        self.travelled = Some(input);
        let float_threshold = if f64::from(self.kind.eye_height) < 0.4 {
            0.0
        } else {
            0.4
        };
        let submerged = (state.body.in_water && state.body.water_height > float_threshold)
            || state.body.in_lava;
        let float_jump = submerged
            && (tick
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(u64::from(state.age))
                ^ (state.key.as_u128() as u64))
                % 5
                != 0;
        let steering = match (out.steering, float_jump) {
            (Some(steering), _) => Some(Steering {
                input: MoveInput {
                    sideways: steering.sideways,
                    vertical: steering.vertical,
                    forward: steering.forward,
                },
                jump: steering.jump || float_jump,
                speed: steering.speed,
            }),
            (None, true) => Some(Steering {
                input: MoveInput::default(),
                jump: true,
                speed: living.attributes.movement_speed as f32,
            }),
            (None, false) => None,
        };
        let intent = MobIntent {
            steering,
            yaw: out.yaw,
            pitch: out.pitch,
            head_yaw: out.head_yaw.or(turned.map(|turned| turned.head_yaw)),
            body_yaw: turned.map(|turned| turned.body_yaw),
        };
        Some(intent)
    }
}
