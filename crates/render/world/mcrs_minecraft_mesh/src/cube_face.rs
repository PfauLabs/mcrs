use crate::uv_orientation::UvOrientation;
use mcrs_minecraft_mesh_format::tint::Tint;

#[derive(Copy, Clone, Default, Debug)]
pub struct CubeFace {
    pub sprite: u16,
    pub pass: u8,
    pub tint: Tint,
    pub uv: UvOrientation,
    pub emission: u8,
}
