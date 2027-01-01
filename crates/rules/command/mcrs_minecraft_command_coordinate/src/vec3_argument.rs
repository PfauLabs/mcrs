use crate::coordinate_reader::{
    Centre, Completeness, read_coordinates, read_world, suggest_coordinates,
};
use crate::coordinates::Coordinates;
use crate::coordinates_error::CoordinatesError;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vec3Argument {
    pub center: bool,
}

impl Vec3Argument {
    pub const CENTERED: Vec3Argument = Vec3Argument { center: true };
    pub const EXACT: Vec3Argument = Vec3Argument { center: false };

    fn read(
        &self,
        reader: &mut Reader<'_>,
        completeness: Completeness,
    ) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
        read_coordinates(reader, completeness, |reader, axis| {
            let centre = if axis == 1 || !self.center {
                Centre::Exact
            } else {
                Centre::Block
            };
            read_world(reader, centre)
        })
    }

    pub fn suggest<T>(&self, builder: &mut SuggestionBuilder<'_, '_, T>) {
        suggest_coordinates(builder, 3, |reader| {
            self.read(reader, Completeness::Partial).is_ok()
        });
    }
}

impl ArgumentType for Vec3Argument {
    type Value<'a> = Coordinates;
    type Error = CoordinatesError;
}

impl<S> Argument<S> for Vec3Argument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
        self.read(reader, Completeness::Full)
    }
}
