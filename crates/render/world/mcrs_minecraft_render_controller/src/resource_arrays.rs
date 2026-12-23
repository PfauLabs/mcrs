use mcrs_minecraft_pack_file::FieldProblem;
use mcrs_molang::{Resource, ResourceArray, ResourceKind, ResourceSet};

use crate::render_controller_file::ArraySource;

const PREFIX: &str = "array.";

const MAX_ELEMENTS: usize = 1024;

pub(crate) fn with_arrays(
    base: &ResourceSet,
    arrays: &[ArraySource],
) -> Result<ResourceSet, FieldProblem> {
    let mut resources = base.clone();
    for array in arrays {
        let mut elements = Vec::new();
        expand(base, arrays, array, 0, &mut elements)?;
        if elements.is_empty() {
            return Err(FieldProblem::EmptyArray {
                array: array.name.clone(),
            });
        }
        let name = array.name.strip_prefix(PREFIX).unwrap_or(&array.name);
        resources.insert_array(name, ResourceArray::Resources(elements));
    }
    Ok(resources)
}

fn expand(
    base: &ResourceSet,
    arrays: &[ArraySource],
    array: &ArraySource,
    depth: usize,
    out: &mut Vec<Resource>,
) -> Result<(), FieldProblem> {
    for element in &array.elements {
        let unknown = || FieldProblem::UnknownArrayElement {
            array: array.name.clone(),
            element: element.clone(),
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
            return Err(FieldProblem::ArrayTooLong {
                array: array.name.clone(),
                limit: MAX_ELEMENTS,
            });
        }
    }
    Ok(())
}
