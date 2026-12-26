use mcrs_minecraft_core::Direction;

use crate::cube_face::CubeFace;
use crate::model_quad::ModelQuad;
use crate::smooth_light::LightState;
use crate::state_variants::{CellQuads, Shape, StateVariants, VariantShapes};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Fluid {
    pub lava: bool,
    pub amount: u8,
    pub still: u16,
    pub flow: u16,
    pub overlay: Option<u16>,
}

pub type SideCells = [u16; 16];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FaceShapes {
    pub outer: [SideCells; 6],
    pub inner: [SideCells; 6],
}

pub fn face_hidden(own: &BlockInfo, neighbour: &BlockInfo, side: usize) -> bool {
    if neighbour.occludes {
        return true;
    }
    let (Some(own), Some(across)) = (own.faces.as_deref(), neighbour.faces.as_deref()) else {
        return false;
    };
    let (Some(face), Some(cover)) = (own.outer.get(side), across.inner.get(side ^ 1)) else {
        return false;
    };
    face.iter().any(|row| *row != 0) && face.iter().zip(cover).all(|(f, c)| f & !c == 0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TintPosition {
    #[default]
    Own,
    Below,
}

impl TintPosition {
    #[must_use]
    pub const fn drop(self) -> i32 {
        match self {
            TintPosition::Own => 0,
            TintPosition::Below => 1,
        }
    }
}

#[derive(Clone, Default)]
pub struct BlockInfo {
    pub cube: Option<[CubeFace; 6]>,
    pub faces: Option<Box<FaceShapes>>,
    pub drop: u8,
    pub quads: Vec<ModelQuad>,
    pub occludes: bool,
    pub self_culls: bool,
    pub sturdy: u8,
    pub fluid: Option<Fluid>,
    pub light: LightState,
    pub ambient_occlusion: bool,
    pub tint_position: TintPosition,
    pub variants: Option<Box<StateVariants>>,
    pub translucent: bool,
}

pub static AIR: BlockInfo = BlockInfo {
    cube: None,
    faces: None,
    drop: 0,
    quads: Vec::new(),
    occludes: false,
    self_culls: false,
    sturdy: 0,
    fluid: None,
    light: LightState::AIR,
    ambient_occlusion: false,
    tint_position: TintPosition::Own,
    variants: None,
    translucent: false,
};

impl BlockInfo {
    #[must_use]
    pub fn choice_at(&self, position: [i32; 3]) -> u32 {
        self.variants
            .as_ref()
            .map_or(0, |variants| variants.pick.choice(position))
    }

    #[must_use]
    pub fn cube_of(&self, choice: u32) -> (Option<&[CubeFace; 6]>, u8) {
        match self.chosen_shape(choice) {
            Some(shape) => (shape.cube.as_ref(), shape.drop),
            None => (self.cube.as_ref(), self.drop),
        }
    }

    #[must_use]
    pub fn quads_of(&self, choice: u32) -> CellQuads<'_> {
        if let Some(shape) = self.chosen_shape(choice) {
            return CellQuads::new(&shape.quads, &[], &[], 0);
        }
        let (parts, weights): (&[Vec<Vec<ModelQuad>>], &[Vec<u32>]) = match &self.variants {
            Some(variants) => match &variants.shapes {
                VariantShapes::Parts(parts) => (parts, &variants.pick.weights),
                VariantShapes::Whole(_) => (&[], &[]),
            },
            None => (&[], &[]),
        };
        CellQuads::new(&self.quads, parts, weights, choice)
    }

    fn chosen_shape(&self, choice: u32) -> Option<&Shape> {
        let VariantShapes::Whole(shapes) = &self.variants.as_ref()?.shapes else {
            return None;
        };
        shapes.get(usize::try_from(choice.checked_sub(1)?).ok()?)
    }
}

pub const FACE_AXES: [[u8; 6]; 6] = [
    [1, 0, 0, 1, 2, 0],
    [1, 1, 0, 1, 2, 1],
    [2, 0, 0, 0, 1, 0],
    [2, 1, 0, 1, 1, 0],
    [0, 0, 2, 1, 1, 0],
    [0, 1, 2, 0, 1, 0],
];

pub const fn face_axes(face: usize) -> [u8; 6] {
    let [down, up, north, south, west, east] = FACE_AXES;
    match face {
        0 => down,
        1 => up,
        2 => north,
        3 => south,
        4 => west,
        _ => east,
    }
}

pub const fn face_direction(face: usize) -> Direction {
    match face {
        0 => Direction::Down,
        1 => Direction::Up,
        2 => Direction::North,
        3 => Direction::South,
        4 => Direction::West,
        _ => Direction::East,
    }
}
