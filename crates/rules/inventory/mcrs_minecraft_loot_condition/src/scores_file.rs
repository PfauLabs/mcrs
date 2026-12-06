use core::fmt;
use core::marker::PhantomData;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::range_file::RangeFile;

#[derive(Debug, Clone)]
pub(crate) struct ScoresFile<P>(pub(crate) Vec<ObjectiveFile<P>>);

#[derive(Debug, Clone)]
pub(crate) struct ObjectiveFile<P> {
    pub(crate) objective: String,
    pub(crate) range: RangeFile<P>,
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for ScoresFile<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries<P>(PhantomData<P>);

        impl<'de, P: Deserialize<'de>> Visitor<'de> for Entries<P> {
            type Value = ScoresFile<P>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map from an objective name to an int range")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ScoresFile<P>, A::Error> {
                let mut entries = Vec::new();
                while let Some((objective, range)) = map.next_entry()? {
                    entries.push(ObjectiveFile { objective, range });
                }
                Ok(ScoresFile(entries))
            }
        }

        deserializer.deserialize_map(Entries(PhantomData))
    }
}
