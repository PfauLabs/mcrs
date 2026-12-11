use mcrs_minecraft_render_layout::SpriteEntry;

pub struct AtlasUpdate {
    pub size: u32,
    pub layers: u32,
    pub first: u32,
    pub mips: Vec<Vec<u8>>,
}

#[derive(Copy, Clone, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Animation {
    pub first_layer: u32,
    pub count: u32,
    pub frametime: u32,
    pub interpolate: u32,
}

pub const STILL: u32 = u32::MAX;

pub struct SpriteUpload {
    pub atlases: Vec<AtlasUpdate>,
    pub table_from: u32,
    pub table: Vec<SpriteEntry>,
    pub animations: Vec<Animation>,
}
