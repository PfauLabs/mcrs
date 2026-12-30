use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub struct NonEmpty<T>(pub Vec<T>);

impl<T: Resolve> Resolve for NonEmpty<T> {
    type Named = NonEmpty<T::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        Vec::resolve(named.0, ctx).map(NonEmpty)
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.0.name(names).map(NonEmpty)
    }
}

impl<T: Serialize> Serialize for NonEmpty<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for NonEmpty<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let values = Vec::deserialize(d)?;
        if values.is_empty() {
            return Err(D::Error::custom("List must have contents"));
        }
        Ok(NonEmpty(values))
    }
}
