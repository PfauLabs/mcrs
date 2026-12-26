use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_pose::Pose;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionAttributes {
    pub gravity: f64,
    pub step_height: f64,
    pub jump_strength: f64,
    pub scale: f64,
    pub movement_efficiency: f64,
    pub water_movement_efficiency: f64,
    pub bounciness: f64,
    pub friction_modifier: f64,
    pub air_drag_modifier: f64,
}

impl MotionAttributes {
    #[must_use]
    pub fn of(instances: &AttributeInstances) -> Self {
        let value = |attribute| instances.value_or_default(attribute);
        Self {
            gravity: value(Attribute::Gravity),
            step_height: value(Attribute::StepHeight),
            jump_strength: value(Attribute::JumpStrength),
            scale: value(Attribute::Scale),
            movement_efficiency: value(Attribute::MovementEfficiency),
            water_movement_efficiency: value(Attribute::WaterMovementEfficiency),
            bounciness: value(Attribute::Bounciness),
            friction_modifier: value(Attribute::FrictionModifier),
            air_drag_modifier: value(Attribute::AirDragModifier),
        }
    }

    #[must_use]
    pub fn player_dimensions(&self, pose: Pose) -> Dimensions {
        pose.player_dimensions().scaled(self.scale as f32)
    }
}

impl Default for MotionAttributes {
    fn default() -> Self {
        Self {
            gravity: 0.08,
            step_height: 0.6,
            jump_strength: f64::from(0.42_f32),
            scale: 1.0,
            movement_efficiency: 0.0,
            water_movement_efficiency: 0.0,
            bounciness: 0.0,
            friction_modifier: 1.0,
            air_drag_modifier: 1.0,
        }
    }
}
