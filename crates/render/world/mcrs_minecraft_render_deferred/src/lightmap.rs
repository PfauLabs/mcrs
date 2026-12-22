use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};

use mcrs_minecraft_render_frame::{Brightness, WorldLight};

const LIGHT_LEVELS: u32 = 16;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LightmapSystems;

#[derive(Resource)]
pub struct Lightmap {
    texture: Texture,
    pub view: TextureView,
    pub sampler: Sampler,
}

impl Lightmap {
    #[must_use]
    fn new(device: &RenderDevice) -> Self {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("terrain lightmap"),
            size: Extent3d {
                width: LIGHT_LEVELS,
                height: LIGHT_LEVELS,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("terrain lightmap"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        });
        Self {
            view: texture.create_view(&TextureViewDescriptor::default()),
            texture,
            sampler,
        }
    }
}

pub(crate) fn init_lightmap(mut commands: Commands, device: Res<RenderDevice>) {
    commands.insert_resource(Lightmap::new(&device));
}

pub(crate) fn write_lightmap(
    If(lightmap): If<Res<Lightmap>>,
    If(light): If<Res<WorldLight>>,
    brightness: Res<Brightness>,
    queue: Res<RenderQueue>,
    mut last: Local<Option<(WorldLight, f32)>>,
) {
    if *last == Some((*light, brightness.0)) {
        return;
    }
    *last = Some((*light, brightness.0));
    upload_lightmap(&lightmap.texture, &queue, &light, brightness.0);
}

fn upload_lightmap(lightmap: &Texture, queue: &RenderQueue, light: &WorldLight, brightness: f32) {
    let mut texels = [[[0u8; 4]; LIGHT_LEVELS as usize]; LIGHT_LEVELS as usize];
    for (sky_level, row) in texels.iter_mut().enumerate() {
        for (block_level, texel) in row.iter_mut().enumerate() {
            *texel = lit_color(light, brightness, block_level as f32, sky_level as f32);
        }
    }
    queue.write_texture(
        TexelCopyTextureInfo {
            texture: lightmap,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        bytemuck::cast_slice(&texels),
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(LIGHT_LEVELS * 4),
            rows_per_image: Some(LIGHT_LEVELS),
        },
        Extent3d {
            width: LIGHT_LEVELS,
            height: LIGHT_LEVELS,
            depth_or_array_layers: 1,
        },
    );
}

fn light_curve(level: f32) -> f32 {
    let f = level / 15.0;
    f / (4.0 - 3.0 * f)
}

fn not_gamma(color: Vec3) -> Vec3 {
    let max = color.max_element();
    if max <= 0.0 {
        return color;
    }
    let scaled = 1.0 - (1.0 - max).powi(4);
    color * (scaled / max)
}

fn darken_light(color: Vec3, light: &WorldLight) -> Vec3 {
    color * Vec3::from_array(light.darkness_tint())
}

fn lit_color(light: &WorldLight, brightness: f32, block_level: f32, sky_level: f32) -> [u8; 4] {
    let rgb = |channels: [f32; 4]| Vec3::from_slice(&channels);
    let block_brightness = light_curve(block_level) * light.block_light[3];
    let sky_brightness = light_curve(sky_level) * light.sky_light[3];
    let mut color = rgb(light.ambient).max(Vec3::ZERO);
    color += rgb(light.sky_light) * sky_brightness;
    let f = block_level / 15.0;
    let parabolic = (2.0 * f - 1.0) * (2.0 * f - 1.0);
    color += rgb(light.block_light).lerp(Vec3::ONE, 0.9 * parabolic) * block_brightness;
    let color = darken_light(color, light).clamp(Vec3::ZERO, Vec3::ONE);
    let color = color.lerp(not_gamma(color), brightness);
    let byte = |c: f32| (c * 255.0).round() as u8;
    [byte(color.x), byte(color.y), byte(color.z), 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sky() -> WorldLight {
        WorldLight {
            ambient: [0.1, 0.1, 0.1, 1.0],
            sky_light: [0.2, 0.4, 0.6, 0.5],
            block_light: [1.0, 0.5, 0.0, 0.8],
            world_darkness: 0.0,
        }
    }

    #[test]
    fn moody_brightness_is_the_curve_worked_by_hand() {
        let lit = |block, sky_level| lit_color(&sky(), 0.0, block, sky_level);
        assert_eq!(lit(0.0, 15.0), [51, 77, 102, 255]);
        assert_eq!(lit(15.0, 0.0), [230, 219, 209, 255]);
        assert_eq!(lit(15.0, 15.0), [255, 255, 255, 255]);
    }

    #[test]
    fn brightness_lifts_the_dark_end_and_leaves_white_alone() {
        let at = |brightness| lit_color(&sky(), brightness, 2.0, 0.0);
        let (moody, default, bright) = (at(0.0), at(0.5), at(1.0));
        assert!(
            moody[0] < default[0] && default[0] < bright[0],
            "{moody:?} {default:?} {bright:?}"
        );
        assert_eq!(lit_color(&sky(), 1.0, 15.0, 15.0), [255, 255, 255, 255]);
    }

    #[test]
    fn full_brightness_is_the_not_gamma_curve() {
        let dark = Vec3::new(0.1, 0.05, 0.0);
        let lifted = not_gamma(dark);
        let expected = 1.0 - 0.9f32.powi(4);
        assert!((lifted.x - expected).abs() < 1e-6);
        assert!((lifted.y - expected / 2.0).abs() < 1e-6, "the hue is kept");
        assert_eq!(not_gamma(Vec3::ZERO), Vec3::ZERO);
    }
}
