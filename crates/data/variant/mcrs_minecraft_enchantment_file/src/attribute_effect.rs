use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttributeEffect<M: Refs = Resolved> {
    pub id: ResourceLocationBuf,
    pub attribute: M::Id<Attribute>,
    pub amount: LevelBasedValue,
    pub operation: ModifierOperation,
}
