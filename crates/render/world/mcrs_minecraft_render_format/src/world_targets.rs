use wgpu::{CompareFunction, TextureFormat};

pub const GBUFFER_FORMATS: [TextureFormat; 3] = [
    TextureFormat::Rgba8Unorm,
    TextureFormat::Rgba16Float,
    TextureFormat::Rgba16Float,
];

pub const WORLD_IMAGE_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

pub const CLOUD_IMAGE_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

pub const DEPTH_COMPARE: CompareFunction = CompareFunction::GreaterEqual;
