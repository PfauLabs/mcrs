use crate::attribute_error::AttributeError;
use crate::attribute_set::AttributeSet;
#[cfg(feature = "wire")]
use crate::attribute_snapshot::AttributeSnapshot;
use crate::instance_change::InstanceChange;
use crate::instance_edit::InstanceEdit;
#[cfg(feature = "wire")]
use crate::instance_modifier::InstanceModifier;
#[cfg(feature = "wire")]
use crate::received_instance::ReceivedInstance;
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;

#[derive(Clone, Debug, PartialEq)]
pub struct AttributeInstances {
    bases: AttributeBases,
    set: AttributeSet,
}

impl AttributeInstances {
    #[must_use]
    pub const fn new(bases: AttributeBases) -> Self {
        Self::with_set(bases, AttributeSet::new())
    }

    #[must_use]
    pub const fn with_set(bases: AttributeBases, set: AttributeSet) -> Self {
        Self { bases, set }
    }

    #[must_use]
    pub fn bases(&self) -> AttributeBases {
        self.bases
    }

    #[must_use]
    pub fn set(&self) -> &AttributeSet {
        &self.set
    }

    #[must_use]
    pub fn value(&self, attribute: Attribute) -> Option<f64> {
        self.set.value(self.bases, attribute)
    }

    #[must_use]
    pub fn value_or_default(&self, attribute: Attribute) -> f64 {
        self.value(attribute)
            .unwrap_or(attribute.definition().default)
    }

    #[must_use]
    pub fn base(&self, attribute: Attribute) -> Option<f64> {
        self.set.base(self.bases, attribute)
    }

    pub fn apply(
        &mut self,
        attribute: Attribute,
        edit: &InstanceEdit,
    ) -> Result<InstanceChange, AttributeError> {
        match edit {
            InstanceEdit::SetBase(base) => self.set.set_base(self.bases, attribute, *base),
            InstanceEdit::Put(modifier) => {
                self.set
                    .set_modifier(self.bases, attribute, modifier.clone())
            }
            InstanceEdit::Remove(id) => {
                self.set
                    .remove_modifier(self.bases, attribute, id.as_location())
            }
        }
    }

    pub fn clear_modifiers(
        &mut self,
        attribute: Attribute,
    ) -> Result<InstanceChange, AttributeError> {
        self.set.clear_modifiers(self.bases, attribute)
    }
}

#[cfg(feature = "wire")]
impl AttributeInstances {
    #[must_use]
    pub fn snapshot(&self, attribute: Attribute) -> Option<AttributeSnapshot<'_>> {
        AttributeSnapshot::from_instance(self.bases, attribute, self.set.instance(attribute))
    }

    pub fn replace(&mut self, received: &ReceivedInstance) -> InstanceChange {
        let attribute = received.attribute();
        let Some(type_base) = self.bases.base(attribute) else {
            return InstanceChange::Unchanged;
        };
        let instance = self.set.instance(attribute);
        let (base, modifiers) = instance.map_or((type_base, &[][..]), |instance| {
            (instance.base, instance.modifiers.as_slice())
        });
        if holds(base, modifiers, received) {
            return InstanceChange::Unchanged;
        }
        self.set.edit_of_type(attribute, type_base, |instance| {
            instance.base = received.base();
            instance.modifiers.clear();
            instance.modifiers.extend_from_slice(received.modifiers());
        });
        InstanceChange::Changed
    }
}

#[cfg(feature = "wire")]
fn holds(base: f64, modifiers: &[InstanceModifier], received: &ReceivedInstance) -> bool {
    base.to_bits() == received.base().to_bits()
        && modifiers.len() == received.modifiers().len()
        && modifiers
            .iter()
            .zip(received.modifiers())
            .all(|(present, wanted)| present.same_as(wanted))
}
