use glam::Vec3;
use mcrs_minecraft_core::Direction;

use mcrs_minecraft_mesh_format::face_shade::FaceShade;
use mcrs_minecraft_mesh_format::pass::Pass;
use mcrs_minecraft_mesh_format::tint::Tint;

#[derive(Clone, Debug)]
pub struct ModelQuad {
    pub positions: [Vec3; 4],
    pub uvs: [[f32; 2]; 4],
    pub cull: Option<Direction>,
    pub facing: Direction,
    pub face: Option<u8>,
    pub sprite: u16,
    pub pass: Pass,
    pub shade: FaceShade,
    pub tint: Tint,
    pub emission: u8,
}
