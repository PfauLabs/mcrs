use mcrs_minecraft_data_value::data_value;
use serde::Deserialize;
use serde::de::IgnoredAny;

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Lenient<T> {
    Valid(T),
    Invalid(IgnoredAny),
}

impl<T> Lenient<T> {
    pub(crate) fn get<'a>(
        field: &'a Option<Lenient<T>>,
        name: &str,
    ) -> Result<Option<&'a T>, String> {
        match field {
            None => Ok(None),
            Some(Lenient::Valid(value)) => Ok(Some(value)),
            Some(Lenient::Invalid(_)) => Err(format!("{name} is malformed")),
        }
    }
}
