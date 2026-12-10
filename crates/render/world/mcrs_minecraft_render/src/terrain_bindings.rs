use std::num::NonZeroU64;

use bevy::render::render_resource::binding_types::{
    sampler, storage_buffer_read_only_sized, texture_2d, texture_2d_array, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, BufferBinding, Sampler,
    SamplerBindingType, ShaderStages, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_frame::RenderPath;
use mcrs_minecraft_render_layout::{CAMERA_SIZE, PARAMS_SIZE};

use mcrs_minecraft_render_sprites::Words;

pub mod terrain_view {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, BufferBinding,
        CAMERA_SIZE, NonZeroU64, PARAMS_SIZE, ShaderStages, uniform_buffer_sized,
    };

    pub const PARAMS: u32 = 0;
    pub const CAMERA: u32 = 1;

    pub struct Entries<'a> {
        pub params: &'a Buffer,
        pub camera: &'a Buffer,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "terrain frame",
            &[
                uniform_buffer_sized(true, NonZeroU64::new(PARAMS_SIZE)).build(
                    PARAMS,
                    ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
                ),
                uniform_buffer_sized(false, NonZeroU64::new(CAMERA_SIZE)).build(
                    CAMERA,
                    ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
                ),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 2] {
        [
            BindGroupEntry {
                binding: PARAMS,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: entries.params,
                    offset: 0,
                    size: NonZeroU64::new(PARAMS_SIZE),
                }),
            },
            BindGroupEntry {
                binding: CAMERA,
                resource: entries.camera.as_entire_binding(),
            },
        ]
    }
}

pub mod terrain_draw {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer, RenderPath, Sampler,
        SamplerBindingType, ShaderStages, TextureSampleType, TextureView, Words, sampler,
        storage_buffer_read_only_sized, texture_2d, texture_2d_array,
    };

    pub const QUADS: u32 = 0;
    pub const VERTICES: u32 = 1;
    pub const VISIBLE: u32 = 2;
    pub const ATLAS0: u32 = 3;
    pub const ATLAS1: u32 = 4;
    pub const ATLAS2: u32 = 5;
    pub const ATLAS3: u32 = 6;
    pub const ATLAS_SAMPLER: u32 = 7;
    pub const TINTS: u32 = 8;
    pub const TINT_SAMPLER: u32 = 9;
    pub const ANIMATIONS: u32 = 10;
    pub const SPRITES: u32 = 11;
    pub const FACES: u32 = 12;
    pub const SECTIONS: u32 = 13;
    pub const LIGHTMAP: u32 = 14;
    pub const LIGHTMAP_SAMPLER: u32 = 15;

    pub struct Entries<'a> {
        pub quads: &'a Words,
        pub vertices: &'a Words,
        pub visible: Option<&'a Buffer>,
        pub atlas0: &'a TextureView,
        pub atlas1: &'a TextureView,
        pub atlas2: &'a TextureView,
        pub atlas3: &'a TextureView,
        pub atlas_sampler: &'a Sampler,
        pub tints: &'a TextureView,
        pub tint_sampler: &'a Sampler,
        pub animations: &'a Words,
        pub sprites: &'a Words,
        pub faces: &'a Words,
        pub sections: &'a Words,
        pub lightmap_levels: &'a TextureView,
        pub lightmap_sampler: &'a Sampler,
    }

    pub fn layout(path: RenderPath) -> BindGroupLayoutDescriptor {
        let words_layout = Words::layout(path);
        let mut entries = vec![
            words_layout.build(QUADS, ShaderStages::VERTEX),
            words_layout.build(VERTICES, ShaderStages::VERTEX),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(ATLAS0, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(ATLAS1, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(ATLAS2, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(ATLAS3, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering).build(ATLAS_SAMPLER, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(TINTS, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering).build(TINT_SAMPLER, ShaderStages::FRAGMENT),
            words_layout.build(ANIMATIONS, ShaderStages::FRAGMENT),
            words_layout.build(SPRITES, ShaderStages::FRAGMENT),
            words_layout.build(FACES, ShaderStages::FRAGMENT),
            words_layout.build(SECTIONS, ShaderStages::VERTEX),
            texture_2d(TextureSampleType::Float { filterable: true })
                .build(LIGHTMAP, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering).build(LIGHTMAP_SAMPLER, ShaderStages::FRAGMENT),
        ];
        if path.is_full() {
            entries.push(
                storage_buffer_read_only_sized(false, None).build(VISIBLE, ShaderStages::VERTEX),
            );
        }
        BindGroupLayoutDescriptor::new("terrain draw data", &entries)
    }

    pub fn entries(entries: Entries<'_>) -> Vec<BindGroupEntry<'_>> {
        let mut out = vec![
            BindGroupEntry {
                binding: QUADS,
                resource: entries.quads.binding(),
            },
            BindGroupEntry {
                binding: VERTICES,
                resource: entries.vertices.binding(),
            },
            BindGroupEntry {
                binding: ATLAS0,
                resource: BindingResource::TextureView(entries.atlas0),
            },
            BindGroupEntry {
                binding: ATLAS1,
                resource: BindingResource::TextureView(entries.atlas1),
            },
            BindGroupEntry {
                binding: ATLAS2,
                resource: BindingResource::TextureView(entries.atlas2),
            },
            BindGroupEntry {
                binding: ATLAS3,
                resource: BindingResource::TextureView(entries.atlas3),
            },
            BindGroupEntry {
                binding: ATLAS_SAMPLER,
                resource: BindingResource::Sampler(entries.atlas_sampler),
            },
            BindGroupEntry {
                binding: TINTS,
                resource: BindingResource::TextureView(entries.tints),
            },
            BindGroupEntry {
                binding: TINT_SAMPLER,
                resource: BindingResource::Sampler(entries.tint_sampler),
            },
            BindGroupEntry {
                binding: ANIMATIONS,
                resource: entries.animations.binding(),
            },
            BindGroupEntry {
                binding: SPRITES,
                resource: entries.sprites.binding(),
            },
            BindGroupEntry {
                binding: FACES,
                resource: entries.faces.binding(),
            },
            BindGroupEntry {
                binding: SECTIONS,
                resource: entries.sections.binding(),
            },
            BindGroupEntry {
                binding: LIGHTMAP,
                resource: BindingResource::TextureView(entries.lightmap_levels),
            },
            BindGroupEntry {
                binding: LIGHTMAP_SAMPLER,
                resource: BindingResource::Sampler(entries.lightmap_sampler),
            },
        ];
        if let Some(buf) = entries.visible {
            out.push(BindGroupEntry {
                binding: VISIBLE,
                resource: buf.as_entire_binding(),
            });
        }
        out
    }
}
