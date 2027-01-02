use mcrs_minecraft_codec::Validate;
use mcrs_minecraft_codec::validated;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_registries::{Named, Refs, Resolved, Wire, registry_value};
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, Sink};
use serde::{Deserialize, Serialize};

validated!(Ingredient<Named>);

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", transparent)]
pub struct Ingredient<M: Refs = Resolved>(pub M::Set<Item>);

fn check_items<T>(
    listed: Option<&[T]>,
    is_air: impl Fn(&T) -> bool,
) -> std::result::Result<(), &'static str> {
    let Some(entries) = listed else {
        return Ok(());
    };
    if entries.is_empty() {
        return Err("Ingredients can't be empty");
    }
    if entries.iter().any(is_air) {
        return Err("Ingredient can't contain air");
    }
    Ok(())
}

impl Validate for Ingredient<Named> {
    fn validate(&self) -> std::result::Result<(), String> {
        check_items(self.0.listed(), |item| {
            item.location().as_str() == Item::Air.as_static_str()
        })
        .map_err(String::from)
    }
}

impl Ingredient<Wire> {
    fn check(&self) -> std::result::Result<(), &'static str> {
        check_items(self.0.listed(), |item| {
            item.number() == Item::Air.id().number()
        })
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
