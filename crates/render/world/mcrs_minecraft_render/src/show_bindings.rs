use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Sampler, SamplerBindingType,
    ShaderStages, TextureSampleType, TextureView,
};

pub(crate) mod show {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Sampler, SamplerBindingType,
        ShaderStages, TextureSampleType, TextureView, sampler, texture_2d,
    };

    pub const SOURCE: u32 = 0;
    pub const NEAREST: u32 = 1;

    pub struct Entries<'a> {
        pub source: &'a TextureView,
        pub nearest: &'a Sampler,
    }

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "show depth",
            &[
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(SOURCE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering).build(NEAREST, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(entries: Entries<'_>) -> [BindGroupEntry<'_>; 2] {
        [
            BindGroupEntry {
                binding: SOURCE,
                resource: BindingResource::TextureView(entries.source),
            },
            BindGroupEntry {
                binding: NEAREST,
                resource: BindingResource::Sampler(entries.nearest),
            },
        ]
    }
}
