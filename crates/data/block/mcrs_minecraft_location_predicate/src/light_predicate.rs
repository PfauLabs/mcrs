use mcrs_minecraft_core::LightLevel;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use mcrs_voxel::BlockPos;
use serde::{Deserialize, Serialize};

use crate::location_view::LocationView;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct LightPredicate {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    light: MinMaxBounds<i32>,
}

impl LightPredicate {
    #[must_use]
    pub(crate) fn matches<W: LocationView>(&self, world: &W, pos: BlockPos) -> bool {
        world.is_loaded(pos)
            && raw_brightness(world, pos).is_some_and(|light| self.light.matches(light))
    }
}

fn raw_brightness<W: LocationView>(world: &W, pos: BlockPos) -> Option<i32> {
    let block = LightLevel::new(world.block_light(pos)?);
    let sky = LightLevel::new(world.sky_light(pos)?);
    let sky_darken = (f32::from(LightLevel::MAX.get()) - world.sky_light_level()?) as u8;
    Some(i32::from(
        LightLevel::brightness(block, sky, sky_darken).get(),
    ))
}
