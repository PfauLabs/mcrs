use crate::coordinate_reader::{read_block, separator};
use crate::coordinates_error::CoordinatesError;
use crate::world_coordinate::WorldCoordinate;
use glam::DVec3;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::SyntaxError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnPosArgument;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnCoordinates {
    pub x: WorldCoordinate,
    pub z: WorldCoordinate,
}

impl ColumnCoordinates {
    #[must_use]
    pub fn block(&self, origin: DVec3) -> [i32; 2] {
        [
            self.x.resolve(origin.x).floor() as i32,
            self.z.resolve(origin.z).floor() as i32,
        ]
    }
}

impl ArgumentType for ColumnPosArgument {
    type Value<'a> = ColumnCoordinates;
    type Error = CoordinatesError;
}

impl<S> Argument<S> for ColumnPosArgument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<ColumnCoordinates, SyntaxError<CoordinatesError>> {
        let start = reader.cursor();
        let x = read_block(reader)?;
        separator(reader, start, CoordinatesError::Pos2dIncomplete)?;
        let z = read_block(reader)?;
        Ok(ColumnCoordinates { x, z })
    }
}
