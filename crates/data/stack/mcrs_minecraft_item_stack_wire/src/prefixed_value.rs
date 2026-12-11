use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::WireError;
use crate::var_int::length;

pub(crate) fn prefixed_value<T>(
    input: &mut &[u8],
    component: ComponentType,
    read: impl FnOnce(&mut &[u8]) -> Result<T, WireError>,
) -> Result<T, WireError> {
    let length = length(input)?;
    let (mut value, rest) = input
        .split_at_checked(length)
        .ok_or(WireError::UnexpectedEnd)?;
    *input = rest;
    let read = read(&mut value).map_err(|error| match error {
        WireError::UnexpectedEnd => WireError::BadLength(component),
        other => other,
    })?;
    if !value.is_empty() {
        return Err(WireError::BadLength(component));
    }
    Ok(read)
}
