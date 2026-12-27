use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_attributes::attribute_value;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Dimensions;

use crate::motion_row::motion_row;

#[must_use]
pub fn entity_dimensions(
    entity_type: EntityType,
    attributes: Option<&Attributes>,
) -> Option<Dimensions> {
    let scale = attribute_value(attributes, Attribute::Scale);
    Some(motion_row(entity_type)?.dimensions.scaled(scale as f32))
}

#[must_use]
pub fn entity_bounds(
    position: DVec3,
    entity_type: EntityType,
    attributes: Option<&Attributes>,
) -> Option<Aabb> {
    let size = entity_dimensions(entity_type, attributes)?;
    Some(Aabb::of_entity(position, size.width, size.height))
}
