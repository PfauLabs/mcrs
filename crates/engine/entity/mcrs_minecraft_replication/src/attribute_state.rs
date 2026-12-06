use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::Instance;

#[derive(Clone, Debug, PartialEq)]
pub struct AttributeState {
    pub attribute: Attribute,
    pub instance: Option<Instance>,
}
