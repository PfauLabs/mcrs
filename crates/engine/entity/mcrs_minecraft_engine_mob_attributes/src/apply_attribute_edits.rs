use core::fmt::Display;
use core::mem;

use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::system::{Query, ResMut};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::{AttributeInstances, InstanceChange};

use crate::attribute_changed::AttributeChanged;
use crate::attribute_edit::{AttributeEdit, AttributeEditKind};
use crate::attributes::Attributes;

pub(crate) fn apply_attribute_edits(
    mut edits: ResMut<Messages<AttributeEdit>>,
    mut changed: MessageWriter<AttributeChanged>,
    mut targets: Query<&mut Attributes>,
) {
    for edit in edits.drain() {
        let Ok(attributes) = targets.get_mut(edit.target) else {
            continue;
        };
        apply(attributes, &edit, &mut changed);
    }
}

fn apply(
    mut attributes: Mut<Attributes>,
    edit: &AttributeEdit,
    changed: &mut MessageWriter<AttributeChanged>,
) {
    let target = edit.target;
    let instances = &mut attributes.bypass_change_detection().instances;
    let mut change = InstanceChange::Unchanged;
    let mut report = |attribute: Attribute| {
        change = InstanceChange::Changed;
        changed.write(AttributeChanged { target, attribute });
    };
    match &edit.kind {
        AttributeEditKind::Instance { attribute, edit } => {
            match instances.apply(*attribute, edit) {
                Ok(InstanceChange::Changed) => report(*attribute),
                Ok(InstanceChange::Unchanged) => {}
                Err(error) => warn_failed(target, *attribute, &error),
            }
        }
        AttributeEditKind::Replace(received) => {
            if instances.replace(received) == InstanceChange::Changed {
                report(received.attribute());
            }
        }
        AttributeEditKind::ClearModifiers => {
            for attribute in instances.bases().attributes() {
                if instances.clear_modifiers(attribute) == Ok(InstanceChange::Changed) {
                    report(attribute);
                }
            }
        }
        AttributeEditKind::Reset => {
            let bases = instances.bases();
            let old = mem::replace(instances, AttributeInstances::new(bases));
            for instance in old.set().instances() {
                report(instance.attribute());
            }
        }
    }
    if change == InstanceChange::Changed {
        attributes.set_changed();
    }
}

fn warn_failed(target: Entity, attribute: Attribute, error: &impl Display) {
    tracing::warn!(
        ?target,
        ?attribute,
        %error,
        "an attribute edit failed and the instance is unchanged",
    );
}
