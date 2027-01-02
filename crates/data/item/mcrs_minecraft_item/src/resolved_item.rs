use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::{IdNames, NameIds, NameTable};
use mcrs_minecraft_item_stack::{ItemTemplate, Kind};
use mcrs_minecraft_item_stack_saved::{read_saved_patch, write_saved};
use mcrs_minecraft_item_stack_wire::WireTemplate;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::{Compound, TagRef};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation};
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::FromWire;
use mcrs_minecraft_wire::WireNames;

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

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<SavedItem, ResolveError> {
        let names = RegistryNames(names);
        let id = names
            .name(NameTable::Item, self.0.kind.0)
            .ok_or_else(|| ResolveError::new(format!("no item is numbered {}", self.0.kind.0)))?
            .to_buf();
        let saved =
            write_saved(&self.0, &names).map_err(|error| ResolveError::new(error.to_string()))?;
        let components = match saved.get("components") {
            Some(TagRef::Compound(components)) => components.to_compound(),
            _ => Compound::new(),
        };
        SavedItem::new(id, self.0.count, components)
            .map_err(|error| ResolveError::new(error.to_string()))
    }
}

impl FromWire for ResolvedItem {
    type Wire = WireTemplate;

    fn from_wire<C: WireNames>(wire: WireTemplate, ctx: &C) -> Result<Self, ResolveError> {
        wire.read(&RegistryNames(ctx), &mut Budget::default())
            .map(Self)
            .map_err(|error| ResolveError::new(error.to_string()))
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<WireTemplate, ResolveError> {
        WireTemplate::write(&self.0, &RegistryNames(ctx))
            .map_err(|error| ResolveError::new(error.to_string()))
    }
}

pub(crate) struct ResolverNames<'a, C>(&'a C);

impl<'a, C> ResolverNames<'a, C> {
    pub(crate) fn new(resolver: &'a C) -> Self {
        Self(resolver)
    }
}

impl<C: Resolver> NameIds for ResolverNames<'_, C> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_in(table.registry(), name)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.tag_number_in(table.registry(), name)
    }
}

pub(crate) struct RegistryNames<'a, C>(&'a C);

impl<C: Resolver + Namer> NameIds for RegistryNames<'_, C> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_in(table.registry(), name)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.tag_number_in(table.registry(), name)
    }
}

impl<C: Resolver + Namer> IdNames for RegistryNames<'_, C> {
    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.name_in(table.registry(), id)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0.tag_name_in(table.registry(), id)
    }
}
