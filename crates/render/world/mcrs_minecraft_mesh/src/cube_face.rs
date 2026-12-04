use crate::tint::Tint;
use crate::uv_orientation::UvOrientation;

#[derive(Copy, Clone, Default, Debug)]
pub struct CubeFace {
    pub sprite: u16,
    pub pass: u8,
    pub tint: Tint,
    pub uv: UvOrientation,
    pub emission: u8,
}
