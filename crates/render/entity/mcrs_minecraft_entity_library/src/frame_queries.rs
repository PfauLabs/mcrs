use mcrs_minecraft_entity_animation::{
    EngineVariable, EntityProperties, EntityQuery, PropertyId, QuerySource,
};
use mcrs_minecraft_entity_visual_frame::{FrameValues, TICKS_PER_SECOND};
use mcrs_minecraft_pose::Pose;
use mcrs_molang::{Value, string_hash};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariantEntry {
    pub id: f32,
    pub climate: u64,
    pub identifier: u64,
    pub asset: u64,
    pub model: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct FrameQueries<'a> {
    pub frame: &'a FrameValues,
    pub variant: Option<VariantEntry>,
    pub time_of_day: f32,
    pub in_water: bool,
    pub properties: Option<&'a EntityProperties>,
    pub climate: Option<PropertyId>,
    pub age: Option<u32>,
}

impl FrameQueries<'_> {
    fn climate(&self, id: PropertyId) -> Option<Value> {
        let held = self.properties.is_some_and(|held| held.has(id));
        (self.climate == Some(id) && !held)
            .then_some(self.variant)
            .flatten()
            .map(|entry| Value::String(entry.climate))
    }

    fn flag(value: bool) -> Value {
        Value::Number(if value { 1.0 } else { 0.0 })
    }
}

impl QuerySource for FrameQueries<'_> {
    fn query(&self, query: EntityQuery) -> Option<Value> {
        let frame = self.frame;
        let empty = Value::String(string_hash(""));
        let value = match query {
            EntityQuery::LifeTime => Value::Number(frame.clock / TICKS_PER_SECOND),
            EntityQuery::FrameAlpha => Value::Number(frame.partial_tick),
            EntityQuery::TimeOfDay => Value::Number(self.time_of_day),
            EntityQuery::ModifiedDistanceMoved => Value::Number(frame.walk.position),
            EntityQuery::ModifiedMoveSpeed => Value::Number(frame.walk.speed),
            EntityQuery::GroundSpeed => Value::Number(frame.ground_speed as f32),
            EntityQuery::VerticalSpeed => Value::Number(frame.vertical_speed as f32),
            EntityQuery::IsMoving => Self::flag(frame.moving),
            EntityQuery::IsOnGround => Self::flag(frame.on_ground),
            EntityQuery::IsInWater => Self::flag(frame.in_water || self.in_water),
            EntityQuery::IsRiding => Self::flag(frame.riding),
            EntityQuery::HasRider => Self::flag(frame.has_rider),
            EntityQuery::TargetXRotation | EntityQuery::HeadXRotation(Some(0)) => {
                Value::Number(frame.pitch)
            }
            EntityQuery::TargetYRotation => Value::Number(frame.relative_head_yaw),
            EntityQuery::BodyYRotation => Value::Number(frame.body_yaw),
            EntityQuery::HeadYRotation(Some(0)) => Value::Number(frame.head_yaw),
            EntityQuery::IsBaby => Self::flag(frame.baby),
            EntityQuery::IsAlive => Self::flag(frame.alive),
            EntityQuery::HurtTime => Value::Number(frame.hurt_time as f32),
            EntityQuery::DeathTicks => Value::Number(frame.death_ticks),
            EntityQuery::Variant => Value::Number(self.variant.map_or(0.0, |entry| entry.id)),
            EntityQuery::VariantIdentifier => self
                .variant
                .map_or(empty, |entry| Value::String(entry.identifier)),
            EntityQuery::VariantAsset => self
                .variant
                .map_or(empty, |entry| Value::String(entry.asset)),
            EntityQuery::VariantModel => self
                .variant
                .map_or(empty, |entry| Value::String(entry.model)),
            EntityQuery::ModelScale => Value::Number(frame.model_scale as f32),
            EntityQuery::IsSaddled => Self::flag(frame.saddled),
            EntityQuery::Pose => Value::String(string_hash(pose_name(frame.pose))),
            EntityQuery::IsOnFire => Self::flag(frame.on_fire),
            EntityQuery::IsSneaking => Self::flag(frame.sneaking),
            EntityQuery::IsSprinting => Self::flag(frame.sprinting),
            EntityQuery::IsSwimming => Self::flag(frame.swimming),
            EntityQuery::IsInvisible => Self::flag(frame.invisible),
            EntityQuery::IsFallFlying => Self::flag(frame.fall_flying),
            EntityQuery::IsSpinAttacking => Self::flag(frame.spin_attacking),
            EntityQuery::IsUsingItem => Self::flag(frame.using_item),
            EntityQuery::SwimAmount => Value::Number(frame.swim_amount),
            EntityQuery::FallFlyingTicks => Value::Number(frame.fall_flying_ticks as f32),
            EntityQuery::VelocityX => Value::Number(frame.velocity.x as f32),
            EntityQuery::VelocityZ => Value::Number(frame.velocity.z as f32),
            EntityQuery::TickVelocityLengthSquared => {
                Value::Number(frame.tick_velocity_length_squared as f32)
            }
            EntityQuery::BedYRotation => Value::Number(frame.bed_y_rotation),
            EntityQuery::HasBed => Self::flag(frame.has_bed),
            EntityQuery::SleepRotation => Value::Number(frame.sleep_rotation),
            EntityQuery::PositionDelta(axis) => {
                let delta = frame.position_delta.to_array();
                let axis = axis.and_then(|axis| delta.get(usize::from(axis)));
                Value::Number(axis.map_or(0.0, |delta| *delta as f32))
            }
            EntityQuery::IsSleeping => Self::flag(frame.pose == Pose::Sleeping),
            EntityQuery::IsCrawling => Self::flag(frame.pose == Pose::Swimming && !frame.swimming),
            EntityQuery::IsGliding => Self::flag(frame.fall_flying),
            EntityQuery::IsCroaking => Self::flag(frame.pose == Pose::Croaking),
            EntityQuery::IsEatingMob => Self::flag(frame.pose == Pose::UsingTongue),
            EntityQuery::IsJumpGoalJumping => Self::flag(frame.pose == Pose::LongJumping),
            EntityQuery::IsEmerging => Self::flag(frame.pose == Pose::Emerging),
            EntityQuery::IsDigging => Self::flag(frame.pose == Pose::Digging),
            EntityQuery::IsRoaring => Self::flag(frame.pose == Pose::Roaring),
            EntityQuery::IsSniffing => Self::flag(frame.pose == Pose::Sniffing),
            EntityQuery::IsSonicBoom => Self::flag(frame.sonic_boom),
            EntityQuery::TimeSinceLastVibrationDetection => {
                Value::Number(frame.seconds_since_vibration.unwrap_or(NO_VIBRATION))
            }
            EntityQuery::Property(id) => self.climate(id).unwrap_or_else(|| {
                self.properties.map_or_else(
                    || id.default_value(),
                    |properties| properties.at_frame(id, self.age, frame.partial_tick),
                )
            }),
            EntityQuery::HasProperty(id) => Self::flag(id.is_some_and(|id| {
                self.climate(id).is_some() || self.properties.is_some_and(|held| held.has(id))
            })),
            _ => Value::Number(0.0),
        };
        Some(value)
    }

    fn engine_variable(&self, variable: EngineVariable) -> Option<f32> {
        let frame = self.frame;
        match variable {
            EngineVariable::AttackTime => Some(frame.attack_time),
            EngineVariable::GlidingSpeedValue => frame
                .fall_flying
                .then(|| gliding_speed_value(frame.tick_velocity_length_squared)),
            EngineVariable::SwimAmount => (!frame.fall_flying).then_some(frame.swim_amount),
            EngineVariable::DamageNearbyMobs => frame.spin_attacking.then_some(1.0),
            EngineVariable::PlayerXRotation => Some(frame.pitch),
            _ => None,
        }
    }
}

