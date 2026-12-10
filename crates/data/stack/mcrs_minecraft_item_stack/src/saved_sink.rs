use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use serde::Serialize;

use crate::fault::Fault;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Leaf {
    Int(i32),
}

pub(crate) struct Field<N> {
    pub(crate) key: &'static str,
    pub(crate) value: Option<N>,
}

impl<N> Field<N> {
    pub(crate) fn optional(key: &'static str, value: Option<N>) -> Self {
        Self { key, value }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MapKey<'a> {
    Name(ResourceLocation<'a>),
    Removal(ResourceLocation<'a>),
}

pub(crate) struct KeyedEntry<'a, N> {
    pub(crate) key: MapKey<'a>,
    pub(crate) value: N,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WireOnly {
    Refuse,
    Skip,
}

pub(crate) trait SavedSink {
    type Node;

    const WIRE_ONLY: WireOnly;

    fn leaf(&self, leaf: Leaf) -> Self::Node;

    fn tag(&mut self, tag: &NbtTag) -> Option<Self::Node>;

    fn shaped<T: Serialize>(&mut self, _value: &T) -> Option<Self::Node> {
        None
    }

    fn fields(&self, fields: impl IntoIterator<Item = Field<Self::Node>>) -> Self::Node;

    fn keyed_map<'a, T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        entry: impl FnMut(&mut Self, T) -> Result<KeyedEntry<'a, Self::Node>, Fault>,
    ) -> Result<Self::Node, Fault>;
}
