use wgpu::{
    BindGroupLayoutEntry, BindingType, ShaderStages, TextureSampleType, TextureViewDimension,
};

pub const PYRAMID: u32 = 0;

pub const ENTRY: BindGroupLayoutEntry = BindGroupLayoutEntry {
    binding: PYRAMID,
    visibility: ShaderStages::COMPUTE.union(ShaderStages::FRAGMENT),
    ty: BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: false },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    },
    count: None,
};
