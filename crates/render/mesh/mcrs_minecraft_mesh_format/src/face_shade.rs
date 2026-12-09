use mcrs_minecraft_core::{CardinalLight, Direction};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaceShade {
    Direction(Direction),
    Factor(f32),
}

impl FaceShade {
    #[must_use]
    pub fn factor(self, table: CardinalLight) -> f32 {
        match self {
            FaceShade::Direction(direction) => table.factor(direction),
            FaceShade::Factor(factor) => factor,
        }
    }
}

#[must_use]
pub const fn shader_index(light: CardinalLight) -> u32 {
    match light {
        CardinalLight::Default => 0,
        CardinalLight::Nether => 1,
    }
}

#[inline]
#[must_use]
pub const fn face_normal(face: usize) -> [i32; 3] {
    match face {
        0 => [0, -1, 0],
        1 => [0, 1, 0],
        2 => [0, 0, -1],
        3 => [0, 0, 1],
        4 => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

#[must_use]
pub fn fluid_shade_byte(table: CardinalLight, direction: Direction) -> u8 {
    let factor = match direction {
        Direction::Up | Direction::Down => table.factor(direction),
        _ => table.factor(Direction::Up) * table.factor(direction),
    };
    (255.0 * factor + 0.5).floor().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fluid_face_rounds_half_up_and_a_side_takes_the_factor_of_the_top() {
        use Direction::*;
        let order = [Up, Down, North, East];
        let bytes = |table| order.map(|direction| fluid_shade_byte(table, direction));
        assert_eq!(bytes(CardinalLight::Default), [255, 128, 204, 153]);
        assert_eq!(bytes(CardinalLight::Nether), [230, 230, 184, 138]);
    }
}
