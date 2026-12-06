use crate::coordinate_reader::{
    Centre, Completeness, read_coordinates, read_world, suggest_coordinates,
};
use crate::coordinates::Coordinates;
use crate::coordinates_error::CoordinatesError;
use mcrs_command_syntax::{Argument, Reader, SuggestionBuilder, SyntaxError};
use mcrs_minecraft_command::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vec3Argument;

impl Vec3Argument {
    fn read(
        &self,
        reader: &mut Reader<'_>,
        completeness: Completeness,
    ) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
        read_coordinates(reader, completeness, |reader, axis| {
            let centre = if axis == 1 {
                Centre::Exact
            } else {
                Centre::Block
            };
            read_world(reader, centre)
        })
    }

    pub fn suggest<T>(&self, builder: &mut SuggestionBuilder<'_, '_, T>) {
        suggest_coordinates(builder, |reader| {
            self.read(reader, Completeness::Partial).is_ok()
        });
    }
}

impl<L> Argument<Source<'_, L>> for Vec3Argument {
    type Value<'a> = Coordinates;
    type Error = CoordinatesError;

    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &Source<'_, L>,
    ) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
        self.read(reader, Completeness::Full)
    }
}
