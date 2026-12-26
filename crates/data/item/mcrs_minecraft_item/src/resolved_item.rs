use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::{ItemTemplate, Kind};
use mcrs_minecraft_item_stack_saved::{read_saved_patch, write_saved};
use mcrs_minecraft_item_stack_wire::WireTemplate;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_registries::{Namer, Resolve, ResolveError, Resolver, WireNames};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation};
use mcrs_minecraft_wire::FromWire;

use crate::saved_item::SavedItem;

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedItem(pub ItemTemplate);

impl Resolve for ResolvedItem {
    type Named = SavedItem;

    fn resolve<C: Resolver>(named: SavedItem, ctx: &C) -> Result<Self, ResolveError> {
        let key = ResourceKeyBuf::<Item>::from_location(named.id().clone());
        let item = ctx.id(&key).map_err(|error| error.at("id"))?;
        let patch = read_saved_patch(named.components(), &ResolverNames(ctx))
            .map_err(|error| ResolveError::new(error.to_string()).at("components"))?;
        let mut template = ItemTemplate::new(Kind(item.number()), named.count());
        *template.patch_mut() = patch;
        Ok(Self(template))
    }

    fn name<C: Namer>(&self, names: &C) -> Result<SavedItem, ResolveError> {
        let names = NamerNames(names);
        let id = names
            .name(NameTable::Item, self.0.kind.0)
            .ok_or_else(|| ResolveError::new(format!("no item is numbered {}", self.0.kind.0)))?
            .to_buf();
        let saved =
            write_saved(&self.0, &names).map_err(|error| ResolveError::new(error.to_string()))?;
        let components = match saved.get("components") {
            Some(NbtTag::Compound(components)) => components.clone(),
            _ => NbtCompound::new(),
        };
        SavedItem::new(id, self.0.count, components)
            .map_err(|error| ResolveError::new(error.to_string()))
    }
}

impl FromWire for ResolvedItem {
    type Wire = WireTemplate;

    fn from_wire<C: WireNames>(wire: WireTemplate, ctx: &C) -> Result<Self, ResolveError> {
        wire.read(&RegistryNames(ctx))
            .map(Self)
            .map_err(|error| ResolveError::new(error.to_string()))
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<WireTemplate, ResolveError> {
        WireTemplate::write(&self.0, &RegistryNames(ctx))
            .map_err(|error| ResolveError::new(error.to_string()))
    }
}

pub(crate) struct NamerNames<'a, C>(&'a C);

impl<C: Namer> NameLookup for NamerNames<'_, C> {
    fn id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.name_in(table.registry(), id)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.tag_name_in(table.registry(), id)
    }

    fn tag_id(&self, _table: NameTable, _name: ResourceLocation<'_>) -> Option<u16> {
        None
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}

pub(crate) struct ResolverNames<'a, C>(&'a C);

impl<C: Resolver> NameLookup for ResolverNames<'_, C> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_in(table.registry(), name)
    }

    fn name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.tag_number_in(table.registry(), name)
    }

    fn tag_name(&self, _table: NameTable, _id: u16) -> Option<ResourceLocation<'_>> {
        None
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}

pub(crate) struct RegistryNames<'a, C>(&'a C);

impl<C: Resolver + Namer> NameLookup for RegistryNames<'_, C> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_in(table.registry(), name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.name_in(table.registry(), id)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.tag_number_in(table.registry(), name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.tag_name_in(table.registry(), id)
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}
