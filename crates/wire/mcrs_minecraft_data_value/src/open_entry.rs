use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Serialize;
use serde::de::{Error as _, SeqAccess};

use crate::choice::Lookup;
use crate::data_value::DataValue;
use crate::held::Held;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct OpenEntry {
    #[serde(skip)]
    pub id: ResourceLocationBuf,
    pub fields: DataValue,
}

pub fn open_entry<'de, A: SeqAccess<'de>>(
    held: &mut Held<A>,
    key: &'static str,
    lookup: Lookup,
) -> Result<Option<OpenEntry>, A::Error> {
    let Some(name) = held.text_at(key)? else {
        return Ok(None);
    };
    let id = ResourceLocationBuf::read(&name).map_err(A::Error::custom)?;
    if !lookup.is_open(&id) {
        return Ok(None);
    }
    let mut fields: DataValue = held.read()?;
    fields.remove(key);
    Ok(Some(OpenEntry { id, fields }))
}
