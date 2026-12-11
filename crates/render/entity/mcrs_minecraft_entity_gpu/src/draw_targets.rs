use wgpu::TextureFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawTargets {
    pub colors: [TextureFormat; 3],
    pub depth: TextureFormat,
    pub depth_compare: wgpu::CompareFunction,
}
