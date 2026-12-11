use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_registries::{Named, ResolveError};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_text::{ItemHover, TextMap};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::dialog::DialogRef;
use crate::{ItemValue, SavedItem, SavedItemError};
use mcrs_minecraft_item_stack::Count;

#[derive(Clone, Copy, Debug, Default)]
pub struct ItemHoverMap;

fn convert<A: Serialize, B: DeserializeOwned>(value: &A) -> Result<B, ResolveError> {
    to_nbt_tag(value)
        .and_then(from_tag)
        .map_err(|error| ResolveError::new(error.to_string()))
}

impl TextMap<ItemHover, ItemValue<Named>> for ItemHoverMap {
    type Error = ResolveError;

    fn item(&self, item: &ItemHover) -> Result<ItemValue<Named>, ResolveError> {
        let count = u8::try_from(item.count)
            .ok()
            .and_then(Count::new)
            .ok_or(SavedItemError::CountOutOfRange);
        count
            .and_then(|count| SavedItem::new(item.id.clone(), count, item.components.clone()))
            .map(ItemValue)
            .map_err(|error| ResolveError::new(error.to_string()))
    }

    fn entity(
        &self,
        entity: &ResourceLocationBuf,
    ) -> Result<ResourceKeyBuf<EntityType>, ResolveError> {
        Ok(ResourceKeyBuf::from_location(entity.clone()))
    }

    fn dialog(
        &self,
        dialog: &mcrs_minecraft_text::DialogRef,
    ) -> Result<DialogRef<Named>, ResolveError> {
        convert(dialog)
    }

    fn at(error: ResolveError, field: &'static str) -> ResolveError {
        error.at(field)
    }

    fn at_index(error: ResolveError, index: usize) -> ResolveError {
        error.at_index(index)
    }
}

impl TextMap<ItemValue<Named>, ItemHover> for ItemHoverMap {
    type Error = ResolveError;

    fn item(&self, item: &ItemValue<Named>) -> Result<ItemHover, ResolveError> {
        let saved = &item.0;
        Ok(ItemHover {
            id: saved.id().clone(),
            count: i32::from(saved.count().get()),
            components: saved.components().clone(),
        })
    }

    fn entity(
        &self,
        entity: &ResourceKeyBuf<EntityType>,
    ) -> Result<ResourceLocationBuf, ResolveError> {
        Ok(entity.location().clone())
    }

    fn dialog(
        &self,
        dialog: &DialogRef<Named>,
    ) -> Result<mcrs_minecraft_text::DialogRef, ResolveError> {
        convert(dialog)
    }

    fn at(error: ResolveError, field: &'static str) -> ResolveError {
        error.at(field)
    }

    fn at_index(error: ResolveError, index: usize) -> ResolveError {
        error.at_index(index)
    }
}
