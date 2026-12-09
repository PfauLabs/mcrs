use crate::coordinate_reader::{
    Centre, Completeness, read_axes, read_local, read_world, suggest_plane,
};
use crate::coordinates_error::CoordinatesError;
use crate::plane_coordinates::PlaneCoordinates;
use crate::world_coordinate::WorldCoordinate;
use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vec2Argument {
    pub center: bool,
}

impl Vec2Argument {
    pub const CENTERED: Vec2Argument = Vec2Argument { center: true };
    pub const EXACT: Vec2Argument = Vec2Argument { center: false };

    fn read(
        &self,
        reader: &mut Reader<'_>,
        completeness: Completeness,
    ) -> Result<PlaneCoordinates, SyntaxError<CoordinatesError>> {
        let incomplete = CoordinatesError::Pos2dIncomplete;
        if reader.peek().is_none() {
            return Err(SyntaxError::argument(incomplete, reader.cursor()));
        }
        if reader.peek() == Some('^') {
            return read_local(reader, completeness, incomplete).map(PlaneCoordinates::Local);
        }
        let centre = if self.center {
            Centre::Block
        } else {
            Centre::Exact
        };
        let unread = WorldCoordinate {
            value: 0.0,
            relative: true,
        };
        read_axes(reader, completeness, incomplete, unread, |reader, _| {
            read_world(reader, centre)
        })
        .map(PlaneCoordinates::World)
    }

    pub fn suggest<T>(&self, builder: &mut SuggestionBuilder<'_, '_, T>) {
        suggest_plane(builder, |reader| {
            self.read(reader, Completeness::Partial).is_ok()
        });
    }
}

impl<S> Argument<S> for Vec2Argument {
    type Value<'a> = PlaneCoordinates;
    type Error = CoordinatesError;

    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<PlaneCoordinates, SyntaxError<CoordinatesError>> {
        self.read(reader, Completeness::Full)
    }
}
