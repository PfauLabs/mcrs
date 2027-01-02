use crate::coordinate_reader::{Completeness, read_block, read_coordinates, suggest_coordinates};
use crate::coordinates::Coordinates;
use crate::coordinates_error::CoordinatesError;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockPosArgument;

impl BlockPosArgument {
    fn read(
        reader: &mut Reader<'_>,
        completeness: Completeness,
    ) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
        read_coordinates(reader, completeness, |reader, _| read_block(reader))
    }

    pub fn suggest<T>(builder: &mut SuggestionBuilder<'_, '_, T>) {
        suggest_coordinates(builder, 3, |reader| {
            Self::read(reader, Completeness::Partial).is_ok()
        });
    }
}

impl ArgumentType for BlockPosArgument {
    type Value<'a> = Coordinates;
    type Error = CoordinatesError;
}

impl<S> Argument<S> for BlockPosArgument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
        Self::read(reader, Completeness::Full)
    }
}
