use bevy_ecs::query::QueryData;
use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_pose::{Dimensions, Pose};
use mcrs_voxel::BlockPos;

const BLOCK_REACH_MARGIN: f64 = 1.0;

#[derive(QueryData)]
pub struct PlayerBody {
    pub pose: &'static Pose,
    pub attributes: Option<&'static Attributes>,
}

impl PlayerBodyItem<'_, '_> {
    #[must_use]
    pub fn dimensions(&self) -> Dimensions {
        player_dimensions(*self.pose, self.attributes)
    }

    #[must_use]
    pub fn range(&self, attribute: Attribute) -> f64 {
        self.attributes
            .map_or(attribute.definition().default, |attributes| {
                attributes.instances().value_or_default(attribute)
            })
    }

    #[must_use]
    pub fn reaches_block(&self, feet: DVec3, block: BlockPos) -> bool {
        let range = self.range(Attribute::BlockInteractionRange);
        in_reach(
            self.dimensions().eye(feet),
            block,
            range + BLOCK_REACH_MARGIN,
        )
    }
}

fn in_reach(eye: DVec3, block: BlockPos, limit: f64) -> bool {
    let min = block.as_dvec3();
    let nearest = eye.clamp(min, min + DVec3::ONE);
    eye.distance_squared(nearest) < limit * limit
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

#[cfg(test)]
mod tests {

    use super::*;

    const CREATIVE_LIMIT: f64 = 6.0;

    struct ReachCase {
        name: &'static str,
        block: BlockPos,
        eye: DVec3,
        in_reach: bool,
    }

    #[test]
    fn brk_rch_001_the_reach_is_measured_to_the_nearest_point_of_the_cube() {
        let origin = BlockPos::new(0, 0, 0);
        let east = BlockPos::new(10, 0, 0);
        let cases = [
            ReachCase {
                name: "a gap of 5.99 to the side",
                block: east,
                eye: DVec3::new(10.0 - 5.99, 0.5, 0.5),
                in_reach: true,
            },
            ReachCase {
                name: "a gap of 6 to the side",
                block: east,
                eye: DVec3::new(10.0 - 6.0, 0.5, 0.5),
                in_reach: false,
            },
            ReachCase {
                name: "a gap of 5.95 above the top",
                block: origin,
                eye: DVec3::new(0.5, 1.0 + 5.95, 0.5),
                in_reach: true,
            },
            ReachCase {
                name: "a gap of 6.05 above the top",
                block: origin,
                eye: DVec3::new(0.5, 1.0 + 6.05, 0.5),
                in_reach: false,
            },
            ReachCase {
                name: "a diagonal of 4 to the corner",
                block: origin,
                eye: DVec3::new(-4.0, 0.5, -4.0),
                in_reach: true,
            },
            ReachCase {
                name: "a diagonal of 4.3 to the corner",
                block: origin,
                eye: DVec3::new(-4.3, 0.5, -4.3),
                in_reach: false,
            },
        ];

        for case in cases {
            assert_eq!(
                in_reach(case.eye, case.block, CREATIVE_LIMIT),
                case.in_reach,
                "{}",
                case.name
            );
        }
    }
}
