use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoordinatesError {
    PosMixed,
    PosMissingDouble,
    Pos3dIncomplete,
    Pos2dIncomplete,
    RotationIncomplete,
    PosMissingInt,
    SwizzleInvalid,
}

impl CoordinatesError {
    #[must_use]
    pub const fn translation_key(self) -> &'static str {
        match self {
            CoordinatesError::PosMixed => "argument.pos.mixed",
            CoordinatesError::PosMissingDouble => "argument.pos.missing.double",
            CoordinatesError::Pos3dIncomplete => "argument.pos3d.incomplete",
            CoordinatesError::Pos2dIncomplete => "argument.pos2d.incomplete",
            CoordinatesError::RotationIncomplete => "argument.rotation.incomplete",
            CoordinatesError::PosMissingInt => "argument.pos.missing.int",
            CoordinatesError::SwizzleInvalid => "arguments.swizzle.invalid",
        }
    }
}

impl fmt::Display for CoordinatesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CoordinatesError::PosMixed => "local and world coordinates are mixed",
            CoordinatesError::PosMissingDouble => "missing coordinate",
            CoordinatesError::Pos3dIncomplete => "incomplete position",
            CoordinatesError::Pos2dIncomplete => "incomplete column position",
            CoordinatesError::RotationIncomplete => "incomplete rotation",
            CoordinatesError::PosMissingInt => "missing block coordinate",
            CoordinatesError::SwizzleInvalid => "invalid swizzle",
        })
    }
}

impl core::error::Error for CoordinatesError {}