const NO_VIBRATION: f32 = -1.0;
const GLIDING_SPEED_SQUARED: f64 = 0.2;

fn gliding_speed_value(speed_squared: f64) -> f32 {
    (speed_squared / GLIDING_SPEED_SQUARED).powi(3).max(1.0) as f32
}

pub(crate) const fn follows_layer_change(query: EntityQuery) -> bool {
    matches!(
        query,
        EntityQuery::IsBaby
            | EntityQuery::IsAlive
            | EntityQuery::Variant
            | EntityQuery::VariantIdentifier
            | EntityQuery::VariantAsset
            | EntityQuery::VariantModel
            | EntityQuery::ModelScale
            | EntityQuery::IsSaddled
            | EntityQuery::Pose
            | EntityQuery::IsOnFire
            | EntityQuery::IsSneaking
            | EntityQuery::IsSprinting
            | EntityQuery::IsSwimming
            | EntityQuery::IsInvisible
            | EntityQuery::IsFallFlying
            | EntityQuery::IsSpinAttacking
            | EntityQuery::IsUsingItem
            | EntityQuery::IsSleeping
            | EntityQuery::IsCrawling
            | EntityQuery::IsGliding
            | EntityQuery::IsCroaking
            | EntityQuery::IsEatingMob
            | EntityQuery::IsJumpGoalJumping
            | EntityQuery::IsEmerging
            | EntityQuery::IsDigging
            | EntityQuery::IsRoaring
            | EntityQuery::IsSniffing
            | EntityQuery::IsRiding
            | EntityQuery::HasRider
            | EntityQuery::Property(_)
            | EntityQuery::HasProperty(_)
    )
}

const POSES: [(Pose, &str); 18] = [
    (Pose::Standing, "standing"),
    (Pose::FallFlying, "fall_flying"),
    (Pose::Sleeping, "sleeping"),
    (Pose::Swimming, "swimming"),
    (Pose::SpinAttack, "spin_attack"),
    (Pose::Crouching, "crouching"),
    (Pose::LongJumping, "long_jumping"),
    (Pose::Dying, "dying"),
    (Pose::Croaking, "croaking"),
    (Pose::UsingTongue, "using_tongue"),
    (Pose::Sitting, "sitting"),
    (Pose::Roaring, "roaring"),
    (Pose::Sniffing, "sniffing"),
    (Pose::Emerging, "emerging"),
    (Pose::Digging, "digging"),
    (Pose::Sliding, "sliding"),
    (Pose::Shooting, "shooting"),
    (Pose::Inhaling, "inhaling"),
];

#[must_use]
pub fn pose_name(pose: Pose) -> &'static str {
    POSES
        .iter()
        .find(|(candidate, _)| *candidate == pose)
        .map_or("standing", |(_, name)| name)
}

#[must_use]
pub fn pose_from_name(name: &str) -> Option<Pose> {
    POSES
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(pose, _)| *pose)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pose_name_names_its_pose_back() {
        for (pose, name) in POSES {
            assert_eq!(pose_name(pose), name);
            assert_eq!(pose_from_name(name), Some(pose));
        }
        assert_eq!(pose_from_name("floating"), None);
    }
}
