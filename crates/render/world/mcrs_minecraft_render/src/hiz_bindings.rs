use bevy::render::render_resource::binding_types::{
    texture_2d, texture_depth_2d, texture_storage_2d,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, ShaderStages, StorageTextureAccess,
    TextureFormat, TextureSampleType, TextureView,
};

pub mod hiz {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, ShaderStages,
        StorageTextureAccess, TextureFormat, TextureSampleType, TextureView, texture_2d,
        texture_depth_2d, texture_storage_2d,
    };

    pub const DEPTH: u32 = 0;
    pub const LEVEL_OUT: u32 = 1;
    pub const LEVEL_IN: u32 = 2;

    pub struct FromDepthEntries<'a> {
        pub depth: &'a TextureView,
        pub level_out: &'a TextureView,
    }

    pub fn from_depth_layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "hiz from depth",
            &[
                texture_depth_2d().build(DEPTH, ShaderStages::COMPUTE),
                texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly)
                    .build(LEVEL_OUT, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn from_depth_entries(entries: FromDepthEntries<'_>) -> [BindGroupEntry<'_>; 2] {
        [
            BindGroupEntry {
                binding: DEPTH,
                resource: BindingResource::TextureView(entries.depth),
            },
            BindGroupEntry {
                binding: LEVEL_OUT,
                resource: BindingResource::TextureView(entries.level_out),
            },
        ]
    }

    pub struct DownEntries<'a> {
        pub level_out: &'a TextureView,
        pub level_in: &'a TextureView,
    }

    pub fn down_layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "hiz down",
            &[
                texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly)
                    .build(LEVEL_OUT, ShaderStages::COMPUTE),
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(LEVEL_IN, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn down_entries(entries: DownEntries<'_>) -> [BindGroupEntry<'_>; 2] {
        [
            BindGroupEntry {
                binding: LEVEL_OUT,
                resource: BindingResource::TextureView(entries.level_out),
            },
            BindGroupEntry {
                binding: LEVEL_IN,
                resource: BindingResource::TextureView(entries.level_in),
            },
        ]
    }
}

pub mod depth_pyramid {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, ShaderStages,
        TextureSampleType, TextureView, texture_2d,
    };

    pub const PYRAMID: u32 = 0;

    pub struct Entries<'a> {
        pub pyramid: &'a TextureView,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "depth pyramid",
            &[texture_2d(TextureSampleType::Float { filterable: false })
                .build(PYRAMID, ShaderStages::COMPUTE | ShaderStages::FRAGMENT)],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 1] {
        [BindGroupEntry {
            binding: PYRAMID,
            resource: BindingResource::TextureView(entries.pyramid),
        }]
    }
}
