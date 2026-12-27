use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::motion_row;
use mcrs_minecraft_pose::Dimensions;

#[must_use]
pub fn body_dimensions(
    entity_type: EntityType,
    attributes: Option<&Attributes>,
) -> Option<Dimensions> {
    let scale = attributes.map_or(Attribute::Scale.definition().default, |attributes| {
        attributes.instances().value_or_default(Attribute::Scale)
    });
    Some(motion_row(entity_type)?.dimensions.scaled(scale as f32))
}
