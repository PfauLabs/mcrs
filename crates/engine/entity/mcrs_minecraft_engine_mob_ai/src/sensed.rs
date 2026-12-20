use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sensed<'a> {
    pub(crate) id: EntityId,
    pub(crate) key: EntityUuid,
    pub(crate) kind: &'static EntityTypeData,
    pub(crate) body: &'a BodyState,
    pub(crate) orientation: &'a OrientationState,
    pub(crate) living: bool,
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
