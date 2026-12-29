use glam::DVec3;
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{SpinAttacking, UsingItem};
use mcrs_minecraft_entity_visual::{
    Equipment, Living, Motion, PlayerPoseTicks, SyncedData, VariantId, walk::WalkFrame,
};
use mcrs_minecraft_motion_state::{Age, OnGround};
use mcrs_minecraft_numeric as numeric;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_trig as trig;

use crate::arm_swing::ArmSwing;
use crate::render_flags::{RenderFlags, RenderFlagsQuery};
use crate::sleeping_bed::{SleepingBed, bed_y_rotation};
use crate::tick_velocity::TickVelocity;
use crate::warden_events::WardenEvents;

pub const TICKS_PER_SECOND: f32 = 20.0;
pub const MOVING_DISTANCE: f64 = 1e-5;

pub type RenderInputsQuery = (
    &'static EntityType,
    &'static Motion,
    &'static OnGround,
    &'static Age,
    Option<&'static Living>,
    &'static SyncedData,
    RenderFlagsQuery,
    Option<&'static Equipment>,
    Option<&'static PlayerPoseTicks>,
    Option<&'static TickVelocity>,
    Option<&'static SleepingBed>,
    Option<&'static ArmSwing>,
    Option<&'static WardenEvents>,
);

#[derive(Clone, Copy, Debug)]
pub struct RenderInputs<'a> {
    pub kind: &'a EntityType,
    pub motion: &'a Motion,
    pub on_ground: &'a OnGround,
    pub age: &'a Age,
    pub living: Option<&'a Living>,
    pub data: &'a SyncedData,
    pub flags: RenderFlags,
    pub equipment: Option<&'a Equipment>,
    pub pose_ticks: Option<&'a PlayerPoseTicks>,
    pub velocity: Option<&'a TickVelocity>,
    pub bed: Option<&'a SleepingBed>,
    pub swing: Option<&'a ArmSwing>,
    pub warden: Option<&'a WardenEvents>,
}

