use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;

use crate::Body;
use crate::motion_row::motion_row;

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

#[must_use]
pub fn body_bounds(
    body: &Body,
    entity_type: EntityType,
    attributes: Option<&Attributes>,
) -> Option<Aabb> {
    let size = body_dimensions(entity_type, attributes)?;
    Some(Aabb::of_body(
        body.state().position,
        size.width,
        size.height,
    ))
}
