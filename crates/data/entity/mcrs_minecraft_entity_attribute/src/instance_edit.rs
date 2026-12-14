use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::attribute_error::AttributeError;
use crate::attribute_set::AttributeSet;
use crate::instance_change::InstanceChange;
use crate::instance_modifier::InstanceModifier;
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum InstanceEdit {
    SetBase(f64),
    Put(InstanceModifier),
    Remove(ResourceLocationBuf),
}

impl InstanceEdit {
    pub fn apply(
        &self,
        set: &mut AttributeSet,
        bases: AttributeBases,
        attribute: Attribute,
    ) -> Result<InstanceChange, AttributeError> {
        match self {
            Self::SetBase(base) => set.set_base(bases, attribute, *base),
            Self::Put(modifier) => set.set_modifier(bases, attribute, modifier.clone()),
            Self::Remove(id) => set.remove_modifier(bases, attribute, id.as_location()),
        }
    }
}
