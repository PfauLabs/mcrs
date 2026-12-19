use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_tick::EntityState;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sensed<'a> {
    pub(crate) state: &'a EntityState,
    pub(crate) attributes: Option<&'a AttributeInstances>,
    pub(crate) dying: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
}

impl Sensed<'_> {
    pub(crate) fn is_alive(&self) -> bool {
        !self.dying
    }

    pub(crate) fn attribute(&self, attribute: Attribute) -> f64 {
        self.attributes
            .and_then(|instances| instances.value(attribute))
            .unwrap_or(attribute.definition().default)
    }
}
