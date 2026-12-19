use crate::attribute_changed::AttributeChanged;
use crate::attributes::Attributes;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_tick::Rest;
use mcrs_minecraft_motion_state::MotionAttributes;

pub(crate) fn project_motion(
    mut changed: MessageReader<AttributeChanged>,
    mut mobs: Query<(&Attributes, &mut MotionState), With<Mob>>,
) {
    for change in changed.read() {
        let Some(field) = MotionAttributes::field(change.attribute) else {
            continue;
        };
        let Ok((attributes, mut state)) = mobs.get_mut(change.target) else {
            continue;
        };
        let Some(value) = attributes.instances().value(change.attribute) else {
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
