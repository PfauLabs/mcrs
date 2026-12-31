use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Commands;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::{AttributeSnapshot, InstanceEdit, ReceivedInstance};
use tracing::warn;

#[derive(EntityEvent, Clone, Debug, PartialEq)]
pub struct AttributeEdit {
    #[event_target]
    pub target: Entity,
    pub kind: AttributeEditKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AttributeEditKind {
    Instance {
        attribute: Attribute,
        edit: InstanceEdit,
    },
    Replace(ReceivedInstance),
    ClearModifiers,
    Reset,
}

impl AttributeEdit {
    #[must_use]
    pub const fn instance(target: Entity, attribute: Attribute, edit: InstanceEdit) -> Self {
        Self {
            target,
            kind: AttributeEditKind::Instance { attribute, edit },
        }
    }

    #[must_use]
    pub fn reaches(&self, value: Attribute) -> bool {
        match &self.kind {
            AttributeEditKind::Instance { attribute, .. } => *attribute == value,
            AttributeEditKind::Replace(received) => received.attribute() == value,
            AttributeEditKind::ClearModifiers | AttributeEditKind::Reset => true,
        }
    }

    pub fn trigger_replacements(
        target: Entity,
        snapshots: &[AttributeSnapshot<'_>],
        commands: &mut Commands,
    ) {
        for snapshot in snapshots {
            match ReceivedInstance::of(snapshot) {
                Ok(received) => commands.trigger(Self {
                    target,
                    kind: AttributeEditKind::Replace(received),
                }),
                Err(error) => {
                    warn!(%error, "the server sent an attribute entry that the client skips");
                }
            }
        }
    }
}
