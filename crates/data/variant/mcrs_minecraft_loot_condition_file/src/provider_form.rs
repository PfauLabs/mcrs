use alloc::boxed::Box;

use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::SeqAccess;
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, PartialEq)]
pub enum ProviderForm<C, T, K = ResourceLocationBuf> {
    Constant(C),
    Key(K),
    Inline(Box<T>),
}

impl<'de, C: Deserialize<'de>, T: Deserialize<'de>, K: Deserialize<'de>> Deserialize<'de>
    for ProviderForm<C, T, K>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, C: Deserialize<'de>, T: Deserialize<'de>, K: Deserialize<'de>> ReadHeld<'de>
    for ProviderForm<C, T, K>
{
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        match held.kind() {
            DataKind::Map => held.read().map(ProviderForm::Inline),
            DataKind::String => held.read().map(ProviderForm::Key),
            _ => held.read().map(ProviderForm::Constant),
        }
    }
}
