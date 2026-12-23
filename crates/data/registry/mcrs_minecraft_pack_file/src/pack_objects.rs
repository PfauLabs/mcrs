use std::collections::HashMap;

use crate::json::{Json, JsonObject};
use crate::pack_file_error::PackFileError;

pub fn read_objects<T>(
    text: &str,
    member: &'static str,
    objects: &mut HashMap<String, T>,
    read: impl Fn(&JsonObject) -> T,
) -> Result<(), PackFileError> {
    let root = Json::parse_lenient(text).map_err(PackFileError::Syntax)?;
    let members = root
        .as_object()
        .and_then(|root| root.get(member))
        .and_then(Json::as_object)
        .ok_or(PackFileError::NoRoot(member))?;
    for (identifier, value) in members.iter() {
        if let Some(object) = value.as_object() {
            objects.insert(identifier.into(), read(object));
        }
    }
    Ok(())
}
