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

pub struct TerrainViewEntries<'a> {
    pub params: &'a Buffer,
    pub camera: &'a Buffer,
}

impl<'a> TerrainViewEntries<'a> {
    pub const PARAMS: u32 = 0;
    pub const CAMERA: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "terrain frame",
            &[
                uniform_buffer_sized(true, NonZeroU64::new(PARAMS_SIZE)).build(
                    Self::PARAMS,
                    ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
                ),
                uniform_buffer_sized(false, NonZeroU64::new(CAMERA_SIZE)).build(
                    Self::CAMERA,
                    ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
                ),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::PARAMS,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: self.params,
                    offset: 0,
                    size: NonZeroU64::new(PARAMS_SIZE),
                }),
            },
            BindGroupEntry {
                binding: Self::CAMERA,
                resource: self.camera.as_entire_binding(),
            },
        ]
    }
}

pub struct TerrainDrawEntries<'a> {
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

impl<'a> TerrainDrawEntries<'a> {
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

    pub fn layout(path: RenderPath) -> BindGroupLayoutDescriptor {
        let words_layout = Words::layout(path);
        let mut entries = vec![
            words_layout.build(Self::QUADS, ShaderStages::VERTEX),
            words_layout.build(Self::VERTICES, ShaderStages::VERTEX),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(Self::ATLAS0, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(Self::ATLAS1, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(Self::ATLAS2, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(Self::ATLAS3, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering)
                .build(Self::ATLAS_SAMPLER, ShaderStages::FRAGMENT),
            texture_2d_array(TextureSampleType::Float { filterable: true })
                .build(Self::TINTS, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering)
                .build(Self::TINT_SAMPLER, ShaderStages::FRAGMENT),
            words_layout.build(Self::ANIMATIONS, ShaderStages::FRAGMENT),
            words_layout.build(Self::SPRITES, ShaderStages::FRAGMENT),
            words_layout.build(Self::FACES, ShaderStages::FRAGMENT),
            words_layout.build(Self::SECTIONS, ShaderStages::VERTEX),
            texture_2d(TextureSampleType::Float { filterable: true })
                .build(Self::LIGHTMAP, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering)
                .build(Self::LIGHTMAP_SAMPLER, ShaderStages::FRAGMENT),
        ];
        if path.is_full() {
            entries.push(
                storage_buffer_read_only_sized(false, None)
                    .build(Self::VISIBLE, ShaderStages::VERTEX),
            );
        }
        BindGroupLayoutDescriptor::new("terrain draw data", &entries)
    }

    pub fn entries(self) -> Vec<BindGroupEntry<'a>> {
        let mut out = vec![
            BindGroupEntry {
                binding: Self::QUADS,
                resource: self.quads.binding(),
            },
            BindGroupEntry {
                binding: Self::VERTICES,
                resource: self.vertices.binding(),
            },
            BindGroupEntry {
                binding: Self::ATLAS0,
                resource: BindingResource::TextureView(self.atlas0),
            },
            BindGroupEntry {
                binding: Self::ATLAS1,
                resource: BindingResource::TextureView(self.atlas1),
            },
            BindGroupEntry {
                binding: Self::ATLAS2,
                resource: BindingResource::TextureView(self.atlas2),
            },
            BindGroupEntry {
                binding: Self::ATLAS3,
                resource: BindingResource::TextureView(self.atlas3),
            },
            BindGroupEntry {
                binding: Self::ATLAS_SAMPLER,
                resource: BindingResource::Sampler(self.atlas_sampler),
            },
            BindGroupEntry {
                binding: Self::TINTS,
                resource: BindingResource::TextureView(self.tints),
            },
            BindGroupEntry {
                binding: Self::TINT_SAMPLER,
                resource: BindingResource::Sampler(self.tint_sampler),
            },
            BindGroupEntry {
                binding: Self::ANIMATIONS,
                resource: self.animations.binding(),
            },
            BindGroupEntry {
                binding: Self::SPRITES,
                resource: self.sprites.binding(),
            },
            BindGroupEntry {
                binding: Self::FACES,
                resource: self.faces.binding(),
            },
            BindGroupEntry {
                binding: Self::SECTIONS,
                resource: self.sections.binding(),
            },
            BindGroupEntry {
                binding: Self::LIGHTMAP,
                resource: BindingResource::TextureView(self.lightmap_levels),
            },
            BindGroupEntry {
                binding: Self::LIGHTMAP_SAMPLER,
                resource: BindingResource::Sampler(self.lightmap_sampler),
            },
        ];
        if let Some(buf) = self.visible {
            out.push(BindGroupEntry {
                binding: Self::VISIBLE,
                resource: buf.as_entire_binding(),
            });
        }
        out
    }
}
