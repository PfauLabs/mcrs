use std::error::Error;
use std::fmt;

use mcrs_minecraft_resource::InvalidResourceLocation;
use mcrs_minecraft_resource_pack::PackError;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SpriteError {
    Pack(PackError),
    Animation {
        path: String,
        pack: String,
        message: String,
    },
    NotInPack {
        path: String,
    },
    NotInAtlas {
        id: String,
        atlas: String,
    },
    TooManySprites {
        id: String,
        limit: usize,
    },
    FrameNotWhole {
        id: String,
        frame: (u32, u32),
        image: (u32, u32),
    },
    AnimationTooLong {
        id: String,
        length: u64,
        limit: usize,
    },
    TooLarge {
        id: String,
        frame: (u32, u32),
        frames: usize,
    },
    RegionTooLarge {
        id: String,
        region: (u32, u32),
        limit: u32,
    },
    TooManyArrays {
        id: String,
        side: u32,
        limit: usize,
    },
    PaletteSize {
        base: usize,
        target: usize,
    },
    BrokenPalette {
        id: String,
    },
    RegionOutOfBounds {
        id: String,
        path: String,
        image: (u32, u32),
    },
    Location(InvalidResourceLocation),
}

impl fmt::Display for SpriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpriteError::Pack(error) => error.fmt(f),
            SpriteError::Animation {
                path,
                pack,
                message,
            } => write!(f, "cannot parse {path} of the pack {pack}: {message}"),
            SpriteError::NotInPack { path } => write!(f, "{path} is not in the resource pack"),
            SpriteError::NotInAtlas { id, atlas } => {
                write!(f, "{id} is not in the atlas {atlas}")
            }
            SpriteError::TooManySprites { id, limit } => {
                write!(f, "{id} would be sprite {limit}, past what a face can name")
            }
            SpriteError::FrameNotWhole {
                id,
                frame: (width, height),
                image,
            } => write!(
                f,
                "the frames of {id} are {width}x{height}, which does not divide its image of {}x{}",
                image.0, image.1
            ),
            SpriteError::AnimationTooLong { id, length, limit } => write!(
                f,
                "the animation of {id} is {length} steps long, and the limit is {limit}"
            ),
            SpriteError::TooLarge {
                id,
                frame: (width, height),
                frames,
            } => write!(
                f,
                "{id} has {frames} frames of {width}x{height}, which are too large together"
            ),
            SpriteError::RegionTooLarge {
                id,
                region: (width, height),
                limit,
            } => write!(
                f,
                "the region of {id} is {width}x{height}, and the limit of a side is {limit}"
            ),
            SpriteError::TooManyArrays { id, side, limit } => write!(
                f,
                "{id} needs layers of {side} pixels, but the {limit} texture arrays have no space"
            ),
            SpriteError::PaletteSize { base, target } => {
                write!(f, "PaletteMapping has different sizes: {base} != {target}")
            }
            SpriteError::BrokenPalette { id } => {
                write!(f, "the palette of {id} failed to load")
            }
            SpriteError::RegionOutOfBounds { id, path, image } => write!(
                f,
                "{id} names a region outside {path} of {}x{}",
                image.0, image.1
            ),
            SpriteError::Location(error) => write!(
                f,
                "the resource location `{}`: {}",
                error.input, error.reason
            ),
        }
    }
}

impl Error for SpriteError {}

impl From<InvalidResourceLocation> for SpriteError {
    fn from(error: InvalidResourceLocation) -> Self {
        SpriteError::Location(error)
    }
}

impl From<PackError> for SpriteError {
    fn from(error: PackError) -> Self {
        SpriteError::Pack(error)
    }
}
