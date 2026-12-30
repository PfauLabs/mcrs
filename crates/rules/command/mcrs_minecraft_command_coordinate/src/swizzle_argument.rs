use crate::coordinates_error::CoordinatesError;
use glam::BVec3;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::{SEPARATOR, SyntaxError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwizzleArgument;

impl ArgumentType for SwizzleArgument {
    type Value<'a> = BVec3;
    type Error = CoordinatesError;
}

impl<S> Argument<S> for SwizzleArgument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<BVec3, SyntaxError<CoordinatesError>> {
        let mut axes = BVec3::FALSE;
        let invalid = |reader: &Reader<'_>| {
            SyntaxError::argument(CoordinatesError::SwizzleInvalid, reader.cursor())
        };
        while let Some(c) = reader.peek().filter(|&c| c != SEPARATOR) {
            reader.accept(c);
            let axis = match c {
                'x' => &mut axes.x,
                'y' => &mut axes.y,
                'z' => &mut axes.z,
                _ => return Err(invalid(reader)),
            };
            if *axis {
                return Err(invalid(reader));
            }
            *axis = true;
        }
        if axes == BVec3::FALSE {
            return Err(invalid(reader));
        }
        Ok(axes)
    }
}
