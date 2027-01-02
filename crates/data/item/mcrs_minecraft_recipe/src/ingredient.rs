use mcrs_minecraft_codec::Validate;
use mcrs_minecraft_codec::validated;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_registries::{
    IdSet, KeySet, Named, Refs, Resolved, Wire, WireSet, registry_value,
};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_wire::WireId;
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, Sink};
use serde::{Deserialize, Serialize};

validated!(Ingredient<Named>);

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", transparent)]
pub struct Ingredient<M: Refs = Resolved>(pub M::Set<Item>);

pub trait ItemRef {
    fn is_air(&self) -> bool;
}

impl ItemRef for ResourceKeyBuf<Item> {
    fn is_air(&self) -> bool {
        self.location().as_str() == Item::Air.as_static_str()
    }
}

impl ItemRef for Id<Item> {
    fn is_air(&self) -> bool {
        *self == Item::Air.id()
    }
}

impl ItemRef for WireId<Item> {
    fn is_air(&self) -> bool {
        self.number() == Item::Air.id().number()
    }
}

fn check_items<T: ItemRef>(entries: &[T]) -> Result<(), &'static str> {
    if entries.is_empty() {
        return Err("Ingredients can't be empty");
    }
    if entries.iter().any(ItemRef::is_air) {
        return Err("Ingredient can't contain air");
    }
    Ok(())
}

pub trait ListedItems {
    type Entry: ItemRef;

    fn listed(&self) -> Option<&[Self::Entry]>;
}

macro_rules! listed_items {
    ($($set:ident: $entry:ty),* $(,)?) => {$(
        impl ListedItems for $set<Item> {
            type Entry = $entry;

            fn listed(&self) -> Option<&[$entry]> {
                match self {
                    $set::Tag(_) => None,
                    $set::List(entries) => Some(entries),
                }
            }
        }
    )*};
}

listed_items!(KeySet: ResourceKeyBuf<Item>, IdSet: Id<Item>, WireSet: WireId<Item>);

impl<M: Refs> Validate for Ingredient<M>
where
    M::Set<Item>: ListedItems,
{
    fn validate(&self) -> Result<(), String> {
        self.check().map_err(String::from)
    }
}

impl<M: Refs> Ingredient<M>
where
    M::Set<Item>: ListedItems,
{
    fn check(&self) -> std::result::Result<(), &'static str> {
        self.0.listed().map_or(Ok(()), check_items)
    }
}

impl Encode for Ingredient<Wire> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.check().map_err(Error::invalid)?;
        self.0.encode(out)
    }
}

impl Decode<'_> for Ingredient<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let ingredient = Ingredient(Decode::decode(r)?);
        ingredient.check().map_err(Error::invalid)?;
        Ok(ingredient)
    }
}
