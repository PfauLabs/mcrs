use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_attribute::{AttributeError, AttributeInstances, InstanceChange};

use crate::attribute_changed::AttributeChanged;
use crate::attribute_edit::AttributeEdit;
use crate::mob_attributes::MobAttributes;

pub(crate) fn apply_attribute_edits(
    mut edits: MessageReader<AttributeEdit>,
    mut changed: MessageWriter<AttributeChanged>,
    mut mobs: Query<(&Mob, &mut MobAttributes)>,
    mut instances: Query<&mut AttributeInstances>,
) {
    for edit in edits.read() {
        let result = if let Ok((mob, attributes)) = mobs.get_mut(edit.target) {
            edit_mob(mob, attributes, edit)
        } else if let Ok(target) = instances.get_mut(edit.target) {
            edit_instances(target, edit)
        } else {
            continue;
        };
        let change = match result {
            Ok(change) => change,
            Err(error) => {
                tracing::warn!(
                    target = ?edit.target,
                    attribute = ?edit.attribute,
                    %error,
                    "an attribute edit failed and the instance is unchanged",
                );
                continue;
            }
        };
        if change == InstanceChange::Changed {
            changed.write(AttributeChanged {
                target: edit.target,
                attribute: edit.attribute,
            });
        }
    }
}

fn edit_mob(
    mob: &Mob,
    attributes: Mut<MobAttributes>,
    edit: &AttributeEdit,
) -> Result<InstanceChange, AttributeError> {
    let Some(bases) = mcrs_minecraft_entity::attribute_bases(mob.kind.entity_type) else {
        return Err(AttributeError::NotInSet);
    };
    apply_marking_change(attributes, |attributes| {
        edit.edit.apply(&mut attributes.0, bases, edit.attribute)
    })
}

fn edit_instances(
    instances: Mut<AttributeInstances>,
    edit: &AttributeEdit,
) -> Result<InstanceChange, AttributeError> {
    apply_marking_change(instances, |instances| {
        instances.apply(edit.attribute, &edit.edit)
    })
}

fn apply_marking_change<T>(
    mut target: Mut<T>,
    apply: impl FnOnce(&mut T) -> Result<InstanceChange, AttributeError>,
) -> Result<InstanceChange, AttributeError> {
    let change = apply(target.bypass_change_detection())?;
    if change == InstanceChange::Changed {
        target.set_changed();
    }
    Ok(change)
}