impl<'a>
    From<(
        &'a EntityType,
        &'a Motion,
        &'a OnGround,
        &'a Age,
        Option<&'a Living>,
        &'a SyncedData,
        (Option<&'a UsingItem>, Option<&'a SpinAttacking>),
        Option<&'a Equipment>,
        Option<&'a PlayerPoseTicks>,
        Option<&'a TickVelocity>,
        Option<&'a SleepingBed>,
        Option<&'a ArmSwing>,
        Option<&'a WardenEvents>,
    )> for RenderInputs<'a>
{
    fn from(
        (
            kind,
            motion,
            on_ground,
            age,
            living,
            data,
            flags,
            equipment,
            pose_ticks,
            velocity,
            bed,
            swing,
            warden,
        ): (
            &'a EntityType,
            &'a Motion,
            &'a OnGround,
            &'a Age,
            Option<&'a Living>,
            &'a SyncedData,
            (Option<&'a UsingItem>, Option<&'a SpinAttacking>),
            Option<&'a Equipment>,
            Option<&'a PlayerPoseTicks>,
            Option<&'a TickVelocity>,
            Option<&'a SleepingBed>,
            Option<&'a ArmSwing>,
            Option<&'a WardenEvents>,
        ),
    ) -> Self {
        Self {
            kind,
            motion,
            on_ground,
            age,
            living,
            data,
            flags: flags.into(),
            equipment,
            pose_ticks,
            velocity,
            bed,
            swing,
            warden,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameValues {
    pub partial_tick: f32,
    pub position: DVec3,
    pub eye_position: DVec3,
    pub clock: f32,
    pub body_yaw: f32,
    pub head_yaw: f32,
    pub relative_head_yaw: f32,
    pub pitch: f32,
    pub walk: WalkFrame,
    pub death_ticks: f32,
    pub hurt_time: u32,
    pub ground_speed: f64,
    pub vertical_speed: f64,
    pub position_delta: DVec3,
    pub moving: bool,
    pub on_ground: bool,
    pub in_water: bool,
    pub upside_down: bool,
    pub riding: bool,
    pub has_rider: bool,
    pub alive: bool,
    pub baby: bool,
    pub model_scale: f64,
    pub saddled: bool,
    pub pose: Pose,
    pub on_fire: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub invisible: bool,
    pub fall_flying: bool,
    pub spin_attacking: bool,
    pub using_item: bool,
    pub swim_amount: f32,
    pub fall_flying_ticks: u32,
    pub velocity: DVec3,
    pub tick_velocity_length_squared: f64,
    pub bed_y_rotation: f32,
    pub has_bed: bool,
    pub sleep_rotation: f32,
    pub variant: Option<VariantId>,
    pub attack_time: f32,
    pub sonic_boom: bool,
    pub seconds_since_vibration: Option<f32>,
}

impl FrameValues {
    #[must_use]
    pub fn life_time(&self) -> f32 {
        self.clock / TICKS_PER_SECOND
    }

    #[must_use]
    pub fn delta_time(&self, previous: Option<&FrameValues>) -> f32 {
        previous.map_or(0.0, |previous| {
            (self.clock - previous.clock) / TICKS_PER_SECOND
        })
    }
}

struct LivingFrame {
    body_yaw: f32,
    head_yaw: f32,
    walk: WalkFrame,
    death_ticks: f32,
    hurt_time: u32,
}

impl RenderInputs<'_> {
    fn living_frame(&self, partial_tick: f32, alive: bool) -> LivingFrame {
        let Some(living) = self.living else {
            let motion = self.motion;
            let yaw = trig::wrap_degrees(trig::alerp(
                partial_tick,
                motion.previous.yaw,
                motion.current.yaw,
            ));
            return LivingFrame {
                body_yaw: yaw,
                head_yaw: yaw,
                walk: WalkFrame::default(),
                death_ticks: 0.0,
                hurt_time: 0,
            };
        };
        LivingFrame {
            body_yaw: trig::wrap_degrees(trig::alerp(
                partial_tick,
                living.previous_body_yaw,
                living.body_yaw,
            )),
            head_yaw: trig::wrap_degrees(trig::alerp(
                partial_tick,
                living.previous_head_yaw,
                living.head_yaw,
            )),
            walk: if alive {
                living.walk.frame(partial_tick)
            } else {
                WalkFrame::default()
            },
            death_ticks: if living.death_time > 0 {
                living.death_time as f32 + partial_tick
            } else {
                0.0
            },
            hurt_time: living.hurt_time,
        }
    }

    #[must_use]
    pub fn frame(&self, partial_tick: f32) -> FrameValues {
        let motion = self.motion;
        let data = self.data;
        let position = motion.frame_position(partial_tick);
        let alive = !data.is_dying();
        let pitch = numeric::lerp(partial_tick, motion.previous.pitch, motion.current.pitch);
        let LivingFrame {
            body_yaw,
            head_yaw,
            walk,
            death_ticks,
            hurt_time,
        } = self.living_frame(partial_tick, alive);
        let eye_height = data.eye_height(*self.kind);
        let movement = motion.movement();
        let upside_down_sign = if data.upside_down { -1.0 } else { 1.0 };
        let bed = self
            .bed
            .and_then(|bed| bed.0)
            .filter(|_| data.pose == Pose::Sleeping);
        FrameValues {
            partial_tick,
            position,
            eye_position: position + DVec3::new(0.0, eye_height, 0.0),
            clock: self.age.get() as f32 + partial_tick,
            body_yaw,
            head_yaw,
            relative_head_yaw: upside_down_sign * trig::wrap_degrees(head_yaw - body_yaw),
            pitch: upside_down_sign * pitch,
            walk,
            death_ticks,
            hurt_time,
            ground_speed: movement.x.hypot(movement.z) * f64::from(TICKS_PER_SECOND),
            vertical_speed: movement.y * f64::from(TICKS_PER_SECOND),
            position_delta: movement,
            moving: movement.abs().max_element() > MOVING_DISTANCE,
            on_ground: self.on_ground.0,
            in_water: motion.in_water,
            upside_down: data.upside_down,
            riding: false,
            has_rider: false,
            alive,
            baby: data.baby,
            model_scale: data.scale,
            saddled: !data.baby && self.equipment.is_some_and(Equipment::is_saddled),
            pose: data.pose,
            on_fire: data.is_on_fire(FireImmune::of(*self.kind)),
            sneaking: data.is_sneaking(),
            sprinting: data.is_sprinting(),
            swimming: data.is_swimming(),
            invisible: data.is_invisible(),
            fall_flying: data.is_fall_flying(),
            spin_attacking: self.flags.spin_attacking,
            using_item: self.flags.using_item,
            swim_amount: self
                .pose_ticks
                .map_or(0.0, |ticks| ticks.frame_swim_amount(partial_tick)),
            fall_flying_ticks: self.pose_ticks.map_or(0, |ticks| ticks.fall_flying_ticks),
            velocity: self
                .velocity
                .map_or(DVec3::ZERO, |velocity| velocity.frame(partial_tick)),
            tick_velocity_length_squared: self
                .velocity
                .map_or(0.0, |velocity| velocity.current.length_squared()),
            bed_y_rotation: bed.and_then(bed_y_rotation).unwrap_or(body_yaw),
            has_bed: bed.is_some(),
            sleep_rotation: if data.pose == Pose::Sleeping {
                bed.and_then(bed_y_rotation)
                    .unwrap_or_else(|| self.living.map_or(motion.current.yaw, |held| held.body_yaw))
            } else {
                0.0
            },
            variant: data.variant,
            attack_time: self
                .swing
                .map_or(0.0, |swing| swing.frame_progress(*self.age, partial_tick)),
            sonic_boom: self
                .warden
                .is_some_and(|events| events.is_sonic_boom(*self.age)),
            seconds_since_vibration: self
                .warden
                .and_then(|events| events.frame_ticks_since_vibration(*self.age, partial_tick))
                .map(|ticks| ticks / TICKS_PER_SECOND),
        }
    }
}
