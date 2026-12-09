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
    let bad_length = WireError::BadLength(component);
    let read = read(&mut value).map_err(|error| match error {
        WireError::UnexpectedEnd => bad_length,
        other => other,
    })?;
    if !value.is_empty() {
        return Err(bad_length);
    }
    Ok(read)
}
