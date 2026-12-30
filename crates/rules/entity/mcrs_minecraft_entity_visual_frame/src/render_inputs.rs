#[cfg(feature = "bevy")]
use bevy_ecs::query::{Changed, Or};
use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
#[cfg(feature = "bevy")]
use mcrs_minecraft_entity_value::{Baby, EntityScale};
use mcrs_minecraft_entity_value::{ShownHealth, VariantId};
use mcrs_minecraft_entity_visual::{
    DrawnAt, DrawnAtRow, EntityForm, EntityFormRow, Equipment, KindTicks, Living, Motion,
    PlayerPoseTicks, entity_size, walk::WalkFrame,
};
#[cfg(feature = "bevy")]
use mcrs_minecraft_entity_visual::{DrawnAtQuery, EntityFormQuery};
use mcrs_minecraft_motion_state::{Age, OnGround, Transform};
use mcrs_minecraft_numeric as numeric;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_trig as trig;

use crate::arm_swing::ArmSwing;
use crate::in_water::InWater;
#[cfg(feature = "bevy")]
use crate::render_flags::RenderFlagsChanged;
use crate::render_flags::{RenderFlags, RenderFlagsQuery, RenderFlagsRow, draws_fire};
use crate::sleeping_bed::{SleepingBed, bed_y_rotation};
use crate::tick_velocity::TickVelocity;
use crate::warden_events::WardenEvents;

pub const TICKS_PER_SECOND: f32 = 20.0;
pub const MOVING_DISTANCE: f64 = 1e-5;

#[cfg(feature = "bevy")]
pub type RenderInputsQuery = (
    &'static EntityType,
    (
        DrawnAtQuery,
        &'static Motion,
        &'static KindTicks,
        Option<&'static InWater>,
    ),
    &'static OnGround,
    &'static Age,
    Option<&'static Living>,
    Option<&'static ShownHealth>,
    EntityFormQuery,
    Option<&'static VariantId>,
    RenderFlagsQuery,
    Option<&'static Equipment>,
    Option<&'static PlayerPoseTicks>,
    Option<&'static TickVelocity>,
    Option<&'static SleepingBed>,
    Option<&'static ArmSwing>,
    Option<&'static WardenEvents>,
);

#[cfg(feature = "bevy")]
pub type RenderStateChanged = Or<(
    RenderFlagsChanged,
    Changed<Pose>,
    Changed<Baby>,
    Changed<EntityScale>,
    Changed<VariantId>,
    Changed<ShownHealth>,
)>;

#[derive(Clone, Copy, Debug)]
pub struct RenderInputs<'a> {
    pub kind: &'a EntityType,
    pub transform: Transform,
    pub motion: &'a Motion,
    pub ticks: &'a KindTicks,
    pub in_water: bool,
    pub on_ground: &'a OnGround,
    pub age: &'a Age,
    pub living: Option<&'a Living>,
    pub health: ShownHealth,
    pub form: EntityForm,
    pub variant: Option<VariantId>,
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
        (
            DrawnAtRow<'a>,
            &'a Motion,
            &'a KindTicks,
            Option<&'a InWater>,
        ),
        &'a OnGround,
        &'a Age,
        Option<&'a Living>,
        Option<&'a ShownHealth>,
        EntityFormRow<'a>,
        Option<&'a VariantId>,
        RenderFlagsRow<'a>,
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
            (drawn_at, motion, ticks, in_water),
            on_ground,
            age,
            living,
            health,
            form,
            variant,
            flags,
            equipment,
            pose_ticks,
            velocity,
            bed,
            swing,
            warden,
        ): (
            &'a EntityType,
            (
                DrawnAtRow<'a>,
                &'a Motion,
                &'a KindTicks,
                Option<&'a InWater>,
            ),
            &'a OnGround,
            &'a Age,
            Option<&'a Living>,
            Option<&'a ShownHealth>,
            EntityFormRow<'a>,
            Option<&'a VariantId>,
            RenderFlagsRow<'a>,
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
            transform: DrawnAt::from(drawn_at).0,
            motion,
            ticks,
            in_water: in_water.is_some_and(|in_water| in_water.0),
            on_ground,
            age,
            living,
            health: health.copied().unwrap_or_default(),
            form: form.into(),
            variant: variant.copied(),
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
            let yaw = trig::wrap_degrees(trig::alerp(
                partial_tick,
                self.motion.previous.rotation.yaw(),
                self.transform.rotation.yaw(),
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
            body_yaw: living.body_yaw_at(partial_tick),
            head_yaw: living.head_yaw_at(partial_tick),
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
        let form = self.form;
        let position = motion.frame_position(&self.transform, partial_tick);
        let alive = !self.health.is_dying();
        let pitch = numeric::lerp(
            partial_tick,
            motion.previous.rotation.pitch(),
            self.transform.rotation.pitch(),
        );
        let LivingFrame {
            body_yaw,
            head_yaw,
            walk,
            death_ticks,
            hurt_time,
        } = self.living_frame(partial_tick, alive);
        let eye_height = f64::from(entity_size(*self.kind, form, self.ticks).eye_height);
        let movement = motion.movement(&self.transform);
        let upside_down_sign = if self.flags.upside_down { -1.0 } else { 1.0 };
        let bed = self
            .bed
            .and_then(|bed| bed.0)
            .filter(|_| form.pose == Pose::Sleeping);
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
            in_water: self.in_water,
            upside_down: self.flags.upside_down,
            riding: false,
            has_rider: false,
            alive,
            baby: form.baby.0,
            model_scale: form.scale.0,
            saddled: !form.baby.0 && self.equipment.is_some_and(Equipment::is_saddled),
            pose: form.pose,
            on_fire: draws_fire(*self.kind, self.flags.on_fire),
            sneaking: self.flags.sneaking,
            sprinting: self.flags.sprinting,
            swimming: self.flags.swimming,
            invisible: self.flags.invisible,
            fall_flying: self.flags.fall_flying,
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
            sleep_rotation: if form.pose == Pose::Sleeping {
                bed.and_then(bed_y_rotation).unwrap_or_else(|| {
                    self.living
                        .map_or(self.transform.rotation.yaw(), |held| held.body_yaw)
                })
            } else {
                0.0
            },
            variant: self.variant,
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
