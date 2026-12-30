use bevy_ecs::query::QueryData;
use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_pose::{Dimensions, Pose};

#[derive(QueryData)]
pub struct PlayerShape {
    pub pose: &'static Pose,
    pub attributes: Option<&'static Attributes>,
}

impl PlayerShapeItem<'_, '_> {
    #[must_use]
    pub fn dimensions(&self) -> Dimensions {
        player_dimensions(*self.pose, self.attributes)
    }

    #[must_use]
    pub fn bounds(&self, position: DVec3) -> Aabb {
        let size = self.dimensions();
        Aabb::of_entity(position, size.width, size.height)
    }
}

#[must_use]
pub fn player_dimensions(pose: Pose, attributes: Option<&Attributes>) -> Dimensions {
    pose.player_dimensions().scaled(player_scale(attributes))
}

#[must_use]
pub fn player_scale(attributes: Option<&Attributes>) -> f32 {
    attributes
        .and_then(|attributes| attributes.instances().value(Attribute::Scale))
        .unwrap_or(1.0) as f32
}
