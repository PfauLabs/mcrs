use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use mcrs_minecraft_attribute_key::UnknownAttribute;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::{AttributeSnapshot, InstanceEdit, ReceivedInstance};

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

    pub fn replacements(
        target: Entity,
        snapshots: &[AttributeSnapshot<'_>],
    ) -> impl Iterator<Item = Result<Self, UnknownAttribute>> {
        snapshots.iter().map(move |snapshot| {
            Ok(Self {
                target,
                kind: AttributeEditKind::Replace(ReceivedInstance::of(snapshot)?),
            })
        })
    }
}
