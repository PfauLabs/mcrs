use crate::attribute_changed::AttributeChanged;
use crate::mob_attributes::MobAttributes;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Query;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_tick::Rest;
use mcrs_minecraft_motion_state::MotionAttributes;

pub(crate) fn project_motion(
    mut changed: MessageReader<AttributeChanged>,
    mut mobs: Query<(&Mob, &MobAttributes, &mut MotionState)>,
) {
    for change in changed.read() {
        let Some(field) = motion_field(change.attribute) else {
            continue;
        };
        let Ok((mob, attributes, mut state)) = mobs.get_mut(change.target) else {
            continue;
        };
        let Some(value) = attributes.value(mob.kind.entity_type, change.attribute) else {
            continue;
        };
        let motion = &mut state.bypass_change_detection().0;
        let Some(living) = motion.living.as_mut() else {
            continue;
        };
        let slot = field(&mut living.attributes);
        if *slot != value {
            *slot = value;
            motion.rest = Rest::Awake;
            state.set_changed();
        }
    }
}

pub(crate) fn motion_field(attribute: Attribute) -> Option<fn(&mut MotionAttributes) -> &mut f64> {
    let field: fn(&mut MotionAttributes) -> &mut f64 = match attribute {
        Attribute::Gravity => |attributes| &mut attributes.gravity,
        Attribute::StepHeight => |attributes| &mut attributes.step_height,
        Attribute::MovementSpeed => |attributes| &mut attributes.movement_speed,
        Attribute::JumpStrength => |attributes| &mut attributes.jump_strength,
        Attribute::Scale => |attributes| &mut attributes.scale,
        Attribute::SneakingSpeed => |attributes| &mut attributes.sneaking_speed,
        Attribute::MovementEfficiency => |attributes| &mut attributes.movement_efficiency,
        Attribute::WaterMovementEfficiency => {
            |attributes| &mut attributes.water_movement_efficiency
        }
        Attribute::Bounciness => |attributes| &mut attributes.bounciness,
        Attribute::FrictionModifier => |attributes| &mut attributes.friction_modifier,
        Attribute::AirDragModifier => |attributes| &mut attributes.air_drag_modifier,
        _ => return None,
    };
    Some(field)
}
