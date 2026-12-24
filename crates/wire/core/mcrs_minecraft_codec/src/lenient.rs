use mcrs_minecraft_dispatch::{Buffered, BufferedDeserializer};
use serde::de::{DeserializeOwned, value};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Lenient<T>(pub T);

impl<'de, T: DeserializeOwned + Default> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let human_readable = d.is_human_readable();
        let buffered = <Option<Buffered> as Deserialize>::deserialize(d)?;
        Ok(Self(
            buffered
                .and_then(|buffered| {
                    T::deserialize(BufferedDeserializer::<value::Error>::new(
                        buffered,
                        human_readable,
                    ))
                    .ok()
                })
                .unwrap_or_default(),
        ))
    }
}
