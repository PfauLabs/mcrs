use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Sampler, SamplerBindingType,
    ShaderStages, TextureSampleType, TextureView,
};

pub(crate) struct ShowEntries<'a> {
    pub source: &'a TextureView,
    pub nearest: &'a Sampler,
}

impl<'a> ShowEntries<'a> {
    pub const SOURCE: u32 = 0;
    pub const NEAREST: u32 = 1;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "show depth",
            &[
                texture_2d(TextureSampleType::Float { filterable: false })
                    .build(Self::SOURCE, ShaderStages::FRAGMENT),
                sampler(SamplerBindingType::NonFiltering)
                    .build(Self::NEAREST, ShaderStages::FRAGMENT),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 2] {
        [
            BindGroupEntry {
                binding: Self::SOURCE,
                resource: BindingResource::TextureView(self.source),
            },
            BindGroupEntry {
                binding: Self::NEAREST,
                resource: BindingResource::Sampler(self.nearest),
            },
        ]
    }
}
