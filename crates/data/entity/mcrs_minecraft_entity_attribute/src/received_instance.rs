use alloc::vec::Vec;

use mcrs_minecraft_attribute_key::UnknownAttribute;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;

use crate::attribute_snapshot::AttributeSnapshot;
use crate::instance_modifier::InstanceModifier;

#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedInstance {
    attribute: Attribute,
    base: f64,
    modifiers: Vec<InstanceModifier>,
}

impl ReceivedInstance {
    pub fn of(snapshot: &AttributeSnapshot<'_>) -> Result<Self, UnknownAttribute> {
        let attribute = snapshot
            .attribute
            .resolve()
            .ok_or(UnknownAttribute(snapshot.attribute))?;
        let mut modifiers: Vec<InstanceModifier> = Vec::with_capacity(snapshot.modifiers.len());
        for modifier in &snapshot.modifiers {
            if !modifiers.iter().any(|kept| kept.id() == modifier.id) {
                modifiers.push(InstanceModifier::transient(modifier));
            }
        }
        Ok(Self {
            attribute,
            base: snapshot.base,
            modifiers,
        })
    }

    #[must_use]
    pub const fn attribute(&self) -> Attribute {
        self.attribute
    }

    pub(crate) const fn base(&self) -> f64 {
        self.base
    }

    pub(crate) fn modifiers(&self) -> &[InstanceModifier] {
        &self.modifiers
    }
}
