use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

pub struct RegistryNames<'a> {
    registries: &'a Registries,
    items: Option<&'a ItemTable>,
}

impl<'a> RegistryNames<'a> {
    #[must_use]
    pub fn new(registries: &'a Registries, items: &'a ItemTable) -> Self {
        Self {
            registries,
            items: Some(items),
        }
    }

    pub(crate) fn without_items(registries: &'a Registries) -> Self {
        Self {
            registries,
            items: None,
        }
    }
}

impl Prototypes for RegistryNames<'_> {
    fn prototype(&self, kind: Kind) -> Option<&Prototype> {
        self.items?.prototype(kind)
    }
}

impl NameLookup for RegistryNames<'_> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        if table == NameTable::Item {
            return self.items?.id(table, name);
        }
        self.registries.id_of(table.registry(), name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        if table == NameTable::Item {
            return self.items?.name(table, id);
        }
        let names = self.registries.names_of(table.registry())?;
        Some(names.get(usize::from(id))?.as_location())
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.registries.tag_id_of(table.registry(), name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        let name = self.registries.tag_name_of(table.registry(), id)?;
        Some(name.as_location())
    }
}
