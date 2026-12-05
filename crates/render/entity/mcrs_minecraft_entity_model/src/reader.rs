use glam::{Vec2, Vec3};
use mcrs_minecraft_pack_file::{Json, JsonObject};

use crate::diagnostic::Diagnostic;
use crate::format_version::{FormatVersion, Shape};
use crate::geometry_error::GeometryError;

pub(crate) struct Reader {
    pub(crate) format: FormatVersion,
    pub(crate) shape: Shape,
    pub(crate) diagnostics: Vec<Diagnostic>,
    logged_fields: Vec<String>,
    logged_material_instance: bool,
    logged_cube_pivot: bool,
    pub(crate) logged_mesh: bool,
}

impl Reader {
    pub(crate) fn new(format: FormatVersion, shape: Shape) -> Self {
        let mut diagnostics = Vec::new();
        if format > FormatVersion::NEWEST_KNOWN {
            diagnostics.push(Diagnostic::NewerFormat { version: format });
        }
        Self {
            format,
            shape,
            diagnostics,
            logged_fields: Vec::new(),
            logged_material_instance: false,
            logged_cube_pivot: false,
            logged_mesh: false,
        }
    }

    pub(crate) fn check_fields(&mut self, object: &JsonObject, known: &[&str]) {
        for (key, _) in object.iter() {
            if !known.contains(&key) {
                self.log_field(key);
            }
        }
    }

    pub(crate) fn log_field(&mut self, field: &str) {
        if self.logged_fields.iter().any(|logged| logged == field) {
            return;
        }
        self.logged_fields.push(field.to_owned());
        self.diagnostics.push(Diagnostic::UnknownField {
            field: field.to_owned(),
        });
    }

    pub(crate) fn log_material_instance(&mut self) {
        if !self.logged_material_instance {
            self.logged_material_instance = true;
            self.diagnostics.push(Diagnostic::IgnoredMaterialInstance);
        }
    }

    pub(crate) fn log_mesh(&mut self, bone: &str) {
        if !self.logged_mesh {
            self.logged_mesh = true;
            self.diagnostics.push(Diagnostic::IgnoredMesh {
                bone: bone.to_owned(),
            });
        }
    }

    pub(crate) fn log_cube_pivot(&mut self, geometry: &str) {
        if !self.logged_cube_pivot {
            self.logged_cube_pivot = true;
            self.diagnostics.push(Diagnostic::CubePivotInOldFormat {
                geometry: geometry.to_owned(),
            });
        }
    }
}

pub(crate) fn string<'a>(
    object: &'a JsonObject,
    field: &'static str,
) -> Result<Option<&'a str>, GeometryError> {
    object
        .get(field)
        .map(|value| value.as_str().ok_or(GeometryError::InvalidField { field }))
        .transpose()
}

pub(crate) fn boolean(
    object: &JsonObject,
    field: &'static str,
) -> Result<Option<bool>, GeometryError> {
    object
        .get(field)
        .map(|value| value.as_bool().ok_or(GeometryError::InvalidField { field }))
        .transpose()
}

pub(crate) fn number(
    object: &JsonObject,
    field: &'static str,
) -> Result<Option<f32>, GeometryError> {
    object
        .get(field)
        .map(|value| {
            value
                .as_f64()
                .map(|number| number as f32)
                .ok_or(GeometryError::InvalidField { field })
        })
        .transpose()
}

pub(crate) fn vec3(
    object: &JsonObject,
    field: &'static str,
) -> Result<Option<Vec3>, GeometryError> {
    object
        .get(field)
        .map(|value| {
            numbers::<3>(value)
                .map(Vec3::from)
                .ok_or(GeometryError::InvalidField { field })
        })
        .transpose()
}

pub(crate) fn vec2(
    object: &JsonObject,
    field: &'static str,
) -> Result<Option<Vec2>, GeometryError> {
    object
        .get(field)
        .map(|value| {
            numbers::<2>(value)
                .map(Vec2::from)
                .ok_or(GeometryError::InvalidField { field })
        })
        .transpose()
}

pub(crate) fn numbers<const N: usize>(value: &Json) -> Option<[f32; N]> {
    let elements = value.as_array()?;
    if elements.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (slot, element) in out.iter_mut().zip(elements) {
        *slot = element.as_f64()? as f32;
    }
    Some(out)
}
