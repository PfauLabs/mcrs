use crate::coordinate_reader::{Centre, read_world, separator};
use crate::coordinates_error::CoordinatesError;
use crate::world_coordinate::WorldCoordinate;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_core::Look;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RotationArgument;

impl ArgumentType for RotationArgument {
    type Value<'a> = RotationValue;
    type Error = CoordinatesError;
}

impl<S> Argument<S> for RotationArgument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<RotationValue, SyntaxError<CoordinatesError>> {
        let start = reader.cursor();
        if reader.peek().is_none() {
            return Err(SyntaxError::argument(
                CoordinatesError::RotationIncomplete,
                reader.cursor(),
            ));
        }
        let yaw = read_world(reader, Centre::Exact)?;
        separator(reader, start, CoordinatesError::RotationIncomplete)?;
        let pitch = read_world(reader, Centre::Exact)?;
        Ok(RotationValue { yaw, pitch })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotationValue {
    pub yaw: WorldCoordinate,
    pub pitch: WorldCoordinate,
}

impl RotationValue {
    #[must_use]
    pub fn resolve(&self, origin: Look) -> Look {
        Look {
            yaw: self.yaw.resolve(f64::from(origin.yaw)) as f32,
            pitch: self.pitch.resolve(f64::from(origin.pitch)) as f32,
        }
    }
}
