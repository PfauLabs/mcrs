use crate::coordinate_reader::{
    Centre, Completeness, read_axes, read_local, read_world, suggest_coordinates,
};
use crate::coordinates_error::CoordinatesError;
use crate::world_coordinate::WorldCoordinate;
use glam::{DVec3, Vec2};
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};
use mcrs_minecraft_trig::{Sine, radians_from_degrees};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaneCoordinates {
    World([WorldCoordinate; 2]),
    Local([f64; 2]),
}

impl PlaneCoordinates {
    #[must_use]
    pub fn position(&self, origin: DVec3, yaw: f32) -> Vec2 {
        match self {
            PlaneCoordinates::World([x, z]) => {
                Vec2::new(x.resolve(origin.x) as f32, z.resolve(origin.z) as f32)
            }
            PlaneCoordinates::Local([left, forwards]) => {
                let angle = radians_from_degrees(yaw + 90.0);
                let cos = f64::from(Sine::Nearest.cos(angle));
                let sin = f64::from(Sine::Nearest.sin(angle));
                Vec2::new(
                    (origin.x + cos * forwards + sin * left) as f32,
                    (origin.z + sin * forwards - cos * left) as f32,
                )
            }
        }
    }
}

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
        suggest_coordinates(builder, 2, |reader| {
            self.read(reader, Completeness::Partial).is_ok()
        });
    }
}

impl ArgumentType for Vec2Argument {
    type Value<'a> = PlaneCoordinates;
    type Error = CoordinatesError;
}

impl<S> Argument<S> for Vec2Argument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<PlaneCoordinates, SyntaxError<CoordinatesError>> {
        self.read(reader, Completeness::Full)
    }
}
