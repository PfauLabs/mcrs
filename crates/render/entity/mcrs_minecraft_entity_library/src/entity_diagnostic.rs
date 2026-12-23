use core::fmt;
use core::str::Utf8Error;

use mcrs_minecraft_entity_geometry::{Diagnostic, GeometryError, LoadError};
use mcrs_minecraft_entity_model::RecordError;
use mcrs_minecraft_pack_file::{PackDiagnostic, PackFileError};

use crate::pose_program::PoseProgramError;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum EntityDiagnostic {
    File {
        path: String,
        problem: FileProblem,
    },
    DuplicateGeometry {
        geometry: String,
        used: String,
        ignored: String,
    },
    TooManyDefinitions {
        count: usize,
        limit: usize,
    },
    TooManyLayers {
        entity: String,
        layers: usize,
        limit: usize,
    },
    TooManyHideableBones {
        entity: String,
        limit: usize,
    },
    RejectedModel {
        entity: String,
        geometry: String,
        error: ModelError,
    },
    NoGpuPose {
        entity: String,
        error: PoseProgramError,
    },
    TooManyTextureArrays {
        texture: String,
        limit: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum FileProblem {
    NotUtf8(Utf8Error),
    PackFile(PackFileError),
    GeometryFile(LoadError),
    Geometry(Diagnostic),
    UnbakedGeometry(GeometryError),
    Field(PackDiagnostic),
    AxisScale,
    UnknownGeometry {
        short_name: String,
        identifier: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModelError {
    TooManyModels,
    Record(RecordError),
}

impl EntityDiagnostic {
    pub(crate) fn file(path: &str, problem: FileProblem) -> Self {
        Self::File {
            path: path.to_owned(),
            problem,
        }
    }
}

impl From<RecordError> for ModelError {
    fn from(error: RecordError) -> Self {
        Self::Record(error)
    }
}

impl fmt::Display for EntityDiagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, problem } => write!(formatter, "{path}: {problem}"),
            Self::DuplicateGeometry {
                geometry,
                used,
                ignored,
            } => write!(
                formatter,
                "{used}: content error: {geometry} is also in {ignored}; {used} is used"
            ),
            Self::TooManyDefinitions { count, limit } => write!(
                formatter,
                "{count} client entity definitions; the entity passes draw the first {limit}"
            ),
            Self::TooManyLayers {
                entity,
                layers,
                limit,
            } => write!(
                formatter,
                "{entity}: {layers} render controller layers; the entity passes draw the first {limit}"
            ),
            Self::TooManyHideableBones { entity, limit } => write!(
                formatter,
                "{entity}: more than {limit} bones can be hidden; the rest always draw"
            ),
            Self::RejectedModel {
                entity,
                geometry,
                error,
            } => write!(formatter, "{entity} / {geometry}: {error}"),
            Self::NoGpuPose { entity, error } => {
                write!(formatter, "{entity}: no GPU pose: {error}")
            }
            Self::TooManyTextureArrays { texture, limit } => write!(
                formatter,
                "{texture}: more than {limit} entity texture arrays"
            ),
        }
    }
}

impl fmt::Display for FileProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtf8(error) => error.fmt(formatter),
            Self::PackFile(error) => error.fmt(formatter),
            Self::GeometryFile(error) => error.fmt(formatter),
            Self::Geometry(diagnostic) => diagnostic.fmt(formatter),
            Self::UnbakedGeometry(error) => error.fmt(formatter),
            Self::Field(diagnostic) => diagnostic.fmt(formatter),
            Self::AxisScale => {
                formatter.write_str("a scale of one axis is not drawn; the x axis gives the size")
            }
            Self::UnknownGeometry {
                short_name,
                identifier,
            } => write!(
                formatter,
                "geometry {short_name} names no geometry {identifier}"
            ),
        }
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyModels => formatter.write_str("too many models"),
            Self::Record(error) => error.fmt(formatter),
        }
    }
}

impl core::error::Error for ModelError {}
