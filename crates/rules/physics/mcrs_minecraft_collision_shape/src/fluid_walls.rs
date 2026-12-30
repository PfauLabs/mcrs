use mcrs_minecraft_core::Direction;

use crate::BlockFlags;

pub const FLUID_WALLS: [(Direction, BlockFlags); 4] = [
    (Direction::North, BlockFlags::FLUID_WALL_NORTH),
    (Direction::South, BlockFlags::FLUID_WALL_SOUTH),
    (Direction::West, BlockFlags::FLUID_WALL_WEST),
    (Direction::East, BlockFlags::FLUID_WALL_EAST),
];
