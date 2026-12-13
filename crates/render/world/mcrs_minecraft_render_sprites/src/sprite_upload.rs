use mcrs_minecraft_render_layout::{AnimationFrame, SpriteEntry};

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

impl Animation {
    pub(crate) fn at(&self, ticks: f64) -> AnimationFrame {
        let count = self.count.max(1);
        let elapsed = ticks / f64::from(self.frametime.max(1));
        let step = (elapsed as u64 % u64::from(count)) as u32;
        AnimationFrame {
            layer: self.first_layer + step,
            next: self.first_layer + (step + 1) % count,
            blend: if self.interpolate != 0 {
                elapsed.fract() as f32
            } else {
                0.0
            },
            _pad_12: 0,
        }
    }
}

pub const STILL: u32 = u32::MAX;

pub struct SpriteUpload {
    pub atlases: Vec<AtlasUpdate>,
    pub table_from: u32,
    pub table: Vec<SpriteEntry>,
    pub animations: Vec<Animation>,
}
