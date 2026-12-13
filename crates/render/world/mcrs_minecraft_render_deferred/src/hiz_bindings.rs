use bevy::render::render_resource::binding_types::{
    texture_2d, texture_depth_2d, texture_storage_2d,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, ShaderStages, StorageTextureAccess,
    TextureFormat, TextureSampleType, TextureView,
};

use mcrs_minecraft_render_format::depth_pyramid::{ENTRY, PYRAMID};

pub struct HizFromDepthEntries<'a> {
    pub depth: &'a TextureView,
    pub level_out: &'a TextureView,
}

impl<'a> HizFromDepthEntries<'a> {
    pub const DEPTH: u32 = 0;
    pub const LEVEL_OUT: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "hiz from depth",
            &[
                texture_depth_2d().build(Self::DEPTH, ShaderStages::COMPUTE),
                texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly)
                    .build(Self::LEVEL_OUT, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::DEPTH,
                resource: BindingResource::TextureView(self.depth),
            },
            BindGroupEntry {
                binding: Self::LEVEL_OUT,
                resource: BindingResource::TextureView(self.level_out),
            },
        ]
    }
}

pub struct HizDownEntries<'a> {
    pub level_out: &'a TextureView,
    pub level_in: &'a TextureView,
}

impl<'a> HizDownEntries<'a> {
    pub const LEVEL_OUT: u32 = 1;
    pub const LEVEL_IN: u32 = 2;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "hiz down",
            &[
                texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly)
                    .build(Self::LEVEL_OUT, ShaderStages::COMPUTE),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::LEVEL_IN, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::LEVEL_OUT,
                resource: BindingResource::TextureView(self.level_out),
            },
            BindGroupEntry {
                binding: Self::LEVEL_IN,
                resource: BindingResource::TextureView(self.level_in),
            },
        ]
    }
}

pub struct DepthPyramidEntries<'a> {
    pub pyramid: &'a TextureView,
}

impl<'a> DepthPyramidEntries<'a> {
    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new("depth pyramid", &[ENTRY])
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 1] {
        [BindGroupEntry {
            binding: PYRAMID,
            resource: BindingResource::TextureView(self.pyramid),
        }]
    }
}
