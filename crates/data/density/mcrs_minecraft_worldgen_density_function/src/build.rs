use crate::args::{MAX_SURFACE_LOWER_BOUND, MIN_SURFACE_LOWER_BOUND};
use crate::density_function::Df;
use crate::noise_settings::NoiseSettings;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

impl Df {
    pub fn reference(name: ResourceLocation<'static>) -> Self {
        Self::Reference(name.into())
    }

    pub fn remap(self, from_min: f32, from_max: f32, to_min: f32, to_max: f32) -> Self {
        let factor = (to_max - to_min) / (from_max - from_min);
        let offset = to_min - from_min * factor;
        let scaled = self * factor;
        if offset == 0.0 {
            scaled
        } else {
            scaled + offset
        }
    }

    pub fn clamped_map(self, from_min: f32, from_max: f32, to_min: f32, to_max: f32) -> Self {
        self.clamp(from_min, from_max)
            .remap(from_min, from_max, to_min, to_max)
    }

    pub fn blended(self, blending_target: impl Into<Self>) -> Self {
        Self::lerp(Self::blend_alpha(), blending_target, self).cache()
    }

    pub fn y_limited(self, y: &Self, y_range: RangeInclusive<i32>, out_of_range: f32) -> Self {
        let range = *y_range.start() as f32..(*y_range.end() + 1) as f32;
        Self::range_choice(y, range, self, out_of_range)
    }

    pub fn slide(
        self,
        bounds: NoiseSettings,
        top: (i32, i32, f32),
        bottom: (i32, i32, f32),
    ) -> Self {
        let top_y = bounds.min_y + bounds.height.get() as i32;
        let top_factor = Self::y_gradient(top_y - top.0, top_y - top.1, 1.0, 0.0);
        let bottom_factor =
            Self::y_gradient(bounds.min_y + bottom.0, bounds.min_y + bottom.1, 0.0, 1.0);
        Self::lerp(bottom_factor, bottom.2, Self::lerp(top_factor, top.2, self))
    }

    pub fn mapped_noise(
        noise: ResourceLocation<'static>,
        xz_scale: f64,
        y_scale: f64,
        min_target: f32,
        max_target: f32,
    ) -> Self {
        Self::noise(noise, xz_scale, y_scale).remap(-1.0, 1.0, min_target, max_target)
    }

    pub fn y() -> Self {
        let (bottom, top) = (MIN_SURFACE_LOWER_BOUND, MAX_SURFACE_LOWER_BOUND);
        Self::y_gradient(bottom, top, bottom as f32, top as f32)
    }

    pub fn rarity_select(
        input: impl Into<Self>,
        noise: ResourceLocation<'static>,
        thresholds: &[f32],
        rarities: &[f32],
    ) -> Self {
        let functions = rarities
            .iter()
            .map(|rarity| {
                let scale = 1.0 / f64::from(*rarity);
                Self::noise(noise, scale, scale) * *rarity
            })
            .collect();
        Self::interval_select(input, thresholds, functions).abs()
    }
}

#[derive(Debug, Default)]
pub struct Functions(pub BTreeMap<ResourceLocationBuf, Df>);

impl Functions {
    pub fn define(&mut self, name: ResourceLocation<'static>, function: Df) -> Df {
        let replaced = self.0.insert(name.into(), function);
        assert!(replaced.is_none(), "{name} is defined twice");
        Df::reference(name)
    }
}
