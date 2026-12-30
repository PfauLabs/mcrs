use mcrs_minecraft_data_value::DataValueRef;
use serde::{Deserialize, de};

pub(crate) fn required<'de, T: Deserialize<'de>, E: de::Error>(
    fields: DataValueRef<'_>,
    key: &'static str,
) -> Result<T, E> {
    read(fields, key)?.ok_or_else(|| E::missing_field(key))
}

pub(crate) fn read<'de, T: Deserialize<'de>, E: de::Error>(
    fields: DataValueRef<'_>,
    key: &str,
) -> Result<Option<T>, E> {
    fields.get(key).map(DataValueRef::read).transpose()
}
