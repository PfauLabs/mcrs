use core::fmt;

use mcrs_molang::{Resource, ResourceArray, ResourceKind, ResourceSet};

use crate::render_controller_file::ArraySource;

const PREFIX: &str = "array.";

const MAX_ELEMENTS: usize = 1024;

pub(crate) enum ArrayError<'a> {
    Empty(&'a str),
    Unknown { array: &'a str, element: &'a str },
    TooLong(&'a str),
}

impl fmt::Display for ArrayError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty(array) => write!(f, "`{array}` has no elements"),
            Self::Unknown { array, element } => {
                write!(
                    f,
                    "`{array}` names `{element}`, which the client entity does not have"
                )
            }
            Self::TooLong(array) => {
                write!(f, "`{array}` expands to more than {MAX_ELEMENTS} elements")
            }
        }
    }
}

pub(crate) fn with_arrays<'a>(
    base: &ResourceSet,
    arrays: &'a [ArraySource],
) -> Result<ResourceSet, ArrayError<'a>> {
    let mut resources = base.clone();
    for array in arrays {
        let mut elements = Vec::new();
        expand(base, arrays, array, 0, &mut elements)?;
        if elements.is_empty() {
            return Err(ArrayError::Empty(&array.name));
        }
        let name = array.name.strip_prefix(PREFIX).unwrap_or(&array.name);
        resources.insert_array(name, ResourceArray::Resources(elements));
    }
    Ok(resources)
}

fn expand<'a>(
    base: &ResourceSet,
    arrays: &'a [ArraySource],
    array: &'a ArraySource,
    depth: usize,
    out: &mut Vec<Resource>,
) -> Result<(), ArrayError<'a>> {
    for element in &array.elements {
        let unknown = || ArrayError::Unknown {
            array: &array.name,
            element,
        };
        if element.starts_with(PREFIX) {
            let inner = arrays
                .iter()
                .find(|inner| inner.kind == array.kind && inner.name == *element)
                .filter(|_| depth < arrays.len())
                .ok_or_else(unknown)?;
            expand(base, arrays, inner, depth + 1, out)?;
        } else {
            let prefix = match array.kind {
                ResourceKind::Geometry => "geometry.",
                ResourceKind::Material => "material.",
                ResourceKind::Texture => "texture.",
            };
            let resource = element
                .strip_prefix(prefix)
                .and_then(|name| base.resource(array.kind, name))
                .ok_or_else(unknown)?;
            out.push(resource);
        }
        if out.len() > MAX_ELEMENTS {
            return Err(ArrayError::TooLong(&array.name));
        }
    }
    Ok(())
}
